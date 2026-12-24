//! Custom models: a solverforge-cli project hosted with
//! everything a stock model has.
//!
//! A project made with `solverforge new` and `solverforge generate` is a
//! library crate: `domain::Plan`, `constraints::create_constraints` and
//! `data`. To host one, Studio reads the project (`solverforge.app.toml`
//! plus its domain and constraint sources), generates a small engine crate
//! that implements the engine host's `Model` contract over the
//! project, and builds it with cargo. That engine speaks the same JSON Lines
//! contract as the stock engine. Search and scoring stay the project's own
//! SolverForge model run through the host's `SolverManager`; the generated
//! crate only names records and lists constraints.
//!
//! Read from the project: constraint names from `.named("…")`; level and
//! description from the doc comment on `pub fn constraint` (`/// HARD: …`);
//! each record's `#[planning_id]` and its label (a `name`, `label` or `title`
//! String); the plan's `#[constraint_weights]` field when it has one.

use super::*;
use regex::Regex;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Read;

mod declared;

/// Directories that never change what a project builds.
const SKIPPED_DIRS: [&str; 5] = ["target", ".git", "node_modules", ".idea", ".vscode"];
const LABEL_FIELDS: [&str; 3] = ["name", "label", "title"];
/// Environment a cargo build needs: toolchain lookup, the registry cache
/// and a temporary directory. Credentials and tokens stay out.
const BUILD_ENV_KEYS: [&str; 20] = [
    "PATH",
    "HOME",
    "CARGO_HOME",
    "CARGO_NET_OFFLINE",
    "RUSTUP_HOME",
    "RUSTUP_TOOLCHAIN",
    "SYSTEMROOT",
    "USERPROFILE",
    "LANG",
    "TMPDIR",
    "TMP",
    "TEMP",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "NO_PROXY",
    "https_proxy",
    "http_proxy",
    "no_proxy",
];
const BUILD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const LOG_LINES: usize = 200;
const WRITE_INTERVAL: Duration = Duration::from_millis(500);
/// These files generate the engines; a change to them needs new ones.
const GENERATOR: [&str; 2] = [
    include_str!("custom.rs"),
    include_str!("custom/declared.rs"),
];

/// A project Studio cannot host, with a stable code and the facts.
#[derive(Debug)]
pub(super) struct CustomError {
    pub code: &'static str,
    pub message: String,
    pub detail: Value,
}

fn refuse(code: &'static str, message: impl Into<String>) -> CustomError {
    CustomError {
        code,
        message: message.into(),
        detail: json!({}),
    }
}

impl From<CustomError> for ServiceError {
    fn from(error: CustomError) -> Self {
        ServiceError::new(error.code, error.message)
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Record {
    pub plural: String,
    pub type_name: String,
    pub id_field: Option<String>,
    pub label_field: Option<String>,
    /// The record's public fields, as its struct declares them.
    #[serde(default)]
    pub fields: Vec<RecordField>,
}

/// One public field of a record: `ty` without whitespace, `Option` unwrapped.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct RecordField {
    pub name: String,
    pub ty: String,
    pub optional: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Variable {
    pub entity: Record,
    pub field: String,
    pub list: bool,
    pub target: Option<Record>,
}

#[derive(Debug, Clone)]
pub(super) struct Constraint {
    /// The module under `src/constraints`, the id solverforge-cli uses.
    pub module: String,
    pub name: String,
    pub level: &'static str,
    pub description: String,
}

#[derive(Debug, Clone)]
pub(super) struct Project {
    pub root: PathBuf,
    pub crate_name: String,
    pub version: String,
    pub solverforge: String,
    pub score: String,
    pub records: Vec<Record>,
    pub variables: Vec<Variable>,
    pub constraints: Vec<Constraint>,
    pub weights_field: Option<String>,
    /// `[semantics]` of `solverforge.app.toml`, keyed by collection plural.
    pub semantics: BTreeMap<String, declared::Semantics>,
    pub warnings: Vec<String>,
}

/// The engine sources a custom engine builds against:
/// beside an installed Studio, else this checkout's `engine`.
pub(super) fn engine_sources() -> Option<PathBuf> {
    let has_host = |dir: &Path| {
        dir.join("host").join("Cargo.toml").is_file() && dir.join("Cargo.toml").is_file()
    };
    if let Some(dir) = std::env::var_os("STUDIO_WORKBENCH_SOURCES").map(PathBuf::from) {
        return has_host(&dir).then_some(dir);
    }
    let exe = std::env::current_exe().ok()?;
    let exe_dir = exe.parent()?;
    let candidates = [
        exe_dir.join("workbench"),
        exe_dir.join("../share/solverforge-studio/workbench"),
        exe_dir.join("../Resources/workbench"),
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../engine"),
    ];
    candidates
        .into_iter()
        .find(|d| has_host(d))
        .and_then(|d| d.canonicalize().ok())
}

pub(super) fn sources() -> Result<PathBuf, CustomError> {
    engine_sources().ok_or_else(|| {
        refuse(
            "engine_sources_missing",
            "the Workbench engine sources are not installed beside Studio",
        )
    })
}

/// The SolverForge release the Workbench host is built on.
pub(super) fn host_solverforge(sources: &Path) -> Result<String, CustomError> {
    let text = std::fs::read_to_string(sources.join("Cargo.toml"))
        .map_err(|e| refuse("engine_sources_missing", e.to_string()))?;
    let workspace: toml::Table = text
        .parse()
        .map_err(|e: toml::de::Error| refuse("engine_sources_missing", e.to_string()))?;
    let spec = workspace
        .get("workspace")
        .and_then(|w| w.get("dependencies"))
        .and_then(|deps| deps.get("solverforge"))
        .ok_or_else(|| {
            refuse(
                "engine_sources_missing",
                "Missing SolverForge host dependency",
            )
        })?;
    let version = spec
        .get("version")
        .and_then(toml::Value::as_str)
        .or_else(|| spec.as_str());
    version
        .map(|s| s.trim_start_matches('='))
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| refuse("engine_sources_missing", "Missing SolverForge host version"))
}

/// Report the host's actual target without assuming the agent's CLI matches it.
pub(super) fn compatibility() -> Value {
    match sources().and_then(|root| host_solverforge(&root)) {
        Ok(version) => {
            let cli = (version == "0.32.2").then_some("4.4.0");
            json!({"solverforge":version,"cli":cli})
        }
        Err(error) => json!({"code":error.code,"error":error.message}),
    }
}

fn dependency_version(spec: Option<&toml::Value>) -> Option<String> {
    let spec = spec?;
    let version = spec
        .get("version")
        .and_then(toml::Value::as_str)
        .or_else(|| spec.as_str())?;
    Some(version.trim().to_string())
}

fn pascal(name: &str) -> String {
    name.split(|c: char| c == '_' || c == '-' || c.is_whitespace())
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut chars = p.chars();
            chars
                .next()
                .map(|c| c.to_uppercase().chain(chars).collect::<String>())
                .unwrap_or_default()
        })
        .collect()
}

fn struct_fields(source: &str, type_name: &str) -> String {
    let pattern = format!(
        r"(?s)pub\s+struct\s+{}\s*\{{(.*?)\n\}}",
        regex::escape(type_name)
    );
    Regex::new(&pattern)
        .ok()
        .and_then(|re| re.captures(source).map(|c| c[1].to_string()))
        .unwrap_or_default()
}

