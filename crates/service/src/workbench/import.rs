//! Importing previous Workbench work (PLAN §5.7, S05).
//!
//! The source is the plugin's own SQLite file. It is opened read-only and
//! copied whole with `VACUUM INTO`, which reads one consistent snapshot
//! including whatever still sits in its WAL; everything after that reads
//! the copy, so the live plugin database is never written. Every schema
//! the plugin's store has had imports: v0.1.0 (no sizes, labels, demos or
//! experiments), the origin-check rebuilds, and the table an earlier
//! rebuild renamed into place.
//!
//! Imported records keep their source ids under the source's namespace
//! (`imp-<namespace>-<id>`, with a mapping row per record), their
//! timestamps, lineage, score points, judged scores, profiles, builds and
//! warnings. Imported executables are never launched: a custom model comes
//! in with its manifest and project path, and solves once it is registered
//! again. A solve or build still running in the plugin belongs to the
//! plugin: it comes in as failed with `external_run`, never queued here.
//! Importing the same source again adds only records it has not seen, and
//! an import whose counts, references or sampled outputs do not match what
//! it read is rolled back whole.

use super::*;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

const KINDS: [&str; 8] = [
    "models",
    "profiles",
    "datasets",
    "demos",
    "experiments",
    "runs",
    "run_points",
    "builds",
];

/// The plugin's database under a Hermes home.
const PLUGIN_DB: [&str; 3] = ["plugin-data", "solverforge-workbench", "workbench.db"];

/// Where the plugin keeps its data for the active Hermes profile.
pub(super) fn default_source() -> Option<PathBuf> {
    let home = std::env::var_os("HERMES_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(|h| PathBuf::from(h).join(".hermes"))
        })?;
    let path = PLUGIN_DB.iter().fold(home, |p, part| p.join(part));
    path.is_file().then_some(path)
}

/// The real path of a source database. The plugin's own file lives in a
/// hidden Hermes directory, which the general guard protects; that one
/// file is allowed by name, anything else passes the guard.
fn source_path(path: Option<&str>, service_dir: Option<&Path>) -> Result<PathBuf, ServiceError> {
    let given = match path {
        Some(path) => PathBuf::from(path),
        None => default_source().ok_or_else(|| {
            ServiceError::new(
                "not_found",
                "no Workbench plugin database was found; name its workbench.db",
            )
        })?,
    };
    let real = given
        .canonicalize()
        .map_err(|_| ServiceError::new("not_found", format!("no file at {}", given.display())))?;
    if !real.is_file() {
        return Err(ServiceError::new(
            "not_found",
            format!("no file at {}", given.display()),
        ));
    }
    let plugin_file = real.ends_with(PLUGIN_DB.iter().collect::<PathBuf>());
    if !plugin_file {
        if real.extension().and_then(|e| e.to_str()) != Some("db") {
            return Err(ServiceError::new(
                "invalid_path",
                "a Workbench database ends in .db",
            ));
        }
        guards::check_path(&real, service_dir)?;
    }
    Ok(real)
}

/// The record namespace of one source: the same file imports into the
/// same namespace every time.
fn namespace(source: &Path) -> String {
    let digest = Sha256::digest(source.to_string_lossy().as_bytes());
    hex_digest(&digest)[..8].to_string()
}

fn local(ns: &str, id: &str) -> String {
    format!("imp-{ns}-{id}")
}

/// Upstream ISO 8601 (or a bare date) as this store's Unix seconds.
pub(super) fn unix_seconds(text: &str) -> Option<String> {
    let digits = |s: &str| s.parse::<i64>().ok();
    let date = text.get(..10)?;
    let (y, m, d) = (
        digits(&date[..4])?,
        digits(&date[5..7])?,
        digits(&date[8..10])?,
    );
    let (mut hh, mut mm, mut ss) = (0, 0, 0);
    let mut offset = 0;
    if let Some(time) = text.get(11..19) {
        hh = digits(&time[..2])?;
        mm = digits(&time[3..5])?;
        ss = digits(&time[6..8])?;
        let rest = &text[19..];
        let zone = rest.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
        if let Some(sign @ ('+' | '-')) = zone.chars().next() {
            let h = digits(zone.get(1..3)?)?;
            let n = digits(zone.get(4..6).unwrap_or("00"))?;
            offset = (h * 3600 + n * 60) * if sign == '-' { -1 } else { 1 };
        }
    }
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some((days * 86_400 + hh * 3600 + mm * 60 + ss - offset).to_string())
}

