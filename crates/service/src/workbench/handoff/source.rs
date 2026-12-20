//! Portable inputs for a registered CLI model. Only a fingerprint is retained
//! at registration; the source itself leaves the project only after review.
use super::*;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io};

pub(super) type Sources = BTreeMap<String, Vec<u8>>;

fn invalid() -> io::Error {
    io::Error::other(
        "Expected a self-contained Rust project with regular files and crates.io dependencies",
    )
}

fn regular(root: &Path, path: &Path, budget: &mut u64) -> io::Result<Vec<u8>> {
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || path.canonicalize()? != path || !path.starts_with(root) {
        return Err(invalid());
    }
    #[cfg(unix)]
    if std::os::unix::fs::MetadataExt::nlink(&meta) != 1 {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(*budget + 1)
        .read_to_end(&mut bytes)?;
    *budget = budget.checked_sub(bytes.len() as u64).ok_or_else(invalid)?;
    let text = std::str::from_utf8(&bytes).map_err(|_| invalid())?;
    if text.contains("PRIVATE KEY-----")
        || text.contains('\0')
        || text.contains("Authorization: Bearer ")
    {
        return Err(invalid());
    }
    Ok(bytes)
}

fn project(root: &Path) -> io::Result<Sources> {
    let mut files = Sources::new();
    let mut budget = 32 * 1024 * 1024;
    for name in [
        "Cargo.toml",
        "solver.toml",
        "solverforge.app.toml",
        "LICENSE",
        "LICENSE.md",
        "LICENSE-APACHE",
        "LICENSE-MIT",
    ] {
        let path = root.join(name);
        if path.try_exists()? {
            files.insert(format!("model/{name}"), regular(root, &path, &mut budget)?);
        }
    }
    let manifest: toml::Value = toml::from_str(
        std::str::from_utf8(files.get("model/Cargo.toml").ok_or_else(invalid)?)
            .map_err(|_| invalid())?,
    )
    .map_err(|_| invalid())?;
    if root.join("build.rs").try_exists()?
        || manifest
            .get("package")
            .and_then(|p| p.get("build"))
            .is_some()
        || ["patch", "replace", "target", "build-dependencies"]
            .iter()
            .any(|key| manifest.get(key).is_some())
    {
        return Err(invalid());
    }
    for group in ["dependencies", "dev-dependencies"] {
        if let Some(deps) = manifest.get(group).and_then(toml::Value::as_table)
            && deps.values().any(|dep| {
                ["path", "git", "registry", "workspace"]
                    .iter()
                    .any(|key| dep.get(key).is_some())
            })
        {
            return Err(invalid());
        }
    }
    let mut dirs = vec![root.join("src")];
    let mut remaining = 4096usize;
    while let Some(dir) = dirs.pop() {
        if !dir.symlink_metadata()?.is_dir() || dir.canonicalize()? != dir {
            return Err(invalid());
        }
        for entry in fs::read_dir(dir)? {
            remaining = remaining.checked_sub(1).ok_or_else(invalid)?;
            let entry = entry?;
            let kind = entry.file_type()?;
            let path = entry.path();
            if kind.is_symlink() {
                return Err(invalid());
            }
            if !kind.is_dir() && path.extension().is_none_or(|ext| ext != "rs") {
                continue;
            }
            let name = entry.file_name();
            let name = name.to_str().ok_or_else(invalid)?;
            if name.starts_with('.')
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
            {
                return Err(invalid());
            }
            if kind.is_dir() {
                dirs.push(path);
                continue;
            }
            let relative = path
                .strip_prefix(root)
                .map_err(|_| invalid())?
                .to_string_lossy()
                .replace('\\', "/");
            files.insert(
                format!("model/{relative}"),
                regular(root, &path, &mut budget)?,
            );
        }
    }
    if !files.contains_key("model/src/lib.rs") {
        return Err(invalid());
    }
    Ok(files)
}

pub(in crate::workbench) fn variant_project(root: &Path) -> io::Result<Sources> {
    let mut files = project(root)?;
    let lock = root.join("Cargo.lock");
    if lock.try_exists()? {
        let mut budget =
            32 * 1024 * 1024 - files.values().map(|bytes| bytes.len() as u64).sum::<u64>();
        files.insert(
            "model/Cargo.lock".into(),
            regular(root, &lock, &mut budget)?,
        );
    }
    Ok(files)
}

/// Compare generated domain definitions separately from search and constraints.
pub(in crate::workbench) fn identities(root: &Path) -> io::Result<(String, Option<String>)> {
    let mut files = variant_project(root)?;
    let revision = digest(&files);
    files.retain(|name, _| name.starts_with("model/src/domain/") || name == "model/src/domain.rs");
    Ok((revision, (!files.is_empty()).then(|| digest(&files))))
}

pub(super) fn digest(files: &Sources) -> String {
    let mut hash = Sha256::new();
    for (name, bytes) in files {
        hash.update(name);
        hash.update([0]);
        hash.update(Sha256::digest(bytes));
    }
    format!("{:x}", hash.finalize())
}

pub(crate) fn fingerprint(root: &Path) -> io::Result<String> {
    project(root).map(|files| digest(&files))
}

fn changed() -> ServiceError {
    ServiceError::new(
        "stale",
        "The source or build no longer matches this run. Register the model again and start a new run.",
    )
}

pub(super) fn reviewed(service: &Service, run: &Value) -> Result<(Sources, Value), ServiceError> {
    let model = run["model"].as_str().ok_or_else(changed)?;
    let (source, engine): (String, String) = service
        .conn
        .query_row(
            "SELECT source,engine FROM wb_models WHERE id=?1",
            [model],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or_else(changed)?;
    if engine.is_empty() || run["config"]["engine"] != engine {
        return Err(changed());
    }
    let service_dir = service.service_dir().ok_or_else(changed)?;
    let root = guards::project_dir(&source, Some(&service_dir))?;
    if root != Path::new(&source) {
        return Err(changed());
    }
    let revision = Path::new(&engine).parent().ok_or_else(changed)?;
    if revision.parent() != Some(service_dir.join("custom").join(model).as_path())
        || revision.canonicalize().ok() != Some(revision.to_owned())
    {
        return Err(changed());
    }
    let mut files =
        project(&root).map_err(|e| ServiceError::new("unsupported_source", e.to_string()))?;
    let selected: Vec<_> = files.keys().cloned().collect();
    let mut budget = 8 * 1024 * 1024;
    let mut read =
        |name: &str| regular(revision, &revision.join(name), &mut budget).map_err(|_| changed());
    if read("source.sha256")? != digest(&files).as_bytes() {
        return Err(changed());
    }
    for (name, original) in [
        ("Cargo.lock", "Cargo.lock"),
        ("Cargo.toml", "portable.toml"),
        ("src/main.rs", "src/main.rs"),
    ] {
        files.insert(name.into(), read(original)?);
    }
    // The host inherits its package metadata and dependency pins from the
    // adapter workspace. The user's CLI project remains its own workspace.
    let runtime: toml::Value =
        toml::from_str(include_str!("../../../../../engine/Cargo.toml")).map_err(|_| changed())?;
    let mut manifest: toml::Value =
        toml::from_str(std::str::from_utf8(&files["Cargo.toml"]).map_err(|_| changed())?)
            .map_err(|_| changed())?;
    let mut workspace = runtime["workspace"].clone();
    workspace["members"] = toml::Value::Array(vec!["runtime/host".into()]);
    workspace
        .as_table_mut()
        .ok_or_else(changed)?
        .insert("exclude".into(), toml::Value::Array(vec!["model".into()]));
    manifest
        .as_table_mut()
        .ok_or_else(changed)?
        .insert("workspace".into(), workspace);
    files.insert(
        "Cargo.toml".into(),
        toml::to_string(&manifest)
            .map_err(|_| changed())?
            .into_bytes(),
    );
    let lock = std::str::from_utf8(&files["Cargo.lock"]).map_err(|_| changed())?;
    if lock.lines().any(|line| {
        line.starts_with("source = ")
            && line != "source = \"registry+https://github.com/rust-lang/crates.io-index\""
    }) {
        return Err(changed());
    }
    let review = json!({"run":run["id"],"files":selected,"digest":digest(&files)});
    Ok((files, review))
}