fn text_at(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn record(root: &Path, entry: &toml::Value) -> Record {
    let name = entry
        .get("name")
        .and_then(toml::Value::as_str)
        .unwrap_or_default();
    let plural = entry
        .get("plural")
        .and_then(toml::Value::as_str)
        .unwrap_or_default();
    let type_name = pascal(name);
    let body = struct_fields(
        &text_at(&root.join("src/domain").join(format!("{name}.rs"))),
        &type_name,
    );
    let id = Regex::new(r"#\[planning_id\]\s*(?:#\[[^\]]*\]\s*)*pub\s+(\w+)\s*:")
        .unwrap()
        .captures(&body)
        .map(|c| c[1].to_string());
    let label = LABEL_FIELDS
        .iter()
        .find(|field| {
            Regex::new(&format!(r"pub\s+{field}\s*:\s*String\s*,"))
                .unwrap()
                .is_match(&body)
        })
        .map(|f| f.to_string());
    let fields = Regex::new(r"(?m)^\s*pub\s+(\w+)\s*:\s*(.+?)\s*,\s*(?://.*)?$")
        .unwrap()
        .captures_iter(&body)
        .map(|c| {
            let ty: String = c[2].chars().filter(|ch| !ch.is_whitespace()).collect();
            let inner = ["Option<", "std::option::Option<"]
                .iter()
                .find_map(|p| ty.strip_prefix(p).and_then(|t| t.strip_suffix('>')));
            RecordField {
                name: c[1].to_string(),
                ty: inner.unwrap_or(&ty).to_string(),
                optional: inner.is_some(),
            }
        })
        .collect();
    Record {
        plural: plural.to_string(),
        type_name,
        id_field: id,
        label_field: label,
        fields,
    }
}

fn constraint(root: &Path, entry: &toml::Value, warnings: &mut Vec<String>) -> Constraint {
    let module = entry
        .get("module")
        .and_then(toml::Value::as_str)
        .unwrap_or_default();
    let fallback = entry
        .get("name")
        .and_then(toml::Value::as_str)
        .unwrap_or_default();
    let source = text_at(&root.join("src/constraints").join(format!("{module}.rs")));
    let name = Regex::new(r#"\.named\(\s*"([^"]+)"\s*\)"#)
        .unwrap()
        .captures(&source)
        .map_or_else(|| fallback.to_string(), |c| c[1].to_string());
    let doc = Regex::new(r"((?:[ \t]*///[^\n]*\n)+)\s*pub\s+fn\s+constraint\s*\(")
        .unwrap()
        .captures(&source)
        .map(|c| {
            c[1].lines()
                .map(|line| line.trim().get(3..).unwrap_or_default().trim().to_string())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();
    let prefix = Regex::new(r"^(HARD|MEDIUM|SOFT)\s*:\s*").unwrap();
    let (level, description) = match prefix.captures(&doc) {
        Some(c) => {
            let level = match &c[1] {
                "HARD" => "Hard",
                "MEDIUM" => "Medium",
                _ => "Soft",
            };
            (level, doc[c.get(0).unwrap().end()..].to_string())
        }
        None => (
            if source.contains("hard_weight(") {
                "Hard"
            } else {
                "Soft"
            },
            doc,
        ),
    };
    if description.is_empty() || description.starts_with("TODO") {
        warnings.push(format!(
            "constraint {name} has no description: write one in the doc comment on `pub fn constraint` in src/constraints/{module}.rs"
        ));
    }
    Constraint {
        module: module.to_string(),
        name,
        level,
        description,
    }
}

fn weights_field(root: &Path) -> Option<String> {
    let pattern = Regex::new(
        r"#\[constraint_weights\]\s*(?:#\[[^\]]*\]\s*)*pub\s+(\w+)\s*:\s*ConstraintWeights",
    )
    .unwrap();
    let mut files: Vec<PathBuf> = std::fs::read_dir(root.join("src/domain"))
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "rs"))
        .collect();
    files.sort();
    files.iter().find_map(|path| {
        let body = struct_fields(&text_at(path), "Plan");
        pattern.captures(&body).map(|c| c[1].to_string())
    })
}

fn table_list<'a>(table: &'a toml::Table, key: &str) -> &'a [toml::Value] {
    table
        .get(key)
        .and_then(toml::Value::as_array)
        .map_or(&[][..], Vec::as_slice)
}

/// Reads a solverforge-cli project; refuses one Studio cannot host.
pub(super) fn inspect(root: &Path, solverforge: &str) -> Result<Project, CustomError> {
    let root = root.canonicalize().map_err(|_| {
        refuse(
            "not_a_project",
            format!("{} is not a directory", root.display()),
        )
    })?;
    let manifest_path = root.join("solverforge.app.toml");
    let cargo_path = root.join("Cargo.toml");
    if !manifest_path.is_file() || !cargo_path.is_file() {
        return Err(refuse(
            "not_a_project",
            format!(
                "{} is not a solverforge-cli project: it needs solverforge.app.toml and Cargo.toml (create one with `solverforge new`)",
                root.display()
            ),
        ));
    }
    if !root.join("src/lib.rs").is_file() {
        return Err(refuse(
            "not_a_project",
            format!(
                "{} has no src/lib.rs; Studio links the project as a library",
                root.display()
            ),
        ));
    }
    let parse = |path: &Path| -> Result<toml::Table, CustomError> {
        text_at(path).parse().map_err(|e: toml::de::Error| {
            refuse("not_a_project", format!("{}: {e}", path.display()))
        })
    };
    let app = parse(&manifest_path)?;
    let cargo = parse(&cargo_path)?;
    let found = dependency_version(cargo.get("dependencies").and_then(|d| d.get("solverforge")));
    let compatible = found
        .as_deref()
        .and_then(|spec| semver::VersionReq::parse(spec).ok())
        .zip(semver::Version::parse(solverforge).ok())
        .is_some_and(|(req, version)| req.matches(&version));
    if !compatible {
        let shown = found.clone().unwrap_or_else(|| "(none)".into());
        return Err(CustomError {
            code: "version_mismatch",
            message: format!(
                "the project depends on solverforge {shown}; Studio hosts solverforge {solverforge}. Set `solverforge = {{ version = \"{solverforge}\", ... }}` in Cargo.toml (solverforge-cli projects generated for that release already do) and build it once."
            ),
            detail: json!({"project": found, "workbench": solverforge}),
        });
    }
    let solution = app.get("solution").and_then(toml::Value::as_table);
    let solution_name = solution
        .and_then(|s| s.get("name"))
        .and_then(toml::Value::as_str);
    if solution_name != Some("Plan") {
        return Err(refuse(
            "unsupported_project",
            format!(
                "Studio hosts projects whose planning solution is domain::Plan; this one is {solution_name:?}"
            ),
        ));
    }
    let records: Vec<Record> = table_list(&app, "facts")
        .iter()
        .chain(table_list(&app, "entities"))
        .map(|entry| record(&root, entry))
        .collect();
    let by_plural = |plural: &str| records.iter().find(|r| r.plural == plural).cloned();
    let mut variables = Vec::new();
    for entry in table_list(&app, "variables") {
        if entry.get("enabled").and_then(toml::Value::as_bool) == Some(false) {
            continue;
        }
        let field = entry
            .get("field")
            .and_then(toml::Value::as_str)
            .unwrap_or_default()
            .to_string();
        let owner = entry
            .get("entity_plural")
            .and_then(toml::Value::as_str)
            .unwrap_or_default();
        let entity = by_plural(owner).ok_or_else(|| {
            refuse(
                "unsupported_project",
                format!("variable {field} names an unknown collection {owner:?}"),
            )
        })?;
        let kind = entry
            .get("kind")
            .and_then(toml::Value::as_str)
            .unwrap_or_default();
        let list = match kind {
            "scalar" => false,
            "list" => true,
            other => {
                return Err(refuse(
                    "unsupported_project",
                    format!("variable {field} has kind {other:?}"),
                ));
            }
        };
        let target = entry
            .get(if list { "elements" } else { "range" })
            .and_then(toml::Value::as_str)
            .and_then(by_plural);
        if list && target.is_none() {
            return Err(refuse(
                "unsupported_project",
                format!("list variable {field} names no element collection"),
            ));
        }
        variables.push(Variable {
            entity,
            field,
            list,
            target,
        });
    }
    let mut warnings = Vec::new();
    let constraints: Vec<Constraint> = table_list(&app, "constraints")
        .iter()
        .filter(|e| e.get("enabled").and_then(toml::Value::as_bool) != Some(false))
        .map(|e| constraint(&root, e, &mut warnings))
        .collect();
    let score = solution
        .and_then(|s| s.get("score"))
        .and_then(toml::Value::as_str)
        .unwrap_or("HardSoftScore")
        .to_string();
    if !score.contains("Medium")
        && let Some(medium) = constraints.iter().find(|c| c.level == "Medium")
    {
        return Err(refuse(
            "unsupported_project",
            format!(
                "constraint {} is MEDIUM but the score type {score} has no medium level",
                medium.name
            ),
        ));
    }
    let weights_field = weights_field(&root);
    if weights_field.is_none() {
        warnings.push(
            "the plan has no #[constraint_weights] field, so profiles cannot weight its constraints: add `#[constraint_weights] #[serde(default)] pub constraint_weights: ConstraintWeights,` to Plan in src/domain/plan.rs, initialise it with `ConstraintWeights::default()` in Plan::new, and register the project again".into(),
        );
    }
    let semantics = declared::parse(&app)?;
    let package = cargo.get("package").and_then(toml::Value::as_table);
    let project = Project {
        crate_name: package
            .and_then(|p| p.get("name"))
            .and_then(toml::Value::as_str)
            .unwrap_or_default()
            .to_string(),
        version: package
            .and_then(|p| p.get("version"))
            .and_then(toml::Value::as_str)
            .unwrap_or("0.0.0")
            .to_string(),
        root,
        solverforge: solverforge.to_string(),
        score,
        records,
        variables,
        constraints,
        weights_field,
        semantics,
        warnings,
    };
    // A declaration Studio cannot draw refuses the project here, before a
    // build, instead of drawing a board in silence.
    declared::render(&project)?;
    Ok(project)
}

/// Hash of every file that goes into the project's build.
pub(super) fn tree_hash(root: &Path) -> String {
    fn walk(root: &Path, dir: &Path, digest: &mut Sha256) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<std::fs::DirEntry> = entries.filter_map(Result::ok).collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        let (dirs, files): (Vec<_>, Vec<_>) = entries.into_iter().partition(|e| e.path().is_dir());
        for file in files {
            let path = file.path();
            let relative = path.strip_prefix(root).unwrap_or(&path);
            digest.update(relative.to_string_lossy().replace('\\', "/").as_bytes());
            digest.update([0]);
            let mut bytes = Vec::new();
            if std::fs::File::open(&path)
                .and_then(|mut f| f.read_to_end(&mut bytes))
                .is_ok()
            {
                digest.update(&bytes);
            }
            digest.update([0]);
        }
        for sub in dirs {
            if !SKIPPED_DIRS.iter().any(|s| sub.file_name() == *s) {
                walk(root, &sub.path(), digest);
            }
        }
    }
    let mut digest = Sha256::new();
    walk(root, root, &mut digest);
    hex_digest(&digest.finalize())
}