fn time(text: Option<String>) -> Option<String> {
    text.map(|t| unix_seconds(&t).unwrap_or(t))
}

/// A consistent copy of the source, removed when dropped.
struct Snapshot {
    path: PathBuf,
    conn: rusqlite::Connection,
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn snapshot(source: &Path, scratch: &Path) -> Result<Snapshot, ServiceError> {
    let failed = |e: rusqlite::Error| {
        ServiceError::new(
            "invalid_source",
            format!("{} could not be read: {e}", source.display()),
        )
    };
    std::fs::create_dir_all(scratch).map_err(|e| ServiceError::new("storage", e.to_string()))?;
    let path = scratch.join(format!(
        "import-{}-{}.db",
        std::process::id(),
        studio_project::DatasetId::generate().0
    ));
    {
        let live = rusqlite::Connection::open_with_flags(
            source,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(failed)?;
        live.busy_timeout(Duration::from_secs(30)).map_err(failed)?;
        live.execute("VACUUM INTO ?1", params![path.to_string_lossy()])
            .map_err(failed)?;
    }
    let conn = rusqlite::Connection::open(&path).map_err(failed)?;
    let snapshot = Snapshot { path, conn };
    let tables: HashSet<String> = table_names(&snapshot.conn).map_err(failed)?;
    for needed in ["models", "datasets", "runs", "profiles"] {
        if !tables.contains(needed) {
            return Err(ServiceError::new(
                "invalid_source",
                format!(
                    "{} is not a Workbench database: it has no {needed} table",
                    source.display()
                ),
            ));
        }
    }
    Ok(snapshot)
}

fn table_names(conn: &rusqlite::Connection) -> rusqlite::Result<HashSet<String>> {
    let mut stmt = conn.prepare("SELECT name FROM sqlite_master WHERE type='table'")?;
    stmt.query_map([], |r| r.get(0))?.collect()
}

fn columns(conn: &rusqlite::Connection, table: &str) -> HashSet<String> {
    conn.prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))
        .and_then(|mut s| s.query_map([], |r| r.get(0))?.collect())
        .unwrap_or_default()
}

/// A column the source may not have yet, read as NULL when it does not.
fn optional(columns: &HashSet<String>, name: &str) -> String {
    if columns.contains(name) {
        name.to_string()
    } else {
        format!("NULL AS {name}")
    }
}

/// Which of the plugin's historical schemas the source is.
fn variants(conn: &rusqlite::Connection) -> Vec<&'static str> {
    let sql: String = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE name='datasets'",
            [],
            |r| r.get(0),
        )
        .unwrap_or_default();
    let datasets = columns(conn, "datasets");
    let runs = columns(conn, "runs");
    let mut out = Vec::new();
    if !runs.contains("experiment_id") {
        out.push("v0.1.0: no experiments");
    }
    if !datasets.contains("size") || !runs.contains("label") || !datasets.contains("demo") {
        out.push("older columns: sizes, run names or demos missing");
    }
    if !sql.contains("'fill'") {
        out.push("origin check without fill");
    } else if !sql.contains("'copy'") {
        out.push("origin check without copy");
    }
    if sql.starts_with("CREATE TABLE \"datasets\"") {
        out.push("datasets table renamed into place by an earlier rebuild");
    }
    out
}

/// A model row of the source.
struct SourceModel {
    id: String,
    kind: String,
    name: String,
    manifest: String,
    project: Option<String>,
    version: String,
    registered: String,
}

/// What the source holds, read from the snapshot.
#[derive(Default)]
struct Source {
    models: Vec<SourceModel>,
    profiles: Vec<Value>,
    datasets: Vec<Value>,
    demos: Vec<(String, String)>,
    experiments: Vec<Value>,
    runs: Vec<Value>,
    points: Vec<(String, i64, String)>,
    builds: Vec<Value>,
}

fn rows(conn: &rusqlite::Connection, sql: &str) -> Result<Vec<Value>, ServiceError> {
    let mut stmt = conn.prepare(sql)?;
    let names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
    let mapped = stmt.query_map([], |r| {
        let mut row = serde_json::Map::new();
        for (i, name) in names.iter().enumerate() {
            let value = match r.get_ref(i)? {
                rusqlite::types::ValueRef::Null => Value::Null,
                rusqlite::types::ValueRef::Integer(n) => json!(n),
                rusqlite::types::ValueRef::Real(f) => json!(f),
                rusqlite::types::ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                rusqlite::types::ValueRef::Blob(_) => Value::Null,
            };
            row.insert(name.clone(), value);
        }
        Ok(Value::Object(row))
    })?;
    Ok(mapped.collect::<Result<_, _>>()?)
}

