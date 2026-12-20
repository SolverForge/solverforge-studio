//! Self-contained source handoff for the built-in dispatch case.
use crate::{dispatch::ServiceError, workbench::guards};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

// Only build-time inputs on this list may leave Studio. Never walk a user's project.
macro_rules! model {
    ($path:literal) => {
        (
            concat!("dispatch/", $path),
            include_bytes!(concat!("../../../samples/van-loading/optimizer/", $path)),
        )
    };
}

const FILES: &[(&str, &[u8])] = &[
    model!("Cargo.toml"),
    model!("solver.toml"),
    model!("solverforge.app.toml"),
    model!("src/api/dto.rs"),
    model!("src/api/mod.rs"),
    model!("src/api/telemetry.rs"),
    model!("src/assignment.rs"),
    model!("src/constraints/assemble.rs"),
    model!("src/constraints/dispatch_minutes.rs"),
    model!("src/constraints/mod.rs"),
    model!("src/constraints/van_capacity.rs"),
    model!("src/data/data_seed.rs"),
    model!("src/data/mod.rs"),
    model!("src/domain/crate_item.rs"),
    model!("src/domain/mod.rs"),
    model!("src/domain/plan.rs"),
    model!("src/domain/van.rs"),
    model!("src/lib.rs"),
    model!("src/main.rs"),
    model!("src/solver/mod.rs"),
    model!("src/solver/service.rs"),
    model!("tests/benchmark.rs"),
    (
        "dispatch/src/bin/dispatch-service.rs",
        include_bytes!("../export/dispatch-service.rs"),
    ),
    (
        "dispatch/tests/service.rs",
        include_bytes!("../export/service_test.rs"),
    ),
    ("Cargo.toml", include_bytes!("../export/Cargo.toml.in")),
    ("Cargo.lock", include_bytes!("../export/Cargo.lock.in")),
    ("src/lib.rs", include_bytes!("../export/lib.rs")),
    ("src/main.rs", include_bytes!("../export/main.rs")),
    (
        "src/capacity.rs",
        include_bytes!("../../validation/src/capacity.rs"),
    ),
    (
        "src/capacity/geometry.rs",
        include_bytes!("../../validation/src/capacity/geometry.rs"),
    ),
    (
        "src/capacity/reduction.rs",
        include_bytes!("../../validation/src/capacity/reduction.rs"),
    ),
    ("known.json", include_bytes!("../export/known.json")),
    (
        "overloaded.json",
        include_bytes!("../export/overloaded.json"),
    ),
    ("MODEL.md", include_bytes!("../export/MODEL.md")),
    ("replay.sh", include_bytes!("../export/replay.sh")),
    ("LICENSE", include_bytes!("../../../LICENSE")),
    (
        "load.lp",
        include_bytes!("../../../samples/van-loading/load.lp"),
    ),
    (
        "load.lp.mapping.json",
        include_bytes!("../../../samples/van-loading/load.lp.mapping.json"),
    ),
];

/// The destination must be new. A complete handoff ends with the checksum manifest.
pub fn export_dispatch(path: &str, service_dir: Option<&Path>) -> Result<String, ServiceError> {
    export_files(path, service_dir, FILES)
}

pub(crate) fn export_files(
    path: &str,
    service_dir: Option<&Path>,
    files: &[(&str, &[u8])],
) -> Result<String, ServiceError> {
    let requested = Path::new(path);
    let name = requested
        .file_name()
        .ok_or_else(|| ServiceError::new("invalid_path", "Choose a new folder"))?;
    let parent = requested
        .parent()
        .and_then(Path::to_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(".");
    let destination = guards::project_dir(parent, service_dir)?.join(name);
    guards::check_path(&destination, service_dir)?;
    write_kit(&destination, files).map_err(|error| {
        if error.kind() == io::ErrorKind::AlreadyExists {
            ServiceError::new(
                "already_exists",
                "That folder already exists. Choose a new folder name.",
            )
        } else {
            ServiceError::new("export_failed", format!("Incomplete export: {error}"))
        }
    })?;
    Ok(destination.display().to_string())
}

fn write_kit(destination: &Path, files: &[(&str, &[u8])]) -> io::Result<()> {
    fs::create_dir(destination)?;
    let mut manifest = String::new();
    let mut directories = std::collections::HashSet::new();
    for &(relative, bytes) in files {
        let mut dir = destination.to_path_buf();
        for component in Path::new(relative)
            .parent()
            .ok_or_else(|| io::Error::other("Missing parent"))?
            .components()
        {
            let std::path::Component::Normal(name) = component else {
                return Err(io::Error::other("Invalid export path"));
            };
            dir.push(name);
            if directories.insert(dir.clone()) {
                fs::create_dir(&dir)?;
            }
        }
        let path = destination.join(relative);
        fs::File::create_new(&path)?.write_all(bytes)?;
        if fs::read(path)? != bytes {
            return Err(io::Error::other(format!(
                "verification failed for {relative}"
            )));
        }
        manifest.push_str(&format!("{:x}  {relative}\n", Sha256::digest(bytes)));
    }
    fs::File::create_new(destination.join("SHA256SUMS"))?.write_all(manifest.as_bytes())
}