/// What a registered engine is built from: the project, the host and this
/// generator. A change to any needs a new engine.
pub(super) fn custom_version(project_root: &Path) -> Result<String, CustomError> {
    let source = sources()?;
    let host = tree_hash(&source.join("host"));
    let runtime = host_solverforge(&source)?;
    let generator = hex_digest(&Sha256::digest(GENERATOR.concat().as_bytes()));
    let text = format!("{}:{host}:{runtime}:{generator}", tree_hash(project_root));
    Ok(hex_digest(&Sha256::digest(text.as_bytes())))
}

/// Whether a registered project changed since its engine was built.
pub(super) fn changed_since(source: &str, version: &str) -> Value {
    let root = Path::new(source);
    if !root.is_dir() {
        return Value::Null;
    }
    custom_version(root).map_or(Value::Null, |current| json!(current != version))
}

fn id_pattern() -> Regex {
    Regex::new(r"^[a-z][a-z0-9-]{1,47}$").unwrap()
}

pub(super) fn default_id(project: &Project) -> String {
    let slug = Regex::new(r"[^a-z0-9]+")
        .unwrap()
        .replace_all(&project.crate_name.to_lowercase(), "-")
        .trim_matches('-')
        .to_string();
    if id_pattern().is_match(&slug) {
        slug
    } else {
        let id: String = format!("custom-{slug}").chars().take(48).collect();
        id.trim_end_matches('-').to_string()
    }
}

// ---- code generation -------------------------------------------------------

fn rust_str(text: &str) -> String {
    format!(
        "\"{}\"",
        text.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', " ")
    )
}

fn toml_str(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn group(level: &str) -> &'static str {
    match level {
        "Hard" => "Hard rules",
        "Medium" => "Medium rules",
        _ => "Soft goals",
    }
}

fn name_arms(project: &Project, by_index: bool) -> String {
    let mut arms = Vec::new();
    for record in &project.records {
        let make = record.id_field.as_ref().map(|id| {
            let label = record
                .label_field
                .as_ref()
                .map_or_else(|| "\"\"".to_string(), |l| format!("record.{l}.as_str()"));
            format!("named(record.{id}.to_string(), {label})")
        });
        let ty = rust_str(&record.type_name);
        let plural = &record.plural;
        arms.push(match (by_index, &make, &record.id_field) {
            (true, Some(make), _) => format!("        {ty} => plan.{plural}.get(index).map(|record| {make}),"),
            (true, None, _) => format!(
                "        {ty} => plan.{plural}.get(index).map(|_| named(format!(\"{}#{{index}}\"), \"\")),",
                record.type_name
            ),
            (false, Some(make), Some(id)) => format!(
                "        {ty} => plan\n            .{plural}\n            .iter()\n            .find(|record| record.{id}.to_string() == planning_id)\n            .map(|record| {make}),"
            ),
            _ => format!(
                "        {ty} => planning_id\n            .parse::<usize>()\n            .ok()\n            .and_then(|index| Self::name_at(plan, type_name, index)),"
            ),
        });
    }
    arms.join("\n")
}

/// The generated engine's `main.rs`.
pub(super) fn render_main(project: &Project, model_id: &str, name: &str) -> String {
    let lib = "app";
    let (view_kind, view_body, view_fns) =
        declared::render(project).expect("inspect refuses semantics it cannot draw");
    let lists: Vec<&Variable> = project.variables.iter().filter(|v| v.list).collect();
    let scalars: Vec<&Variable> = project.variables.iter().filter(|v| !v.list).collect();
    let catalog = project
        .constraints
        .iter()
        .map(|c| {
            format!(
                "            ConstraintInfo {{\n                name: {},\n                group: {},\n                level: Level::{},\n                description: {},\n            }},",
                rust_str(&c.name),
                rust_str(group(c.level)),
                c.level,
                rust_str(&c.description)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let mut kpis = Vec::new();
    for v in &scalars {
        let e = &v.entity;
        kpis.push(format!(
            "        let open = plan.{p}.iter().filter(|record| record.{f}.is_none()).count();\n        out.push(kpi({}, {}, plan.{p}.len() - open));\n        out.push(kpi({}, {}, open));",
            rust_str(&format!("{}_{}_assigned", e.plural, v.field)),
            rust_str(&format!("{} assigned", pascal(&e.plural))),
            rust_str(&format!("{}_{}_open", e.plural, v.field)),
            rust_str(&format!("{} unassigned", pascal(&e.plural))),
            p = e.plural,
            f = v.field,
        ));
    }
    for v in &lists {
        let t = v
            .target
            .as_ref()
            .expect("inspect refuses list variables without elements");
        kpis.push(format!(
            "        let placed: usize = plan.{o}.iter().map(|owner| owner.{f}.len()).sum();\n        out.push(kpi({}, {}, placed));\n        out.push(kpi({}, {}, plan.{t}.len().saturating_sub(placed)));",
            rust_str(&format!("{}_assigned", t.plural)),
            rust_str(&format!("{} assigned", pascal(&t.plural))),
            rust_str(&format!("{}_open", t.plural)),
            rust_str(&format!("{} unassigned", pascal(&t.plural))),
            o = v.entity.plural,
            f = v.field,
            t = t.plural,
        ));
    }
    let mut list_fns = Vec::new();
    let mut list_vars = Vec::new();
    for v in &lists {
        let (o, t, f) = (
            &v.entity,
            v.target.as_ref().expect("checked by inspect"),
            &v.field,
        );
        let key = format!("{}_{f}", o.plural);
        list_fns.push(format!(
            "fn {key}_list(plan: &Plan, owner: usize) -> &[usize] {{\n    &plan.{op}[owner].{f}\n}}\n\nfn {key}_insert(plan: &mut Plan, owner: usize, position: usize, element: usize) {{\n    plan.{op}[owner].{f}.insert(position, element);\n}}\n\nfn {key}_remove(plan: &mut Plan, owner: usize, position: usize) -> usize {{\n    plan.{op}[owner].{f}.remove(position)\n}}\n",
            op = o.plural
        ));
        list_vars.push(format!(
            "        ListVar {{\n            owner_type: {},\n            owner_descriptor: entity_descriptor({}),\n            element_type: {},\n            owner_count: |plan| plan.{op}.len(),\n            element_count: |plan| plan.{tp}.len(),\n            list: {key}_list,\n            insert: {key}_insert,\n            remove: {key}_remove,\n        }},",
            rust_str(&o.type_name),
            rust_str(&o.plural),
            rust_str(&t.type_name),
            op = o.plural,
            tp = t.plural,
        ));
    }
    let weights = project.weights_field.as_ref().map_or_else(String::new, |field| {
        format!("\n    fn weights_mut(plan: &mut Plan) -> Option<&mut ConstraintWeights> {{\n        Some(&mut plan.{field})\n    }}\n")
    });
    let fill_body = if !lists.is_empty() && !scalars.is_empty() {
        "        let lists = lists();\n        let list_fill = fill::list::<Self>(plan.clone(), request, &lists);\n        if request.apply.is_some() {\n            return match list_fill {\n                Err(error) if error.code == \"unknown_item\" => fill::scalar::<Self>(plan, request),\n                answer => answer,\n            };\n        }\n        let FillAnswer::Options(mut items) = list_fill? else {\n            unreachable!(\"fill without apply answers with options\")\n        };\n        if let FillAnswer::Options(more) = fill::scalar::<Self>(plan, request)? {\n            items.extend(more);\n        }\n        Ok(FillAnswer::Options(items))".to_string()
    } else if !lists.is_empty() {
        "        fill::list::<Self>(plan, request, &lists())".to_string()
    } else {
        "        fill::scalar::<Self>(plan, request)".to_string()
    };
    let mut types: Vec<&str> = project
        .records
        .iter()
        .map(|r| r.type_name.as_str())
        .collect();
    types.sort();
    types.dedup();
    let manager_imports = if project.weights_field.is_some() {
        "ConstraintSet, ConstraintWeights, SolverManager"
    } else {
        "ConstraintSet, SolverManager"
    };
    format!(
        r#"//! The SolverForge Studio engine for the solverforge-cli project `{crate_name}`.
//!
//! Generated by SolverForge Studio when the project was registered, and
//! regenerated on every registration: edit the project, not this file.

use solverforge::domain::SolutionDescriptor;
use solverforge::prelude::*;
use solverforge::{{{manager_imports}}};
use solverforge_workbench_host::fill::{{self, FillAnswer, FillRequest, ListVar}};
use solverforge_workbench_host::view::{{self, View}};
#[allow(unused_imports)]
use solverforge_workbench_host::view::declared;
use solverforge_workbench_host::{{
    entry, run, Analysis, ConstraintInfo, EngineError, EntityName, Kpi, Level, Model,
}};
use {lib}::domain::Plan;
#[allow(unused_imports)]
use {lib}::domain::{{{types}}};

struct Custom;

impl Model for Custom {{
    type Plan = Plan;

    fn id() -> &'static str {{
        {id}
    }}

    fn name() -> &'static str {{
        {name}
    }}

    fn constraints() -> impl ConstraintSet<Plan, {score}> {{
        {lib}::constraints::create_constraints()
    }}

    fn manager() -> &'static SolverManager<Plan> {{
        static MANAGER: SolverManager<Plan> = SolverManager::new();
        &MANAGER
    }}

    fn demos() -> Vec<&'static str> {{
        let first = {lib}::data::default_demo_data();
        std::iter::once(first)
            .chain(
                {lib}::data::available_demo_data()
                    .iter()
                    .copied()
                    .filter(|demo| *demo != first),
            )
            .map(|demo| demo.id())
            .collect()
    }}

    fn demo(id: &str) -> Option<Plan> {{
        {lib}::data::available_demo_data()
            .iter()
            .copied()
            .find(|demo| demo.id().eq_ignore_ascii_case(id))
            .map({lib}::data::generate)
    }}

    fn descriptor() -> SolutionDescriptor {{
        Plan::descriptor()
    }}
{weights}
    fn catalog() -> Vec<ConstraintInfo> {{
        vec![
{catalog}
        ]
    }}

    #[allow(unused_mut)]
    fn kpis(plan: &Plan) -> Vec<Kpi> {{
        let mut out = Vec::new();
{kpis}
        out
    }}

    fn name_at(plan: &Plan, type_name: &str, index: usize) -> Option<EntityName> {{
        match type_name {{
{arms_index}
            _ => None,
        }}
    }}

    fn name_entity(plan: &Plan, type_name: &str, planning_id: &str) -> Option<EntityName> {{
        match type_name {{
{arms_id}
            _ => None,
        }}
    }}

    fn view_kind() -> Option<&'static str> {{
        Some({view_kind})
    }}

    fn view(plan: &Plan, analysis: &Analysis) -> Option<View> {{
{view_body}
    }}

    fn fill(plan: Plan, request: &FillRequest) -> Result<FillAnswer<Plan>, EngineError> {{
{fill_body}
    }}
}}