fn read_source(conn: &rusqlite::Connection) -> Result<Source, ServiceError> {
    let tables = table_names(conn)?;
    let datasets = columns(conn, "datasets");
    let runs = columns(conn, "runs");
    let mut source = Source::default();
    let mut stmt = conn.prepare(
        "SELECT id, kind, name, manifest, source, version, registered_at FROM models ORDER BY id",
    )?;
    source.models = stmt
        .query_map([], |r| {
            Ok(SourceModel {
                id: r.get(0)?,
                kind: r.get(1)?,
                name: r.get(2)?,
                manifest: r.get(3)?,
                project: r.get(4)?,
                version: r.get(5)?,
                registered: r.get(6)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    source.profiles = rows(conn, "SELECT * FROM profiles ORDER BY updated_at, id")?;
    source.datasets = rows(
        conn,
        &format!(
            "SELECT id, model_id, name, tags, origin, parent_id, plan, config, patch, created_at, {}, {}
             FROM datasets ORDER BY created_at, rowid",
            optional(&datasets, "size"),
            optional(&datasets, "demo"),
        ),
    )?;
    if tables.contains("demo_datasets") {
        let mut stmt = conn.prepare("SELECT model_id, demo FROM demo_datasets ORDER BY 1, 2")?;
        source.demos = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
    }
    if tables.contains("experiments") {
        source.experiments = rows(conn, "SELECT * FROM experiments ORDER BY created_at, id")?;
    }
    source.runs = rows(
        conn,
        &format!(
            "SELECT id, dataset_id, model_id, kind, profile_id, overrides, config, priority, status,
                    initial_score, score, feasible, plan, analysis, kpis, issues, telemetry, error,
                    created_at, started_at, finished_at, {}, {}, {}, {}
             FROM runs ORDER BY created_at, rowid",
            optional(&runs, "experiment_id"),
            optional(&runs, "judged_score"),
            optional(&runs, "judged_feasible"),
            optional(&runs, "label"),
        ),
    )?;
    if tables.contains("run_points") {
        let mut stmt =
            conn.prepare("SELECT run_id, elapsed_ms, score FROM run_points ORDER BY 1, 2")?;
        source.points = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<_, _>>()?;
    }
    if tables.contains("builds") {
        source.builds = rows(conn, "SELECT * FROM builds ORDER BY created_at, id")?;
    }
    Ok(source)
}

fn text(row: &Value, key: &str) -> Option<String> {
    row[key].as_str().map(str::to_string)
}

fn json_text(row: &Value, key: &str, fallback: &str) -> String {
    text(row, key).unwrap_or_else(|| fallback.to_string())
}

/// A profile the plugin made for every model: Studio has its own.
fn is_standard(profile: &Value) -> bool {
    profile["read_only"].as_i64() == Some(1)
}

impl Service {
    fn imported(&self, ns: &str, kind: &str) -> Result<HashMap<String, String>, ServiceError> {
        let mut stmt = self.conn.prepare(
            "SELECT source_id, local_id FROM wb_import_records WHERE source=?1 AND kind=?2",
        )?;
        let map = stmt
            .query_map(params![ns, kind], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        Ok(map)
    }

    fn map_record(
        &self,
        ns: &str,
        kind: &str,
        source_id: &str,
        local_id: &str,
    ) -> Result<(), ServiceError> {
        self.conn.execute(
            "INSERT INTO wb_import_records (source, kind, source_id, local_id) VALUES (?1, ?2, ?3, ?4)",
            params![ns, kind, source_id, local_id],
        )?;
        Ok(())
    }

    /// Counts by kind, what was imported before, dangling references and
    /// jobs the plugin is still running; nothing is written.
    fn preview(
        &self,
        source: &Path,
        ns: &str,
        read: &Source,
        variants: &[&str],
    ) -> Result<Value, ServiceError> {
        let datasets: HashSet<&str> = read
            .datasets
            .iter()
            .filter_map(|d| d["id"].as_str())
            .collect();
        let profiles: HashSet<&str> = read
            .profiles
            .iter()
            .filter_map(|p| p["id"].as_str())
            .collect();
        let runs: HashSet<&str> = read.runs.iter().filter_map(|r| r["id"].as_str()).collect();
        let experiments: HashSet<&str> = read
            .experiments
            .iter()
            .filter_map(|e| e["id"].as_str())
            .collect();
        let dangling = json!({
            "dataset_parents": read.datasets.iter()
                .filter(|d| d["parent_id"].as_str().is_some_and(|p| !datasets.contains(p))).count(),
            "run_datasets": read.runs.iter()
                .filter(|r| !r["dataset_id"].as_str().is_some_and(|d| datasets.contains(d))).count(),
            "run_profiles": read.runs.iter()
                .filter(|r| r["profile_id"].as_str().is_some_and(|p| !profiles.contains(p))).count(),
            "run_experiments": read.runs.iter()
                .filter(|r| r["experiment_id"].as_str().is_some_and(|e| !experiments.contains(e))).count(),
            "points": read.points.iter().filter(|p| !runs.contains(p.0.as_str())).count(),
        });
        let counts = json!({
            // Stock models are Studio's own: only custom ones come in.
            "models": read.models.iter().filter(|m| m.kind == "custom").count(),
            "profiles": read.profiles.iter().filter(|p| !is_standard(p)).count(),
            "datasets": read.datasets.len(),
            "demos": read.demos.len(),
            "experiments": read.experiments.len(),
            "runs": read.runs.len(),
            "run_points": read.points.len(),
            "builds": read.builds.len(),
        });
        let mut already = serde_json::Map::new();
        for kind in KINDS {
            already.insert(kind.into(), json!(self.imported(ns, kind)?.len()));
        }
        let running = json!({
            "runs": read.runs.iter().filter(|r| matches!(r["status"].as_str(), Some("queued" | "solving"))).count(),
            "builds": read.builds.iter().filter(|b| matches!(b["status"].as_str(), Some("queued" | "building"))).count(),
        });
        let custom: Vec<Value> = read
            .models
            .iter()
            .filter(|m| m.kind == "custom")
            .map(|m| json!({"id": m.id, "name": m.name, "source": m.project}))
            .collect();
        Ok(json!({
            "source": source.to_string_lossy(),
            "namespace": ns,
            "variants": variants,
            "counts": counts,
            "already_imported": already,
            "dangling": dangling,
            "running": running,
            "custom_models": custom,
            "notes": [
                "imported custom models solve once their projects are registered again; their engines are not run",
                "solves and builds still running in the plugin come in as failed with external_run",
                "records with dangling references keep what they can: a missing parent is dropped, a run whose dataset is gone is skipped",
            ],
        }))
    }

    fn import_source(
        &mut self,
        source: &Path,
        ns: &str,
        digest: &str,
        read: &Source,
    ) -> Result<Value, ServiceError> {
        let mut added: HashMap<&str, usize> = KINDS.iter().map(|k| (*k, 0)).collect();
        let stock: HashSet<String> = describes(self)
            .unwrap_or_default()
            .iter()
            .filter_map(|d| d["model"].as_str().map(str::to_string))
            .collect();

        // Models: stock ones are this Studio's own; custom ones come in
        // with their manifest and no engine.
        let seen = self.imported(ns, "models")?;
        for SourceModel {
            id,
            kind,
            name,
            manifest,
            project,
            version,
            registered,
        } in &read.models
        {
            if seen.contains_key(id) || kind == "stock" {
                continue;
            }
            let exists: bool = self.conn.query_row(
                "SELECT count(*) > 0 FROM wb_models WHERE id=?1",
                params![id],
                |r| r.get(0),
            )?;
            if exists || stock.contains(id) {
                // A model of the same id is already here: its data joins it.
                self.map_record(ns, "models", id, id)?;
                continue;
            }
            // The catalog reads the model's id and name from its manifest.
            let mut manifest: Value = serde_json::from_str(manifest).unwrap_or(json!({}));
            manifest["model"] = json!(id);
            manifest["name"] = json!(name);
            self.conn.execute(
                "INSERT INTO wb_models (id, name, source, engine, version, manifest, warnings, registered_at)
                 VALUES (?1, ?2, ?3, '', ?4, ?5, ?6, ?7)",
                params![
                    id,
                    name,
                    project.as_deref().unwrap_or_default(),
                    version,
                    manifest.to_string(),
                    json!(["Imported from the Workbench plugin: register the project again to solve with it."]).to_string(),
                    time(Some(registered.clone()))
                ],
            )?;
            self.map_record(ns, "models", id, id)?;
            *added.get_mut("models").unwrap() += 1;
        }

        // Profiles: the plugin's Standard is this Studio's Standard.
        let mut profile_ids = self.imported(ns, "profiles")?;
        let models: HashSet<String> = read.models.iter().map(|m| m.id.clone()).collect();
        for model in &models {
            self.ensure_standard_profile(model)?;
        }
        for profile in &read.profiles {
            let id = text(profile, "id").unwrap_or_default();
            let model = text(profile, "model_id").unwrap_or_default();
            if profile_ids.contains_key(&id) {
                continue;
            }
            if is_standard(profile) {
                self.ensure_standard_profile(&model)?;
                let standard = format!("{model}-standard");
                self.map_record(ns, "profiles", &id, &standard)?;
                profile_ids.insert(id, standard);
                continue;
            }
            let name = text(profile, "name").unwrap_or_default();
            let taken = |name: &str| -> Result<bool, ServiceError> {
                Ok(self.conn.query_row(
                    "SELECT count(*) > 0 FROM wb_profiles WHERE model=?1 AND name=?2",
                    params![model, name],
                    |r| r.get(0),
                )?)
            };
            let mut unique = name.clone();
            let mut n = 1;
            while taken(&unique)? {
                unique = if n == 1 {
                    format!("{name} (imported)")
                } else {
                    format!("{name} (imported {n})")
                };
                n += 1;
            }
            let parse = |key: &str| {
                serde_json::from_str::<Value>(&json_text(profile, key, "{}")).unwrap_or(json!({}))
            };
            let settings = json!({"weights": parse("weights"), "params": parse("params"), "solve": parse("solve")});
            let local_id = local(ns, &id);
            let updated = time(text(profile, "updated_at")).unwrap_or_else(now);
            self.conn.execute(
                "INSERT INTO wb_profiles (id, model, name, description, settings, readonly, is_default,
                                          revision, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 0, 0, ?6, ?7, ?7)",
                params![
                    local_id,
                    model,
                    unique,
                    json_text(profile, "description", ""),
                    settings.to_string(),
                    profile["revision"].as_i64().unwrap_or(1),
                    updated
                ],
            )?;
            self.map_record(ns, "profiles", &id, &local_id)?;
            profile_ids.insert(id, local_id);
            *added.get_mut("profiles").unwrap() += 1;
        }

        // Datasets, parents first: the source lists them by creation.
        let mut dataset_ids = self.imported(ns, "datasets")?;
        let known: HashSet<&str> = read
            .datasets
            .iter()
            .filter_map(|d| d["id"].as_str())
            .collect();
        for dataset in &read.datasets {
            let id = text(dataset, "id").unwrap_or_default();
            if dataset_ids.contains_key(&id) {
                continue;
            }
            let plan: Value =
                serde_json::from_str(&json_text(dataset, "plan", "null")).map_err(|e| {
                    ServiceError::new(
                        "invalid_source",
                        format!("dataset {id} has no readable plan: {e}"),
                    )
                })?;
            let digest = self.put_plan(&plan)?;
            let parent = text(dataset, "parent_id")
                .filter(|p| known.contains(p.as_str()))
                .map(|p| {
                    dataset_ids
                        .get(&p)
                        .cloned()
                        .unwrap_or_else(|| local(ns, &p))
                });
            let local_id = local(ns, &id);
            self.conn.execute(
                "INSERT INTO wb_datasets (id, model, name, tags, settings, plan_digest, parent, demo,
                                          origin, size, patch, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    local_id,
                    text(dataset, "model_id"),
                    text(dataset, "name"),
                    json_text(dataset, "tags", "[]"),
                    json_text(dataset, "config", "{}"),
                    digest,
                    parent,
                    text(dataset, "demo"),
                    text(dataset, "origin"),
                    text(dataset, "size"),
                    text(dataset, "patch"),
                    time(text(dataset, "created_at")).unwrap_or_else(now)
                ],
            )?;
            self.map_record(ns, "datasets", &id, &local_id)?;
            dataset_ids.insert(id, local_id);
            *added.get_mut("datasets").unwrap() += 1;
        }

        // Demo tombstones: a demo the user deleted there stays deleted here.
        let demos = self.imported(ns, "demos")?;
        for (model, demo) in &read.demos {
            let key = format!("{model}/{demo}");
            if demos.contains_key(&key) {
                continue;
            }
            self.conn.execute(
                "INSERT OR IGNORE INTO wb_demos_made (model, demo) VALUES (?1, ?2)",
                params![model, demo],
            )?;
            self.map_record(ns, "demos", &key, &key)?;
            *added.get_mut("demos").unwrap() += 1;
        }

        let mut experiment_ids = self.imported(ns, "experiments")?;
        for experiment in &read.experiments {
            let id = text(experiment, "id").unwrap_or_default();
            if experiment_ids.contains_key(&id) {
                continue;
            }
            let remap = |key: &str, ids: &HashMap<String, String>| -> String {
                let listed: Vec<Value> =
                    serde_json::from_str(&json_text(experiment, key, "[]")).unwrap_or_default();
                json!(
                    listed
                        .iter()
                        .filter_map(Value::as_str)
                        .map(|s| ids.get(s).cloned().unwrap_or_else(|| local(ns, s)))
                        .collect::<Vec<_>>()
                )
                .to_string()
            };
            let judge =
                text(experiment, "judge").map(|j| profile_ids.get(&j).cloned().unwrap_or(j));
            let local_id = local(ns, &id);
            self.conn.execute(
                "INSERT INTO wb_experiments (id, model, name, datasets, profiles, judge, repeats, overrides, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    local_id,
                    text(experiment, "model_id"),
                    text(experiment, "name"),
                    remap("datasets", &dataset_ids),
                    remap("profiles", &profile_ids),
                    judge,
                    experiment["repeats"].as_i64().unwrap_or(1),
                    json_text(experiment, "overrides", "{}"),
                    time(text(experiment, "created_at")).unwrap_or_else(now)
                ],
            )?;
            self.map_record(ns, "experiments", &id, &local_id)?;
            experiment_ids.insert(id, local_id);
            *added.get_mut("experiments").unwrap() += 1;
        }

        let mut run_ids = self.imported(ns, "runs")?;
        for run in &read.runs {
            let id = text(run, "id").unwrap_or_default();
            if run_ids.contains_key(&id) {
                continue;
            }
            // A run whose dataset is gone has nothing to show: skipped.
            let Some(dataset) = text(run, "dataset_id").and_then(|d| dataset_ids.get(&d).cloned())
            else {
                continue;
            };
            let mut config: Value =
                serde_json::from_str(&json_text(run, "config", "{}")).unwrap_or(json!({}));
            // The plugin's engine and caches are its own; never run here.
            if let Some(config) = config.as_object_mut() {
                config.remove("engine");
                config.remove("roads");
            }
            let mut status = json_text(run, "status", "failed");
            let mut error = text(run, "error");
            if matches!(status.as_str(), "queued" | "solving") {
                error = Some(
                    json!({"code": "external_run",
                           "message": format!("was {status} in the Workbench plugin when it was imported; it runs there, not here")})
                    .to_string(),
                );
                status = "failed".into();
            }
            let plan = match text(run, "plan") {
                Some(plan) => Some(self.put_plan(
                    &serde_json::from_str::<Value>(&plan).map_err(|e| {
                        ServiceError::new(
                            "invalid_source",
                            format!("run {id} has no readable plan: {e}"),
                        )
                    })?,
                )?),
                None => None,
            };
            let profile =
                text(run, "profile_id").map(|p| profile_ids.get(&p).cloned().unwrap_or(p));
            let experiment =
                text(run, "experiment_id").and_then(|e| experiment_ids.get(&e).cloned());
            let local_id = local(ns, &id);
            self.conn.execute(
                "INSERT INTO wb_runs (id, dataset, model, kind, profile, config, overrides, priority, status,
                                      label, plan_digest, initial_score, score, feasible, telemetry, analysis,
                                      kpis, issues, error, experiment, judged_score, judged_feasible,
                                      created_at, started_at, finished_at)
                 VALUES (?1, ?2, ?3, ?4, coalesce(?5, 'Standard'), ?6, ?7, ?8, ?9, coalesce(?10, ''), ?11, ?12,
                         ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25)",
                params![
                    local_id,
                    dataset,
                    text(run, "model_id"),
                    json_text(run, "kind", "solve"),
                    profile,
                    config.to_string(),
                    json_text(run, "overrides", "{}"),
                    run["priority"].as_i64().unwrap_or(5),
                    status,
                    text(run, "label"),
                    plan,
                    text(run, "initial_score"),
                    text(run, "score"),
                    run["feasible"].as_i64(),
                    text(run, "telemetry"),
                    text(run, "analysis"),
                    text(run, "kpis"),
                    text(run, "issues"),
                    error,
                    experiment,
                    text(run, "judged_score"),
                    run["judged_feasible"].as_i64(),
                    time(text(run, "created_at")).unwrap_or_else(now),
                    time(text(run, "started_at")),
                    time(text(run, "finished_at")),
                ],
            )?;
            self.map_record(ns, "runs", &id, &local_id)?;
            run_ids.insert(id, local_id);
            *added.get_mut("runs").unwrap() += 1;
        }

        let points_done = self.imported(ns, "run_points")?;
        for (run, elapsed, score) in &read.points {
            let key = format!("{run}/{elapsed}");
            let Some(local_run) = run_ids.get(run) else {
                continue;
            };
            if points_done.contains_key(&key) {
                continue;
            }
            self.conn.execute(
                "INSERT OR IGNORE INTO wb_run_points (run, elapsed_ms, score) VALUES (?1, ?2, ?3)",
                params![local_run, elapsed, score],
            )?;
            self.map_record(ns, "run_points", &key, &key)?;
            *added.get_mut("run_points").unwrap() += 1;
        }

        let builds = self.imported(ns, "builds")?;
        for build in &read.builds {
            let id = text(build, "id").unwrap_or_default();
            if builds.contains_key(&id) {
                continue;
            }
            let mut status = json_text(build, "status", "failed");
            let mut error = text(build, "error");
            if matches!(status.as_str(), "queued" | "building") {
                error = Some(
                    json!({"code": "external_run",
                           "message": "was building in the Workbench plugin when it was imported"})
                    .to_string(),
                );
                status = "failed".into();
            }
            let local_id = local(ns, &id);
            self.conn.execute(
                "INSERT INTO wb_builds (id, model, name, path, status, phase, compiled, total, log, warnings,
                                        error, created_at, started_at, finished_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, '[]', ?10, ?11, ?12, ?13)",
                params![
                    local_id,
                    text(build, "model_id"),
                    text(build, "name"),
                    text(build, "path"),
                    status,
                    json_text(build, "phase", ""),
                    build["compiled"].as_i64().unwrap_or(0),
                    build["total"].as_i64().unwrap_or(0),
                    json_text(build, "log", ""),
                    error,
                    time(text(build, "created_at")).unwrap_or_else(now),
                    time(text(build, "started_at")),
                    time(text(build, "finished_at")),
                ],
            )?;
            self.map_record(ns, "builds", &id, &local_id)?;
            *added.get_mut("builds").unwrap() += 1;
        }

        self.verify_import(read, &dataset_ids, &run_ids)?;
        let added = json!(added);
        self.conn.execute(
            "INSERT INTO wb_imports (source, path, digest, imported_at, added) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![ns, source.to_string_lossy(), digest, now(), added.to_string()],
        )?;
        Ok(added)
    }

    /// Counts, references and sampled outputs against what was read; any
    /// mismatch fails the import, and the command rolls it back.
    fn verify_import(
        &self,
        read: &Source,
        datasets: &HashMap<String, String>,
        runs: &HashMap<String, String>,
    ) -> Result<(), ServiceError> {
        let mismatch = |what: String| ServiceError::new("import_mismatch", what);
        let landed = |table: &str, ids: &HashMap<String, String>| -> Result<usize, ServiceError> {
            let mut n = 0;
            let mut stmt = self
                .conn
                .prepare(&format!("SELECT count(*) FROM {table} WHERE id=?1"))?;
            for local in ids.values() {
                n += stmt.query_row(params![local], |r| r.get::<_, i64>(0))? as usize;
            }
            Ok(n)
        };
        if datasets.len() != read.datasets.len()
            || landed("wb_datasets", datasets)? != datasets.len()
        {
            return Err(mismatch(format!(
                "{} datasets read, {} imported",
                read.datasets.len(),
                landed("wb_datasets", datasets)?
            )));
        }
        let with_dataset = read
            .runs
            .iter()
            .filter(|r| {
                r["dataset_id"]
                    .as_str()
                    .is_some_and(|d| datasets.contains_key(d))
            })
            .count();
        if runs.len() != with_dataset || landed("wb_runs", runs)? != runs.len() {
            return Err(mismatch(format!(
                "{with_dataset} runs read, {} imported",
                runs.len()
            )));
        }
        let broken: i64 = self.conn.query_row(
            "SELECT count(*) FROM pragma_foreign_key_check WHERE \"table\" IN ('wb_runs', 'wb_run_points')",
            [],
            |r| r.get(0),
        )?;
        if broken > 0 {
            return Err(mismatch(format!(
                "{broken} imported rows reference records that are not there"
            )));
        }
        // The first, middle and last dataset read back as the source had them.
        let n = read.datasets.len();
        for index in [0, n / 2, n.saturating_sub(1)]
            .into_iter()
            .filter(|i| *i < n)
        {
            let source = &read.datasets[index];
            let id = source["id"].as_str().unwrap_or_default();
            let digest: Option<String> = self.conn.query_row(
                "SELECT plan_digest FROM wb_datasets WHERE id=?1",
                params![datasets[id]],
                |r| r.get(0),
            )?;
            let stored = self.dataset_plan(digest.as_deref())?;
            let original: Value =
                serde_json::from_str(source["plan"].as_str().unwrap_or("null")).unwrap_or_default();
            if stored != original {
                return Err(mismatch(format!(
                    "dataset {id} reads back differently from the source"
                )));
            }
        }
        for run in read
            .runs
            .iter()
            .filter(|r| runs.contains_key(r["id"].as_str().unwrap_or_default()))
        {
            let local = &runs[run["id"].as_str().unwrap_or_default()];
            let score: Option<String> = self.conn.query_row(
                "SELECT score FROM wb_runs WHERE id=?1",
                params![local],
                |r| r.get(0),
            )?;
            if score.as_deref() != run["score"].as_str() {
                return Err(mismatch(format!(
                    "run {} has a different score after import",
                    run["id"]
                )));
            }
        }
        Ok(())
    }

    pub(super) fn import_op(&mut self, op: &str, args: &Value) -> Result<Value, ServiceError> {
        let service_dir = self.service_dir();
        let source = source_path(args["path"].as_str(), service_dir.as_deref())?;
        let scratch = service_dir
            .clone()
            .unwrap_or_else(std::env::temp_dir)
            .join("imports");
        let snapshot = snapshot(&source, &scratch)?;
        let digest = {
            let mut file = std::fs::File::open(&snapshot.path)
                .map_err(|e| ServiceError::new("storage", e.to_string()))?;
            let mut hasher = Sha256::new();
            std::io::copy(&mut file, &mut hasher)
                .map_err(|e| ServiceError::new("storage", e.to_string()))?;
            hex_digest(&hasher.finalize())
        };
        let ns = namespace(&source);
        let read = read_source(&snapshot.conn)?;
        let variants = variants(&snapshot.conn);
        match op {
            "workbench.import_preview" => {
                let mut preview = self.preview(&source, &ns, &read, &variants)?;
                preview["digest"] = json!(digest);
                Ok(json!({"ok": true, "preview": preview}))
            }
            _ => {
                if let Some(expected) = args["expected_digest"].as_str()
                    && expected != digest
                {
                    return Err(ServiceError::new(
                        "stale",
                        "the source changed since its preview; preview it again",
                    ));
                }
                let same: bool = self.conn.query_row(
                    "SELECT count(*) > 0 FROM wb_imports WHERE source=?1 AND digest=?2",
                    params![ns, digest],
                    |r| r.get(0),
                )?;
                if same {
                    return Ok(
                        json!({"ok": true, "namespace": ns, "digest": digest, "unchanged": true,
                                     "added": KINDS.iter().map(|k| (k.to_string(), json!(0))).collect::<serde_json::Map<_, _>>()}),
                    );
                }
                let added = self.import_source(&source, &ns, &digest, &read)?;
                // The catalog lists imported custom models from here on.
                self.wb_describes.lock().unwrap().clear();
                Ok(
                    json!({"ok": true, "namespace": ns, "digest": digest, "unchanged": false,
                          "added": added, "variants": variants}),
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_timestamps_become_unix_seconds() {
        assert_eq!(
            unix_seconds("1970-01-01T00:00:00+00:00").as_deref(),
            Some("0")
        );
        assert_eq!(
            unix_seconds("2026-11-18T21:36:14.448+00:00").as_deref(),
            Some("1795037774")
        );
        assert_eq!(
            unix_seconds("2026-11-18T22:36:14+01:00").as_deref(),
            Some("1795037774")
        );
        assert_eq!(unix_seconds("2026-11-01").as_deref(), Some("1793491200"));
        assert_eq!(
            unix_seconds("2000-02-29T12:00:00Z").as_deref(),
            Some("951825600")
        );
        assert_eq!(unix_seconds("yesterday"), None);
    }
}
