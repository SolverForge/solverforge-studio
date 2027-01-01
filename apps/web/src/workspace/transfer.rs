//! Browser file boundaries. Neither a client path nor an archive names a host file.
use super::*;
use std::{fs, io::Write, process::Command};

const MAX: usize = 10 * 1024 * 1024;
pub(super) fn relative(name: &str) -> io::Result<PathBuf> {
    if name.len() > 512
        || name.split('/').count() > 20
        || name.split('/').any(|p| {
            p.is_empty()
                || p.starts_with('.')
                || p.contains([':', '\\'])
                || p.chars().any(char::is_control)
        })
    {
        return Err(io::Error::other(
            "Choose ordinary, non-hidden project files",
        ));
    }
    Ok(PathBuf::from(name))
}
fn decode(file: &Value) -> io::Result<Vec<u8>> {
    let encoded = file["data"]
        .as_str()
        .ok_or_else(|| io::Error::other("Missing upload"))?;
    let bytes = STANDARD.decode(encoded).map_err(io::Error::other)?;
    if bytes.len() > MAX {
        return Err(io::Error::other("Maximum upload is 10 MiB"));
    }
    Ok(bytes)
}
pub(super) fn upload(data: &Path, args: &Value) -> io::Result<PathBuf> {
    let files = args["files"]
        .as_array()
        .filter(|v| !v.is_empty() && v.len() <= 512)
        .ok_or_else(|| io::Error::other("Choose 1 to 512 files"))?;
    let root = data.join("projects");
    fs::create_dir_all(&root)?;
    if root.canonicalize()? != root {
        return Err(io::Error::other("Invalid projects root"));
    }
    let stage = tempfile::tempdir_in(&root)?;
    let mut total = 0;
    for file in files {
        let path = relative(file["name"].as_str().unwrap_or_default())?;
        let bytes = decode(file)?;
        total += bytes.len();
        if total > MAX {
            return Err(io::Error::other("Maximum upload is 10 MiB"));
        }
        let dest = stage.path().join(path);
        fs::create_dir_all(dest.parent().unwrap())?;
        let mut output = fs::File::create_new(&dest)?;
        output.write_all(&bytes)?;
        output.sync_all()?;
        if fs::read(&dest)? != bytes {
            return Err(io::Error::other("Incomplete upload"));
        }
    }
    let dir = root.join(format!("copy-{}", RequestId::generate()));
    fs::rename(stage.path(), &dir)?;
    Ok(dir)
}

pub(super) fn import(
    socket: &Path,
    id: &RequestId,
    op: &str,
    project: Option<&str>,
    revision: Option<&str>,
    mut args: Value,
) -> io::Result<Value> {
    let bytes = decode(&args["files"][0])?;
    if op == "workbench.profile_import" {
        let document: Value = serde_json::from_slice(&bytes)?;
        return client::ui_call(socket, id, op, None, None, &json!({"document":document}));
    }
    let stage = tempfile::Builder::new().prefix("plan-").tempdir()?;
    let path = stage.path().join("request.json");
    fs::write(&path, bytes)?;
    args.as_object_mut().unwrap().remove("files");
    args["path"] = json!(path);
    client::investigate(
        socket,
        id,
        project.unwrap_or_default(),
        revision.unwrap_or_default(),
        op,
        &args,
    )
}

pub(super) fn archive(stage: &Path, name: &str, filename: &str) -> io::Result<PathBuf> {
    let archive = stage.join(filename);
    if !Command::new("/usr/bin/tar")
        .env_clear()
        .current_dir(stage)
        .arg("-cf")
        .arg(&archive)
        .arg(name)
        .status()?
        .success()
    {
        return Err(io::Error::other("Could not archive source"));
    }
    Ok(archive)
}

pub(super) fn export(
    socket: &Path,
    id: &RequestId,
    op: &str,
    mut args: Value,
) -> io::Result<Value> {
    let stage = tempfile::Builder::new().prefix("export-").tempdir()?;
    let name = match op {
        "workbench.export_optimizer" => "optimizer-kit",
        "workbench.export_dispatch" => "dispatch-kit",
        "workbench.profile_export" => "profile.json",
        _ => "plan.json",
    };
    let path = stage.path().join(name);
    args["path"] = json!(path);
    let mut reply = client::ui_call(socket, id, op, None, None, &args)?;
    if reply["ok"] != true {
        return Ok(reply);
    }
    let (download, source) = if matches!(
        op,
        "workbench.export_dispatch" | "workbench.export_optimizer"
    ) {
        let filename = if op == "workbench.export_dispatch" {
            "dispatch-kit.tar"
        } else {
            "optimizer-kit.tar"
        };
        (filename, archive(stage.path(), name, filename)?)
    } else {
        (name, path)
    };
    if fs::metadata(&source)?.len() > MAX as u64 {
        return Err(io::Error::other("Download exceeds 10 MiB"));
    }
    reply["path"] = json!(download);
    reply["download"] = json!(STANDARD.encode(fs::read(source)?));
    Ok(reply)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copies_are_atomic_and_never_accept_host_paths() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().canonicalize().unwrap();
        let file = |name: &str| json!({"name":name,"data":STANDARD.encode([0,255,1])});
        for name in [
            "/etc/hosts",
            "../a",
            "a/../b",
            "C:/file",
            "a\\b",
            "a//b",
            ".env",
            "x/.git/config",
            "valid.lp",
        ] {
            assert!(upload(&data, &json!({"files":[file("valid.lp"),file(name)]})).is_err());
            assert_eq!(fs::read_dir(data.join("projects")).unwrap().count(), 0);
        }
        let args = json!({"files":[file("sub/a.lp"),file("sub/a.lp.mapping.json")]});
        let first = upload(&data, &args).unwrap();
        assert_ne!(first, upload(&data, &args).unwrap());
        assert_eq!(fs::read(first.join("sub/a.lp")).unwrap(), [0, 255, 1]);
    }
}