/// A record's id and the label people read: its name, or the id when it has none.
fn named(id: String, label: &str) -> EntityName {{
    let label = if label.is_empty() {{ id.clone() }} else {{ label.to_string() }};
    EntityName {{ id: Some(id), label }}
}}

#[allow(dead_code)]
fn kpi(id: &'static str, label: &'static str, value: usize) -> Kpi {{
    Kpi {{ id, label, value: value as f64, unit: "" }}
}}

#[allow(dead_code)]
fn entity_descriptor(field: &str) -> usize {{
    Plan::descriptor()
        .entity_descriptors
        .iter()
        .position(|entity| entity.solution_field == field)
        .expect("every list owner is a planning entity collection")
}}

{list_fns}
{view_fns}
fn lists() -> Vec<ListVar<Plan>> {{
    vec![
{list_vars}
    ]
}}

fn main() {{
    std::process::exit(run(env!("CARGO_PKG_VERSION"), &[entry::<Custom>()]));
}}
"#,
        crate_name = project.crate_name,
        types = types.join(", "),
        id = rust_str(model_id),
        name = rust_str(name),
        score = project.score,
        kpis = kpis.join("\n"),
        arms_index = name_arms(project, true),
        arms_id = name_arms(project, false),
        list_fns = list_fns.join("\n"),
        list_vars = list_vars.join("\n"),
        view_kind = rust_str(&view_kind),
        view_body = view_body,
        view_fns = view_fns,
    )
}

/// "crew-tasks" → "Crew Tasks", as a registration names a project.
fn title(crate_name: &str) -> String {
    crate_name
        .split(['-', '_', ' '])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            chars
                .next()
                .map(|c| {
                    c.to_uppercase()
                        .chain(chars.flat_map(char::to_lowercase))
                        .collect::<String>()
                })
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn binary_name(model_id: &str) -> String {
    format!("solverforge-workbench-{model_id}")
}

/// The generated engine's `Cargo.toml`: the project as a library, the
/// engine host, and the exact SolverForge release the host is built on.
pub(super) fn render_cargo(project: &Project, model_id: &str, host: &Path) -> String {
    format!(
        "# Generated by SolverForge Studio for {root}; regenerated on every registration.\n[package]\nname = \"solverforge-workbench-custom-{model_id}\"\nversion = \"{version}\"\nedition = \"2021\"\npublish = false\n\n[workspace]\n\n[[bin]]\nname = \"{binary}\"\npath = \"src/main.rs\"\n\n[dependencies]\napp = {{ package = {crate_name}, path = {root_path} }}\nsolverforge-workbench-host = {{ path = {host_path} }}\nsolverforge = {{ version = \"={solverforge}\", features = [\"serde\"] }}\n\n[profile.release]\nlto = \"thin\"\ncodegen-units = 1\nstrip = true\n",
        root = project.root.display(),
        version = project.version,
        binary = binary_name(model_id),
        crate_name = toml_str(&project.crate_name),
        root_path = toml_str(&project.root.to_string_lossy()),
        host_path = toml_str(&host.to_string_lossy()),
        solverforge = project.solverforge,
    )
}

// ---- build -----------------------------------------------------------------

fn build_env() -> Vec<(String, std::ffi::OsString)> {
    BUILD_ENV_KEYS
        .iter()
        .filter_map(|k| std::env::var_os(k).map(|v| (k.to_string(), v)))
        .collect()
}

fn cargo() -> Result<PathBuf, CustomError> {
    let exe = format!("cargo{}", std::env::consts::EXE_SUFFIX);
    let on_path = std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .map(|d| d.join(&exe))
        .find(|p| p.is_file());
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(|h| PathBuf::from(h).join(".cargo/bin").join(&exe));
    on_path.or(home.filter(|p| p.is_file())).ok_or_else(|| {
        refuse("cargo_missing", "building a custom model needs a Rust toolchain: install rustup (https://rustup.rs) and try again")
    })
}

/// Progress of one build as it is recorded.
struct Progress<'a> {
    conn: Option<&'a rusqlite::Connection>,
    build: &'a str,
    phase: String,
    compiled: usize,
    total: usize,
    log: std::collections::VecDeque<String>,
    written: Instant,
}

impl Progress<'_> {
    fn report(
        &mut self,
        phase: Option<&str>,
        compiled: Option<usize>,
        total: Option<usize>,
        line: Option<&str>,
    ) {
        let moved = phase.is_some_and(|p| p != self.phase);
        if let Some(phase) = phase {
            self.phase = phase.to_string();
        }
        if let Some(compiled) = compiled {
            self.compiled = compiled;
        }
        if let Some(total) = total {
            self.total = total;
        }
        if let Some(line) = line.filter(|l| !l.is_empty()) {
            self.log.push_back(line.to_string());
            while self.log.len() > LOG_LINES {
                self.log.pop_front();
            }
        }
        if moved || self.written.elapsed() >= WRITE_INTERVAL {
            self.flush();
        }
    }

    fn flush(&mut self) {
        self.written = Instant::now();
        let log: Vec<&str> = self.log.iter().map(String::as_str).collect();
        let Some(conn) = self.conn else { return };
        let _ = conn.execute(
            "UPDATE wb_builds SET phase=?1, compiled=?2, total=?3, log=?4 WHERE id=?5",
            params![
                self.phase,
                self.compiled as i64,
                self.total as i64,
                log.join("\n"),
                self.build
            ],
        );
    }
}

fn compiler(
    cargo: &Path,
    dir: &Path,
    env: &[(String, std::ffi::OsString)],
) -> Option<(String, String)> {
    let rustc = cargo.with_file_name(format!("rustc{}", std::env::consts::EXE_SUFFIX));
    let rustc = if rustc.is_file() {
        rustc
    } else {
        PathBuf::from("rustc")
    };
    let output = crate::process::background(rustc)
        .current_dir(dir)
        .arg("-vV")
        .env_clear()
        .envs(env.iter().map(|(k, v)| (k, v)))
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let rustc = String::from_utf8(output.stdout).ok()?;
    let target = rustc
        .lines()
        .find_map(|l| l.strip_prefix("host: "))?
        .to_owned();
    Some((rustc, target))
}

/// How many packages the build compiles; resolving also fetches the
/// registry index and the sources, so it is the build's first step.
fn crate_count(
    cargo: &Path,
    manifest: &Path,
    target: &str,
    env: &[(String, std::ffi::OsString)],
) -> Result<usize, CustomError> {
    let dir = manifest
        .parent()
        .ok_or_else(|| refuse("build_failed", "Missing crate directory"))?;
    let resolve = |offline: bool| {
        let mut command = crate::process::background(cargo);
        command
            .current_dir(dir)
            .args(["metadata", "--format-version", "1", "--manifest-path"])
            .arg(manifest)
            .args(["--filter-platform", target])
            .env_clear()
            .envs(env.iter().map(|(k, v)| (k, v)));
        if offline {
            command.arg("--offline");
        }
        command
            .output()
            .map_err(|e| refuse("build_failed", e.to_string()))
    };
    // New engine workspaces lack a lockfile. Resolve locally before Cargo
    // refreshes the index. On a miss, keep Cargo's configured network policy.
    let mut output = resolve(true)?;
    if !output.status.success()
        && !env
            .iter()
            .any(|(key, value)| key == "CARGO_NET_OFFLINE" && value == "true")
    {
        output = resolve(false)?;
    }
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(CustomError {
            code: "build_failed",
            message: "cargo could not resolve the project's dependencies".into(),
            detail: json!({
                "errors": stderr.lines().filter(|l| l.starts_with("error")).take(40).collect::<Vec<_>>(),
                "log_tail": tail(&stderr),
            }),
        });
    }
    let metadata: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
    Ok(metadata["resolve"]["nodes"].as_array().map_or(0, Vec::len))
}

