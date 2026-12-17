use std::path::{Path, PathBuf};

/// Use the judge beside the service under test, including cross and release builds.
pub fn dispatch() -> PathBuf {
    Path::new(env!("CARGO_BIN_EXE_studio-service"))
        .with_file_name(format!("studio-dispatch{}", std::env::consts::EXE_SUFFIX))
}
