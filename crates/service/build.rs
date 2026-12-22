//! Service build identity: a digest of every source the service and its
//! protocol types compile from. The desktop replaces a running service whose
//! identity differs from the one it was built against.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

fn collect(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("readable source tree") {
        let path = entry.expect("readable entry").path();
        if path.is_dir() {
            collect(&path, files);
        } else {
            files.push(path);
        }
    }
}

fn main() {
    let roots = [
        PathBuf::from("src"),
        PathBuf::from("export"),
        PathBuf::from("../../samples/van-loading/export"),
        PathBuf::from("../../engine/ORIGIN.md"),
        PathBuf::from("../../LICENSE"),
        PathBuf::from("../../samples/van-loading/load.lp.mapping.json"),
        PathBuf::from("../../samples/van-loading/optimizer/tests"),
        PathBuf::from("../../samples/van-loading/optimizer/Cargo.toml"),
        PathBuf::from("../../samples/van-loading/optimizer/solver.toml"),
        PathBuf::from("../../samples/van-loading/optimizer/solverforge.app.toml"),
        PathBuf::from("Cargo.toml"),
        PathBuf::from("../project/src"),
        PathBuf::from("../project/Cargo.toml"),
        PathBuf::from("../validation/src"),
        PathBuf::from("../../samples/van-loading/optimizer/src"),
        PathBuf::from("../../workers/highs/src"),
        PathBuf::from("../../Cargo.lock"),
        PathBuf::from("../../samples/van-loading/load.lp"),
    ];
    let mut files = Vec::new();
    for root in &roots {
        println!("cargo::rerun-if-changed={}", root.display());
        if root.is_dir() {
            collect(root, &mut files);
        } else {
            files.push(root.clone());
        }
    }
    // Embed only pinned host files. Never package an installed tree or target directory.
    // Every engine source the exported workspace compiles must be listed, or an export
    // builds in Studio and fails outside it.
    let listed: Vec<&str> = include_str!("export/stock-files.txt").lines().collect();
    for dir in ["host/src", "app/src"] {
        let mut sources = Vec::new();
        collect(&PathBuf::from(format!("../../engine/{dir}")), &mut sources);
        for source in sources {
            let relative = source.strip_prefix("../../engine").unwrap();
            assert!(
                listed.iter().any(|name| Path::new(name) == relative),
                "engine/{} is compiled by exports but missing from export/stock-files.txt",
                relative.display()
            );
        }
        println!("cargo::rerun-if-changed=../../engine/{dir}");
    }
    let mut stock = String::from("&[\n");
    for name in listed {
        let source = PathBuf::from(format!("../../engine/{name}"));
        println!("cargo::rerun-if-changed={}", source.display());
        stock.push_str(&format!(
            "({name:?}, include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/\", {:?}))),\n",
            source
        ));
        files.push(source);
    }
    stock.push(']');
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(out.join("stock.rs"), stock).unwrap();
    files.sort();
    let mut hasher = Sha256::new();
    for file in &files {
        hasher.update(file.to_string_lossy().as_bytes());
        hasher.update([0]);
        hasher.update(std::fs::read(file).expect("readable source file"));
        hasher.update([0]);
    }
    println!(
        "cargo::rustc-env=STUDIO_SERVICE_BUILD={}-{:x}",
        std::env::var("CARGO_PKG_VERSION").unwrap(),
        hasher.finalize()
    );
}