fn tail(text: &str) -> String {
    let start = text.len().saturating_sub(4000);
    let start = (start..text.len())
        .find(|i| text.is_char_boundary(*i))
        .unwrap_or(text.len());
    text[start..].to_string()
}

struct BuiltEngine {
    engine: PathBuf,
    rustc: String,
    target: String,
}

/// Generates the engine crate and records the compiler used in its build environment.
fn build(
    project: &Project,
    model_id: &str,
    name: &str,
    custom_dir: &Path,
    target_dir: &Path,
    progress: &mut Progress,
) -> Result<BuiltEngine, CustomError> {
    let sources = sources()?;
    let crate_dir = custom_dir.join(model_id).join("engine");
    let fingerprint = handoff::source::fingerprint(&project.root).ok();
    std::fs::create_dir_all(crate_dir.join("src"))
        .map_err(|e| refuse("build_failed", e.to_string()))?;
    let manifest = crate_dir.join("Cargo.toml");
    std::fs::write(
        &manifest,
        render_cargo(project, model_id, &sources.join("host")),
    )
    .and_then(|()| {
        std::fs::write(
            crate_dir.join("src/main.rs"),
            render_main(project, model_id, name),
        )
    })
    .map_err(|e| refuse("build_failed", e.to_string()))?;
    let cargo = cargo()?;
    let mut env = build_env();
    // Cargo found outside PATH (~/.cargo/bin under a desktop launch) runs
    // rustc from beside itself: that directory leads the build's PATH.
    if let Some(dir) = cargo.parent() {
        let rest = std::env::var_os("PATH").unwrap_or_default();
        let joined = std::env::join_paths(
            std::iter::once(dir.to_path_buf()).chain(std::env::split_paths(&rest)),
        )
        .unwrap_or(rest);
        env.retain(|(k, _)| k != "PATH");
        env.push(("PATH".into(), joined));
    }
    env.push(("CARGO_TARGET_DIR".into(), target_dir.as_os_str().to_owned()));
    progress.report(
        Some("Resolving dependencies"),
        None,
        None,
        Some(&format!(
            "building {model_id} from {}",
            project.root.display()
        )),
    );
    let (rustc, target) = compiler(&cargo, &crate_dir, &env).ok_or_else(|| {
        refuse(
            "build_failed",
            "Cannot identify the compiler with rustc -vV",
        )
    })?;
    let total = crate_count(&cargo, &manifest, &target, &env)?;
    progress.report(Some("Compiling"), Some(0), Some(total), None);
    let mut child = crate::process::background(&cargo)
        .args([
            "build",
            "--release",
            "--locked",
            "--message-format=json-render-diagnostics",
            "--manifest-path",
        ])
        .arg(&manifest)
        .current_dir(&crate_dir)
        .env_clear()
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| refuse("build_failed", e.to_string()))?;
    let stderr = child.stderr.take().expect("piped");
    let (lines, receive) = std::sync::mpsc::channel::<String>();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if lines.send(line).is_err() {
                break;
            }
        }
    });
    let stdout = child.stdout.take().expect("piped");
    let (messages, artifacts) = std::sync::mpsc::channel::<String>();
    let parser = std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Ok(message) = serde_json::from_str::<Value>(&line)
                && message["reason"] == "compiler-artifact"
                && let Some(package) = message["package_id"].as_str()
                && messages.send(package.to_string()).is_err()
            {
                break;
            }
        }
    });
    let started = Instant::now();
    let mut compiled = std::collections::HashSet::new();
    let mut stderr_text = String::new();
    let status = loop {
        while let Ok(line) = receive.try_recv() {
            stderr_text.push_str(&line);
            stderr_text.push('\n');
            progress.report(None, None, None, Some(&line));
        }
        while let Ok(package) = artifacts.try_recv() {
            if compiled.insert(package) {
                progress.report(
                    Some("Compiling"),
                    Some(compiled.len().min(total)),
                    Some(total),
                    None,
                );
            }
        }
        if let Ok(Some(status)) = child.try_wait() {
            break status;
        }
        if started.elapsed() > BUILD_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(refuse(
                "build_timeout",
                format!(
                    "building {model_id} took longer than {} minutes",
                    BUILD_TIMEOUT.as_secs() / 60
                ),
            ));
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let _ = reader.join();
    let _ = parser.join();
    for line in receive.try_iter() {
        stderr_text.push_str(&line);
        stderr_text.push('\n');
        progress.report(None, None, None, Some(&line));
    }
    if !status.success() {
        let errors: Vec<&str> = stderr_text
            .lines()
            .filter(|l| {
                l.starts_with("error") || l.starts_with("  -->") || l.starts_with("warning: unused")
            })
            .take(40)
            .collect();
        return Err(CustomError {
            code: "build_failed",
            message: format!(
                "cargo could not build {model_id}; fix the project and register it again"
            ),
            detail: json!({"errors": errors, "log_tail": tail(&stderr_text)}),
        });
    }
    progress.report(Some("Compiling"), Some(total), Some(total), None);
    let suffix = std::env::consts::EXE_SUFFIX;
    let built = target_dir
        .join("release")
        .join(format!("{}{suffix}", binary_name(model_id)));
    // Runs and experiment judges retain this path. Only publish it through
    // wb_models after describe succeeds; never replace an earlier build.
    let revision = custom_dir.join(model_id).join(progress.build);
    let engine = revision.join(format!("{}{suffix}", binary_name(model_id)));
    std::fs::create_dir(&revision)
        .and_then(|_| std::fs::create_dir(revision.join("src")))
        .and_then(|_| {
            for file in ["Cargo.toml", "Cargo.lock", "src/main.rs"] {
                std::fs::copy(crate_dir.join(file), revision.join(file))?;
            }
            if let Some(hash) = fingerprint {
                let mut portable = project.clone();
                portable.root = PathBuf::from("model");
                std::fs::write(
                    revision.join("portable.toml"),
                    render_cargo(&portable, model_id, Path::new("runtime/host")),
                )?;
                std::fs::write(revision.join("source.sha256"), hash)?;
            }
            std::fs::copy(&built, &engine)
        })
        .map_err(|e| {
            refuse(
                "build_failed",
                format!("the built engine could not be installed: {e}"),
            )
        })?;
    Ok(BuiltEngine {
        engine,
        rustc,
        target,
    })
}

/// Compile in a private directory below the registered revision. Nothing in
/// this tree participates in model discovery or replaces the measured engine.
pub(super) fn check_build(
    service: &Service,
    model: &str,
    source: &Path,
) -> Result<PathBuf, ServiceError> {
    use std::fs;
    let failed = |e: std::io::Error| ServiceError::new("check_build", e.to_string());
    service.require_current_build(model)?;
    let registered = engine_for(&service.conn, model)?;
    let revision = registered.parent().ok_or_else(engine_missing)?;
    let check_id = studio_project::BuildId::generate().0;
    let dir = revision.join(&check_id);
    let mut files = handoff::source::variant_project(source).map_err(failed)?;
    let solver = files.entry("model/solver.toml".into()).or_default();
    let mut config: toml::Table = toml::from_str(
        std::str::from_utf8(solver).map_err(|e| ServiceError::new("check_build", e.to_string()))?,
    )
    .map_err(|e| ServiceError::new("check_build", format!("{e}")))?;
    config.insert(
        "environment_mode".into(),
        toml::Value::String("full_assert".into()),
    );
    *solver = toml::to_string(&config)
        .map_err(|e| ServiceError::new("check_build", e.to_string()))?
        .into_bytes();
    fs::create_dir(&dir).map_err(failed)?;
    for (name, bytes) in files {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().ok_or_else(engine_missing)?).map_err(failed)?;
        fs::write(path, bytes).map_err(failed)?;
    }
    let project = inspect(&dir.join("model"), &host_solverforge(&sources()?)?)?;
    let mut progress = Progress {
        conn: None,
        build: "check",
        phase: String::new(),
        compiled: 0,
        total: 0,
        log: Default::default(),
        written: Instant::now(),
    };
    let target = target_dir(
        &service
            .service_dir()
            .ok_or_else(engine_missing)?
            .join("custom"),
    );
    let crate_dir = dir.join(model).join("engine");
    fs::create_dir_all(&crate_dir).map_err(failed)?;
    fs::copy(revision.join("Cargo.lock"), crate_dir.join("Cargo.lock")).map_err(failed)?;
    let built = build(&project, model, model, &dir, &target, &mut progress)?;
    service.require_current_build(model)?;
    let identity = json!({"kind":"check","id":check_id,"model":model,"environment_mode":"full_assert",
        "binary_sha256":engine_digest(&built.engine)?,"variant_sha256":engine_digest(&registered)?,"rustc":built.rustc,"target":built.target});
    fs::write(
        built.engine.with_file_name("build.json"),
        identity.to_string(),
    )
    .map_err(failed)?;
    Ok(built.engine)
}

