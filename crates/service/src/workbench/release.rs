//! Explicit per-user installation of the reviewed stock engine. Never download on discovery.
use super::{ENGINE_VERSION, RELEASE_URL, ServiceError, download_asset, hex_digest, stock_version};
use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const MAX_BYTES: u64 = 128 * 1024 * 1024;

// engine-v0.3.0 attestations and hashes from the pinned Workbench engine_bin.py.
fn reviewed(os: &str, arch: &str) -> Result<(&'static str, &'static str), ServiceError> {
    Ok(match (os, arch) {
        ("linux", "x86_64") => (
            "x86_64-unknown-linux-musl",
            "aa159d8b6c26e3ccb84f892c9f2f44ba70b8215452c7e7a13c3fb2e8abe834cd",
        ),
        ("linux", "aarch64") => (
            "aarch64-unknown-linux-musl",
            "105238ca150c34dcef191c4ca36ee1b77cf3c93eb15720ff45c73862b7d97830",
        ),
        ("macos", "x86_64") => (
            "x86_64-apple-darwin",
            "62f0cf288af3a322bac0bd429bf3a8eee14c7e2dad174dcc4e1e65dad5a49341",
        ),
        ("macos", "aarch64") => (
            "aarch64-apple-darwin",
            "75a6e50bb4244b3edaff96a3c19f8b44e78cb510b81438f2179c361bb5f4d423",
        ),
        ("windows", "x86_64") => (
            "x86_64-pc-windows-gnu",
            "9791fc2a7f751bca44a674c6704d27c580429299643d6ed75a83f7c0d124f1a3",
        ),
        _ => {
            return Err(ServiceError::new(
                "unpublished_engine",
                format!("No reviewed engine {ENGINE_VERSION} checksum for {os}/{arch}"),
            ));
        }
    })
}

fn storage(e: std::io::Error) -> ServiceError {
    ServiceError::new("storage", e.to_string())
}

struct Release {
    path: PathBuf,
    url: String,
    pin: &'static str,
}

impl Release {
    fn current(data: &Path) -> Result<Self, ServiceError> {
        use std::env::consts::{ARCH, EXE_SUFFIX, OS};
        let (target, pin) = reviewed(OS, ARCH)?;
        let name = format!("solverforge-workbench-{target}{EXE_SUFFIX}");
        Ok(Self {
            path: data.join("engines").join(ENGINE_VERSION).join(&name),
            url: format!("{RELEASE_URL}/{name}"),
            pin,
        })
    }

    fn verify(&self, bytes: &[u8]) -> Result<(), ServiceError> {
        if hex_digest(bytes) != self.pin {
            return Err(ServiceError::new(
                "checksum_mismatch",
                format!(
                    "{} failed SHA-256 verification. Run workbench install to repair it.",
                    self.path.display()
                ),
            ));
        }
        Ok(())
    }

    fn check(&self) -> Result<(), ServiceError> {
        let mut bytes = Vec::new();
        fs::File::open(&self.path)
            .map_err(storage)?
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(storage)?;
        self.verify(&bytes)
    }

    fn publish(&self) -> Result<(), ServiceError> {
        let body = download_asset(&self.url, MAX_BYTES, "engine_unavailable")?;
        self.verify(&body)?;
        let tmp = self.path.with_extension(format!(
            "{}.part{}",
            std::process::id(),
            std::env::consts::EXE_SUFFIX
        ));
        let mut file = fs::File::create_new(&tmp).map_err(storage)?;
        let result = (|| {
            file.write_all(&body).map_err(storage)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                file.set_permissions(fs::Permissions::from_mode(0o700))
                    .map_err(storage)?;
            }
            file.sync_all().map_err(storage)?;
            drop(file);
            stock_version(&tmp)?;
            fs::rename(&tmp, &self.path).map_err(storage)
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }
}

pub(super) fn installed(data: &Path) -> Result<Option<PathBuf>, ServiceError> {
    let Ok(release) = Release::current(data) else {
        return Ok(None);
    };
    if !release.path.try_exists().map_err(storage)? {
        return Ok(None);
    }
    Ok(Some(release.path))
}

/// A queued run or a recovering judge may hold a path chosen hours earlier.
pub(super) fn check_before_launch(exe: &Path) -> Result<(), ServiceError> {
    let Some(data) = exe.ancestors().nth(3) else {
        return Ok(());
    };
    if let Ok(release) = Release::current(data)
        && exe == release.path
    {
        release.check()?;
    }
    Ok(())
}

/// Invoked by an explicit local command, outside the project's database lock.
pub fn install(data: &Path) -> Result<Value, ServiceError> {
    if std::env::var_os("STUDIO_WORKBENCH_ENGINE").is_some() {
        return Err(ServiceError::new(
            "engine_override",
            "Unset STUDIO_WORKBENCH_ENGINE before installing the stock engine",
        ));
    }
    let release = Release::current(data)?;
    let dir = release.path.parent().unwrap();
    fs::create_dir_all(dir).map_err(storage)?;
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join("install.lock"))
        .map_err(storage)?;
    lock.lock().map_err(storage)?;
    let (version, reused) = match stock_version(&release.path) {
        Ok(version) => (version, true),
        Err(_) => {
            release.publish()?;
            (stock_version(&release.path)?, false)
        }
    };
    Ok(
        json!({"ok":true,"path":release.path,"version":version["version"],"sha256":release.pin,"reused":reused}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unreviewed_platform_and_changed_binary_are_refused() {
        assert_eq!(
            reviewed("windows", "aarch64").unwrap_err().code,
            "unpublished_engine"
        );
        let release = Release {
            path: "test".into(),
            url: String::new(),
            pin: reviewed("linux", "x86_64").unwrap().1,
        };
        assert_eq!(
            release.verify(b"changed").unwrap_err().code,
            "checksum_mismatch"
        );
    }
}
