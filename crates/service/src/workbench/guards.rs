//! Which files Workbench operations may read and write (PLAN §4.6, catalog
//! behavior `path_guards`): JSON files and Markdown reports, judged after canonicalization
//! so a symlink cannot lead out, never hidden directories (credentials,
//! tool state), system roots or the service's own data.

use crate::dispatch::ServiceError;
use std::path::{Component, Path, PathBuf};

const SYSTEM_ROOTS: [&str; 9] = [
    "/etc", "/usr", "/bin", "/sbin", "/boot", "/dev", "/proc", "/sys", "/var",
];

fn protected(message: impl Into<String>) -> ServiceError {
    ServiceError::new("protected_path", message)
}

fn check(real: &Path, service_dir: Option<&Path>) -> Result<(), ServiceError> {
    for component in real.components() {
        if let Component::Normal(part) = component
            && part.to_string_lossy().starts_with('.')
        {
            return Err(protected("hidden paths are protected"));
        }
    }
    if SYSTEM_ROOTS.iter().any(|root| real.starts_with(root)) {
        return Err(protected("system paths are protected"));
    }
    #[cfg(windows)]
    {
        let text = real.to_string_lossy().to_lowercase();
        if text.contains("\\windows\\") || text.contains("\\program files") {
            return Err(protected("system paths are protected"));
        }
    }
    if let Some(service) = service_dir.and_then(|d| d.canonicalize().ok())
        && real.starts_with(service)
    {
        return Err(protected("the service's own files are protected"));
    }
    Ok(())
}

fn require_extension(path: &Path, what: &str, extension: &str) -> Result<(), ServiceError> {
    if path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
        .as_deref()
        != Some(extension)
    {
        return Err(ServiceError::new(
            "invalid_path",
            format!("{what} paths end in .{extension}"),
        ));
    }
    Ok(())
}

/// The real path of a JSON file to read, refused when it is protected.
pub fn read(path: &str, service_dir: Option<&Path>) -> Result<PathBuf, ServiceError> {
    let given = Path::new(path);
    require_extension(given, "import", "json")?;
    let real = given
        .canonicalize()
        .map_err(|_| ServiceError::new("not_found", format!("no file at {path}")))?;
    require_extension(&real, "import", "json")?;
    check(&real, service_dir)?;
    if !real.is_file() {
        return Err(ServiceError::new("not_found", format!("no file at {path}")));
    }
    Ok(real)
}

/// The real path a JSON file may be written to, refused when it is
/// protected. The directory must exist; the file itself need not.
pub fn write(path: &str, service_dir: Option<&Path>) -> Result<PathBuf, ServiceError> {
    destination(path, service_dir, "json")
}

pub fn write_markdown(path: &str, service_dir: Option<&Path>) -> Result<PathBuf, ServiceError> {
    destination(path, service_dir, "md")
}

fn destination(
    path: &str,
    service_dir: Option<&Path>,
    extension: &str,
) -> Result<PathBuf, ServiceError> {
    let given = Path::new(path);
    require_extension(given, "export", extension)?;
    if given
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(protected("paths may not escape their directory"));
    }
    let name = given
        .file_name()
        .ok_or_else(|| ServiceError::new("invalid_path", "an export path names a file"))?;
    let parent = match given.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let real_parent = parent.canonicalize().map_err(|_| {
        ServiceError::new("invalid_path", format!("no directory {}", parent.display()))
    })?;
    let real = real_parent.join(name);
    // An existing file that is a symlink is judged by where it leads.
    let real = real.canonicalize().unwrap_or(real);
    require_extension(&real, "export", extension)?;
    check(&real, service_dir)?;
    Ok(real)
}

/// Refuses a canonical path that is hidden, a system path or the
/// service's own data.
pub fn check_path(real: &Path, service_dir: Option<&Path>) -> Result<(), ServiceError> {
    check(real, service_dir)
}

/// The real directory of a project to register: registering grants only
/// that project, never a protected tree.
pub fn project_dir(path: &str, service_dir: Option<&Path>) -> Result<PathBuf, ServiceError> {
    let real = Path::new(path)
        .canonicalize()
        .map_err(|_| ServiceError::new("not_a_project", format!("{path} is not a directory")))?;
    if !real.is_dir() {
        return Err(ServiceError::new(
            "not_a_project",
            format!("{path} is not a directory"),
        ));
    }
    check(&real, service_dir)?;
    Ok(real)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_symlink_out_to_a_hidden_file_is_refused() {
        // Outside the temporary directory, which may itself sit under a
        // hidden directory on a developer machine.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(format!("studio-guard-{}", std::process::id()));
        let hidden = dir.join(".secrets");
        std::fs::create_dir_all(&hidden).unwrap();
        std::fs::write(hidden.join("token.json"), "{}").unwrap();
        std::os::unix::fs::symlink(hidden.join("token.json"), dir.join("plan.json")).unwrap();
        let refused = read(dir.join("plan.json").to_str().unwrap(), None).unwrap_err();
        assert_eq!(refused.code, "protected_path");
        let refused = write(dir.join("plan.json").to_str().unwrap(), None).unwrap_err();
        assert_eq!(refused.code, "protected_path");
        std::fs::write(dir.join("open.json"), "{}").unwrap();
        assert!(read(dir.join("open.json").to_str().unwrap(), None).is_ok());
        assert_eq!(
            read(dir.join("open.txt").to_str().unwrap(), None)
                .unwrap_err()
                .code,
            "invalid_path"
        );
        let service = dir.join("service");
        std::fs::create_dir_all(&service).unwrap();
        assert_eq!(
            write(service.join("x.json").to_str().unwrap(), Some(&service))
                .unwrap_err()
                .code,
            "protected_path"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