/// Where custom engines and their shared cargo target live.
fn custom_dir(db_path: &Path) -> PathBuf {
    db_path.parent().unwrap_or(Path::new(".")).join("custom")
}

fn target_dir(custom: &Path) -> PathBuf {
    std::env::var_os("STUDIO_CUSTOM_TARGET").map_or_else(|| custom.join("target"), PathBuf::from)
}

/// One build, start to finish, on its own connection: generate, compile,
/// describe, and register the model; or fail with the compiler's errors.
fn run_build(db_path: PathBuf, build_id: String, expected: String) {
    let Ok(conn) = crate::store::open(&db_path) else {
        return;
    };
    let Ok(artifacts) = crate::artifact::ArtifactStore::open(db_path.with_file_name("artifacts"))
    else {
        return;
    };
    let publisher = Service::with_store(conn, artifacts);
    let conn = &publisher.conn;
    let row: Option<(String, String, String)> = conn
        .query_row(
            "SELECT model, name, path FROM wb_builds WHERE id=?1 AND status='queued'",
            params![build_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .ok()
        .flatten();
    let Some((model, name, path)) = row else {
        return;
    };
    let _ = conn.execute(
        "UPDATE wb_builds SET status='building', started_at=?1 WHERE id=?2",
        params![now(), build_id],
    );
    let mut progress = Progress {
        conn: Some(conn),
        build: &build_id,
        phase: String::new(),
        compiled: 0,
        total: 0,
        log: std::collections::VecDeque::new(),
        written: Instant::now(),
    };
    let outcome = (|| -> Result<(), CustomError> {
        let solverforge = host_solverforge(&sources()?)?;
        let project = inspect(Path::new(&path), &solverforge)?;
        let version = custom_version(&project.root)?;
        if project.root != Path::new(&path) || version != expected {
            return Err(refuse(
                "project_changed",
                "Project changed before compilation. Review the project again.",
            ));
        }
        let custom = custom_dir(&db_path);
        let BuiltEngine {
            engine,
            rustc,
            target,
        } = build(
            &project,
            &model,
            &name,
            &custom,
            &target_dir(&custom),
            &mut progress,
        )?;
        progress.report(Some("Reading the model"), None, None, None);
        let mut described = engine_answer(
            &engine,
            &json!({"command": "describe", "model": model}),
            DESCRIBE_TIMEOUT,
        )
        .map_err(|e| {
            refuse(
                "build_failed",
                format!("the built engine did not describe its model: {}", e.message),
            )
        })?;
        described["model"] = json!(model);
        described["name"] = json!(name);
        let source_tree = tree_hash(&project.root);
        let solver = project.root.join("solver.toml");
        let failed_io = |e: std::io::Error| refuse("build_failed", e.to_string());
        let solver_hash = match std::fs::read(&solver) {
            Ok(bytes) => Some(format!("{:x}", Sha256::digest(bytes))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(failed_io(e)),
        };
        if custom_version(&project.root)? != version {
            return Err(refuse(
                "project_changed",
                "Project changed during compilation. Review the project again.",
            ));
        }
        let warnings = json!(project.warnings);
        let (candidate, domain) = handoff::source::identities(&project.root).unwrap_or_default();
        let digest = engine_digest(&engine).map_err(|e| refuse("build_failed", e.message))?;
        let lock = std::fs::read(engine.with_file_name("Cargo.lock")).map_err(failed_io)?;
        let identity = json!({
            "source_tree":source_tree, "cargo_lock_sha256":format!("{:x}", Sha256::digest(lock)),
            "solver_toml_sha256":solver_hash, "rustc":rustc, "target":target,
            "profile":"release", "binary_sha256":digest,
        });
        std::fs::write(engine.with_file_name("build.json"), identity.to_string())
            .map_err(failed_io)?;
        described["build_identity"] = identity;
        progress.flush();
        // A crash cannot publish a new default without its matching build record.
        let failed = |e: rusqlite::Error| refuse("build_failed", e.to_string());
        let tx = conn.unchecked_transaction().map_err(failed)?;
        let updated = tx
            .execute(
                "UPDATE wb_builds SET status='done', phase='Ready', finished_at=?1,
             engine=?2, build_digest=?3, source_version=?4, domain_digest=?6, identity_json=?8,
             (parent_model,parent_revision,variant_patch)=(SELECT parent,revision,patch FROM wb_variants WHERE path=wb_builds.path AND candidate=?7)
             WHERE id=?5 AND status='building'",
                params![now(), engine.to_string_lossy(), digest, version, build_id, domain, candidate, described["build_identity"].to_string()],
            )
            .map_err(failed)?;
        if updated != 1 {
            return Err(refuse("build_failed", "Build is no longer active"));
        }
        tx.execute(
            "INSERT INTO wb_models (id, name, source, engine, version, manifest, warnings, registered_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, source=excluded.source,
               engine=excluded.engine, version=excluded.version, manifest=excluded.manifest,
               warnings=excluded.warnings, registered_at=excluded.registered_at",
            params![
                model,
                name,
                project.root.to_string_lossy(),
                engine.to_string_lossy(),
                version,
                described.to_string(),
                warnings.to_string(),
                now()
            ],
        )
        .map_err(failed)?;
        ensure_demo_datasets(&publisher, &described)
            .map_err(|e| refuse("build_failed", e.message))?;
        tx.commit().map_err(failed)
    })();
    if let Err(error) = outcome {
        progress.flush();
        let mut detail = error.detail;
        detail["code"] = json!(error.code);
        detail["message"] = json!(error.message);
        let _ = conn.execute(
                "UPDATE wb_builds SET status='failed', phase='Failed', error=?1, finished_at=?2 WHERE id=?3 AND status='building'",
                params![detail.to_string(), now(), build_id],
            );
    }
}

/// A build the service that ran it died during fails as interrupted.
pub(crate) fn interrupt_builds(conn: &rusqlite::Connection) -> Result<(), ServiceError> {
    conn.execute(
        "UPDATE wb_builds SET status='failed', phase='Stopped', finished_at=?1, error=?2
         WHERE status IN ('queued','building')",
        params![
            now(),
            json!({"code": "build_interrupted", "message": "the build stopped before it finished"})
                .to_string()
        ],
    )?;
    Ok(())
}

fn build_view(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let error: Option<String> = row.get(10)?;
    let identity: Option<String> = row.get(18)?;
    Ok(json!({
        "id": row.get::<_, String>(0)?,
        "model_id": row.get::<_, String>(1)?,
        "name": row.get::<_, String>(2)?,
        "path": row.get::<_, String>(3)?,
        "status": row.get::<_, String>(4)?,
        "phase": row.get::<_, String>(5)?,
        "compiled": row.get::<_, i64>(6)?,
        "total": row.get::<_, i64>(7)?,
        "log": row.get::<_, String>(8)?,
        "warnings": serde_json::from_str::<Value>(&row.get::<_, String>(9)?).unwrap_or(json!([])),
        "error": error.and_then(|e| serde_json::from_str::<Value>(&e).ok()),
        "created_at": row.get::<_, String>(11)?,
        "started_at": row.get::<_, Option<String>>(12)?,
        "finished_at": row.get::<_, Option<String>>(13)?,
        "build_digest": row.get::<_, Option<String>>(14)?,
        "source_version": row.get::<_, Option<String>>(15)?,
        "parent_model": row.get::<_, Option<String>>(16)?,
        "domain_digest": row.get::<_, Option<String>>(17)?,
        "build_identity": identity.map(|s| serde_json::from_str::<Value>(&s)).transpose().map_err(|e| rusqlite::Error::FromSqlConversionFailure(18, rusqlite::types::Type::Text, Box::new(e)))?,
    }))
}

const BUILD_COLUMNS: &str = "id, model, name, path, status, phase, compiled, total, log, warnings, error, created_at, started_at, finished_at, build_digest, source_version, parent_model, domain_digest, identity_json";

impl Service {
    fn build_record(&self, id: &str) -> Result<Value, ServiceError> {
        self.conn
            .query_row(
                &format!("SELECT {BUILD_COLUMNS} FROM wb_builds WHERE id=?1"),
                params![id],
                build_view,
            )
            .optional()?
            .ok_or_else(|| ServiceError::new("unknown_build", format!("no build has id {id:?}")))
    }

    fn register(&mut self, args: &Value, preview: bool) -> Result<Value, ServiceError> {
        let path = args["path"]
            .as_str()
            .ok_or_else(|| invalid_argument("a project path"))?;
        let root = guards::project_dir(path, self.service_dir().as_deref())?;
        let solverforge = host_solverforge(&sources()?)?;
        let project = inspect(&root, &solverforge)?;
        let model = match args["model"].as_str().filter(|m| !m.is_empty()) {
            Some(model) => model.to_string(),
            None => default_id(&project),
        };
        if !id_pattern().is_match(&model) {
            return Err(ServiceError::new(
                "invalid_id",
                format!(
                    "{model:?} is not a model id: use 2-48 lowercase letters, digits and dashes, starting with a letter"
                ),
            ));
        }
        if describes(self)?.iter().any(|d| d["model"] == *model) {
            return Err(ServiceError::new(
                "id_taken",
                format!("{model} is a stock model; register the project under another id"),
            ));
        }
        let existing: Option<(String, String, String, String)> = self
            .conn
            .query_row(
                "SELECT name, source, version, engine FROM wb_models WHERE id=?1",
                params![model],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        if let Some((_, source, _, _)) = &existing
            && Path::new(source) != project.root
        {
            return Err(ServiceError::new(
                "id_taken",
                format!(
                    "{model} is the project at {source}; register this one under another id, or remove that model first"
                ),
            ));
        }
        let name = match args["name"].as_str().filter(|n| !n.is_empty()) {
            Some(name) => name.to_string(),
            None => existing
                .as_ref()
                .map_or_else(|| title(&project.crate_name), |e| e.0.clone()),
        };
        let version = custom_version(&project.root)?;
        if let Some(candidate) = args.get("candidate") {
            let (current, _) = super::handoff::source::identities(&project.root)
                .map_err(|e| ServiceError::new("unsupported_source", e.to_string()))?;
            if candidate != &current {
                return Err(ServiceError::new(
                    "project_changed",
                    "Variant files differ from the accepted changes.",
                ));
            }
        }
        let review = json!({"path": project.root, "version":version, "model":model, "name":name});
        if preview {
            return Ok(json!({"review":review, "warnings":project.warnings}));
        }
        if args.get("review").is_some_and(|seen| seen != &review) {
            return Err(ServiceError::new(
                "project_changed",
                "The project changed. Review it again before building.",
            ));
        }
        let current = existing.as_ref().is_some_and(|(n, _, v, engine)| {
            *v == version && *n == name && Path::new(engine).is_file()
        });
        if current {
            return Ok(
                json!({"model": self.model_answer(&model)?, "built": false, "build": null,
                             "warnings": project.warnings}),
            );
        }
        let running: Option<(String, String)> = self
            .conn
            .query_row(
                "SELECT id, path FROM wb_builds WHERE model=?1 AND status IN ('queued','building')
                 ORDER BY created_at DESC LIMIT 1",
                params![model],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let build = match running {
            Some((build, path)) if Path::new(&path) == project.root => build,
            Some((_, path)) => {
                return Err(ServiceError::new(
                    "id_taken",
                    format!("{model} is building from {path}. Choose a different model id."),
                ));
            }
            None => {
                let build = studio_project::BuildId::generate().0;
                self.conn.execute(
                    "INSERT INTO wb_builds (id, model, name, path, status, phase, warnings, created_at)
                     VALUES (?1, ?2, ?3, ?4, 'queued', 'Waiting to start', ?5, ?6)",
                    params![build, model, name, project.root.to_string_lossy(), json!(project.warnings).to_string(), now()],
                )?;
                // Builds use their own connection: this one starts once the
                // command commits.
                self.wb_builds.push((build.clone(), version));
                build
            }
        };
        Ok(
            json!({"model": null, "built": true, "build": self.build_record(&build)?,
                  "warnings": project.warnings,
                  "next": "follow the build with workbench.model_build until it is done or failed"}),
        )
    }

    fn model_answer(&mut self, model: &str) -> Result<Value, ServiceError> {
        let mut answer = self.workbench_op("workbench.model", &json!({"model": model}))?;
        Ok(answer["model"].take())
    }

    /// Starts the builds a committed command queued.
    pub(crate) fn builds_committed(&mut self, committed: bool) {
        let builds = std::mem::take(&mut self.wb_builds);
        if !committed {
            return;
        }
        let Some(db_path) = self.conn.path().map(PathBuf::from) else {
            return;
        };
        for (build, version) in builds {
            let db_path = db_path.clone();
            std::thread::spawn(move || run_build(db_path, build, version));
        }
    }

    pub(super) fn custom_op(&mut self, op: &str, args: &Value) -> Result<Value, ServiceError> {
        match op {
            "workbench.model_register" | "workbench.model_preview" => {
                let mut answer = self.register(args, op == "workbench.model_preview")?;
                answer["ok"] = json!(true);
                Ok(answer)
            }
            "workbench.model_build" => {
                if let Some(build) = args["build"].as_str() {
                    return Ok(json!({"ok": true, "build": self.build_record(build)?}));
                }
                let model = args["model"].as_str().unwrap_or_default();
                let mut stmt = self.conn.prepare(&format!(
                    "SELECT {BUILD_COLUMNS} FROM wb_builds WHERE (?1 = '' OR model = ?1)
                     ORDER BY created_at DESC, rowid DESC LIMIT 20"
                ))?;
                let builds: Vec<Value> = stmt
                    .query_map(params![model], build_view)?
                    .collect::<Result<_, _>>()?;
                Ok(json!({"ok": true, "builds": builds}))
            }
            "workbench.model_remove" => {
                let model = args["model"]
                    .as_str()
                    .ok_or_else(|| invalid_argument("a model id"))?;
                let custom: bool = self.conn.query_row(
                    "SELECT count(*) > 0 FROM wb_models WHERE id=?1",
                    params![model],
                    |r| r.get(0),
                )?;
                if !custom {
                    described(self, model)?;
                    return Err(ServiceError::new(
                        "stock_model",
                        format!("{model} is a stock model; only custom models can be removed"),
                    ));
                }
                let busy: i64 = self.conn.query_row(
                    "SELECT count(*) FROM wb_runs WHERE model=?1 AND status IN ('queued','solving')",
                    params![model],
                    |r| r.get(0),
                )?;
                if busy > 0 {
                    return Err(ServiceError::new(
                        "model_busy",
                        format!("{model} has {busy} solve(s) queued or running; cancel them first"),
                    ));
                }
                self.verify_impact(args, "model", model)?;
                self.require_disposable("model", model)?;
                let keep = match args.get("keep_data") {
                    None => false,
                    Some(value) => value
                        .as_bool()
                        .ok_or_else(|| invalid_argument("a boolean keep_data"))?,
                };
                if keep {
                    // As with an imported definition, the manifest and all evidence
                    // remain readable until the project is built again.
                    self.conn
                        .execute("UPDATE wb_models SET engine='' WHERE id=?1", [model])?;
                    if let Some(db) = self.conn.path() {
                        self.removed_engine = Some(custom_dir(Path::new(db)).join(model));
                    }
                    return Ok(json!({"ok":true,"removed_engine":model,"retained":true}));
                }
                self.conn.execute(
                    "DELETE FROM wb_run_points WHERE run IN (SELECT id FROM wb_runs WHERE model=?1)",
                    params![model],
                )?;
                for table in [
                    "wb_runs",
                    "wb_datasets",
                    "wb_profiles",
                    "wb_builds",
                    "wb_demos_made",
                ] {
                    self.conn.execute(
                        &format!("DELETE FROM {table} WHERE model=?1"),
                        params![model],
                    )?;
                }
                self.conn
                    .execute("DELETE FROM wb_models WHERE id=?1", params![model])?;
                // The project itself is left as it is; only Studio's engine goes.
                if let Some(db) = self.conn.path() {
                    self.removed_engine = Some(custom_dir(Path::new(db)).join(model));
                }
                Ok(json!({"ok": true, "removed": model}))
            }
            _ => Err(ServiceError::new("unknown_op", format!("unknown op {op}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    //! Upstream tests/test_custom.py, the parts that read and generate.
    use super::*;

    fn fixtures() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/custom")
    }

    fn release() -> String {
        host_solverforge(&sources().unwrap()).unwrap()
    }

    fn copy(name: &str) -> PathBuf {
        let to = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/custom-fixtures")
            .join(format!("{name}-{}-{}", std::process::id(), rand_suffix()));
        copy_dir(&fixtures().join(name), &to);
        to
    }

    fn rand_suffix() -> String {
        studio_project::BuildId::generate().0
    }

    fn copy_dir(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap().flatten() {
            let path = entry.path();
            let name = entry.file_name();
            if name == "target" || name == "Cargo.lock" {
                continue;
            }
            if path.is_dir() {
                copy_dir(&path, &to.join(name));
            } else {
                std::fs::copy(&path, to.join(name)).unwrap();
            }
        }
    }

    #[test]
    fn a_scalar_project_is_read_from_its_manifest_and_sources() {
        let found = inspect(&fixtures().join("crew-tasks"), &release()).unwrap();
        assert_eq!(found.crate_name, "crew-tasks");
        assert_eq!(found.solverforge, release());
        let records: Vec<(&str, &str, Option<&str>, Option<&str>)> = found
            .records
            .iter()
            .map(|r| {
                (
                    r.type_name.as_str(),
                    r.plural.as_str(),
                    r.id_field.as_deref(),
                    r.label_field.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            records,
            [
                ("Resource", "resources", Some("id"), Some("name")),
                ("Task", "tasks", Some("id"), Some("name"))
            ]
        );
        let [variable] = found.variables.as_slice() else {
            panic!("one variable")
        };
        assert_eq!(
            (
                variable.entity.type_name.as_str(),
                variable.field.as_str(),
                variable.list,
                variable.target.as_ref().unwrap().type_name.as_str()
            ),
            ("Task", "resource_idx", false, "Resource")
        );
        let constraints: Vec<(&str, &str)> = found
            .constraints
            .iter()
            .map(|c| (c.name.as_str(), c.level))
            .collect();
        assert_eq!(
            constraints,
            [
                ("assign_every_task", "Hard"),
                ("skill_match", "Hard"),
                ("spread_hours", "Soft")
            ]
        );
        assert_eq!(
            found.constraints[1].description,
            "a task goes to a crew member who works its trade."
        );
        assert_eq!(found.weights_field.as_deref(), Some("constraint_weights"));
        assert!(found.warnings.is_empty(), "{:?}", found.warnings);
    }

    #[test]
    fn a_list_project_names_its_element_collection_and_misses_weights() {
        let found = inspect(&fixtures().join("route-visits"), &release()).unwrap();
        let [variable] = found.variables.as_slice() else {
            panic!("one variable")
        };
        assert_eq!(
            (
                variable.entity.type_name.as_str(),
                variable.field.as_str(),
                variable.list,
                variable.target.as_ref().unwrap().type_name.as_str()
            ),
            ("Route", "visits", true, "Visit")
        );
        assert!(found.weights_field.is_none());
        assert!(
            found
                .warnings
                .iter()
                .any(|w| w.contains("#[constraint_weights]"))
        );
    }

    #[test]
    fn a_placeholder_description_is_a_warning() {
        let root = copy("route-visits");
        let path = root.join("src/constraints/short_routes.rs");
        let text = std::fs::read_to_string(&path).unwrap().replace(
            "/// SOFT: keep rounds even: each route costs the square of its visit count.",
            "/// SOFT: TODO — describe it.",
        );
        std::fs::write(&path, text).unwrap();
        let found = inspect(&root, &release()).unwrap();
        assert_eq!(found.constraints[1].level, "Soft");
        assert!(
            found
                .warnings
                .iter()
                .any(|w| w.contains("short_routes has no description")),
            "{:?}",
            found.warnings
        );
    }

    #[test]
    fn cli_target_accepts_both_the_generated_requirement_and_an_exact_pin() {
        let root = copy("crew-tasks");
        let cargo = root.join("Cargo.toml");
        let text = std::fs::read_to_string(&cargo).unwrap();
        let dep = format!("version = \"{}\"", release());
        for (requirement, accepted) in [
            ("0.32.2", true),
            ("=0.32.2", true),
            ("0.32.1", true),
            ("=0.32.1", false),
            ("0.32.3", false),
        ] {
            let manifest = text.replace(&dep, &format!("version = \"{requirement}\""));
            std::fs::write(&cargo, manifest).unwrap();
            let result = inspect(&root, &release());
            if accepted {
                assert_eq!(result.unwrap().solverforge, release());
            } else {
                assert_eq!(result.unwrap_err().code, "version_mismatch");
            }
        }
    }

    #[test]
    fn a_project_on_another_solverforge_release_is_refused() {
        let root = copy("crew-tasks");
        let cargo = root.join("Cargo.toml");
        let text = std::fs::read_to_string(&cargo).unwrap().replace(
            &format!("version = \"{}\"", release()),
            "version = \"0.26.1\"",
        );
        std::fs::write(&cargo, text).unwrap();
        let error = inspect(&root, &release()).unwrap_err();
        assert_eq!(error.code, "version_mismatch");
        assert_eq!(
            error.detail,
            json!({"project": "0.26.1", "workbench": release()})
        );
    }

    #[test]
    fn a_directory_without_a_manifest_is_not_a_project() {
        let root = copy("crew-tasks");
        assert_eq!(
            inspect(&root.join("src"), &release()).unwrap_err().code,
            "not_a_project"
        );
    }

    #[test]
    fn the_tree_hash_follows_sources_and_ignores_build_output() {
        let root = copy("crew-tasks");
        let before = tree_hash(&root);
        std::fs::create_dir_all(root.join("target")).unwrap();
        std::fs::write(root.join("target/noise"), "x").unwrap();
        assert_eq!(tree_hash(&root), before);
        let lib = root.join("src/lib.rs");
        let text = std::fs::read_to_string(&lib).unwrap() + "\n";
        std::fs::write(&lib, text).unwrap();
        assert_ne!(tree_hash(&root), before);
    }

    #[test]
    fn fresh_engine_resolves_cached_dependencies_without_registry_access() {
        let root = copy("crew-tasks");
        let manifest = root.join("Cargo.toml");
        // A fresh engine has no lock. Use a dependency built by Studio itself
        // and make any attempt to update the registry fail immediately.
        std::fs::write(
            &manifest,
            "[workspace]\n[package]\nname='cached'\nversion='0.1.0'\nedition='2021'\n[dependencies]\nserde_json='1'\n",
        ).unwrap();
        let cargo = cargo().unwrap();
        let mut env = build_env();
        env.retain(|(key, _)| key != "CARGO_NET_OFFLINE");
        env.push(("CARGO_NET_RETRY".into(), "0".into()));
        env.push(("CARGO_HTTP_PROXY".into(), "http://127.0.0.1:0".into()));
        let (_, target) = compiler(&cargo, &root, &env).unwrap();
        assert!(!root.join("Cargo.lock").exists());
        let count = crate_count(&cargo, &manifest, &target, &env).unwrap();
        assert!(count > 1);
        assert!(root.join("Cargo.lock").is_file());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_generated_engine_points_at_the_project_and_the_bundled_host() {
        let root = fixtures().join("route-visits").canonicalize().unwrap();
        let found = inspect(&root, &release()).unwrap();
        let host = sources().unwrap().join("host");
        let cargo = render_cargo(&found, "route-visits", &host);
        assert!(
            cargo.contains(&format!("path = {}", toml_str(&root.to_string_lossy()))),
            "{cargo}"
        );
        assert!(
            cargo.contains(&format!("path = {}", toml_str(&host.to_string_lossy()))),
            "{cargo}"
        );
        assert!(
            cargo.contains(&format!("version = \"={}\"", release())),
            "{cargo}"
        );
        let main = render_main(&found, "route-visits", "Route Visits");
        assert!(main.contains("fill::list::<Self>(plan, request, &lists())"));
        assert!(!main.contains("weights_mut"));
    }

    #[test]
    fn declared_semantics_choose_the_plan_view() {
        for (fixture, kind, call) in [
            (
                "delivery-rounds",
                "routes",
                "declared::routes(&drawn, analysis)",
            ),
            (
                "press-line",
                "timeline",
                "declared::timeline(&drawn, analysis)",
            ),
            ("route-visits", "assignments", "view::assignments::<Self>"),
        ] {
            let found = inspect(&fixtures().join(fixture), &release()).unwrap();
            let main = render_main(&found, fixture, fixture);
            assert!(main.contains(&format!("Some(\"{kind}\")")), "{fixture}");
            assert!(main.contains(call), "{fixture}: {main}");
        }
        let found = inspect(&fixtures().join("delivery-rounds"), &release()).unwrap();
        let main = render_main(&found, "delivery-rounds", "Delivery Rounds");
        assert!(main.contains("Some(record.lat as f64 / 1e6)"), "{main}");
        assert!(
            main.contains("Some(owner.depot_lat as f64 / 1e6)"),
            "{main}"
        );
    }

    #[test]
    fn semantics_studio_cannot_draw_refuse_the_project() {
        for (edit, says) in [
            (
                "[semantics.visits.place]\nlat = \"latitude\"\nlon = \"lon\"\nunit = \"microdegrees\"\n",
                "no field `latitude`",
            ),
            (
                "[semantics.visits.place]\nlat = \"name\"\nlon = \"lon\"\nunit = \"microdegrees\"\n",
                "not i64 or i32 microdegrees",
            ),
            (
                "[semantics.visits]\ncolour = \"red\"\n",
                "unknown field `colour`",
            ),
            (
                "[semantics.visits]\nlate = \"too_late\"\n",
                "no constraint `too_late`",
            ),
            (
                "[semantics.vans]\nlate = \"short_routes\"\n",
                "no fact or entity collection",
            ),
        ] {
            let root = copy("delivery-rounds");
            let app = root.join("solverforge.app.toml");
            let text = std::fs::read_to_string(&app).unwrap();
            let kept = &text[..text.find("[semantics").unwrap()];
            std::fs::write(&app, format!("{kept}{edit}")).unwrap();
            let error = inspect(&root, &release()).unwrap_err();
            assert_eq!(error.code, "invalid_semantics", "{edit}");
            assert!(error.message.contains(says), "{edit}: {}", error.message);
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn a_crate_name_becomes_a_model_id() {
        let mut found = inspect(&fixtures().join("crew-tasks"), &release()).unwrap();
        assert_eq!(default_id(&found), "crew-tasks");
        found.crate_name = "9_Lives".into();
        assert_eq!(default_id(&found), "custom-9-lives");
    }
}
