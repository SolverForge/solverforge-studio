//! Thin client over the local socket. The desktop app and the agent
//! adapter are both clients of the same operations.

mod investigation;
pub use investigation::{investigate, is_investigation};

use crate::server;
use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::time::Duration;

use std::io;
use std::path::Path;
use studio_project::RequestId;

/// Only the explicit sample action installs data. Reopening preserves local edits.
pub fn open_sample(data: &Path) -> io::Result<Value> {
    open_sample_in(data, &data.join("projects"))
}

/// The container keeps user sources outside the protected service directory.
pub fn open_sample_in(data: &Path, projects: &Path) -> io::Result<Value> {
    let folder = projects.join("van-loading");
    if !folder.try_exists()? {
        let exe = std::env::current_exe()?;
        let bin = exe
            .parent()
            .ok_or_else(|| io::Error::other("Missing executable directory"))?;
        let source = [
            bin.join("samples/van-loading"),
            bin.join("../Resources/samples/van-loading"),
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples/van-loading"),
        ]
        .into_iter()
        .find(|dir| dir.is_dir())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Sample project not installed"))?;
        std::fs::create_dir_all(projects)?;
        let stage = projects.join(format!(".sample-{}", RequestId::generate()));
        std::fs::create_dir(&stage)?;
        let install = || -> io::Result<()> {
            for name in include_str!("../../../packaging/sample-files.txt").lines() {
                let dest = stage.join(name.strip_suffix(".in").unwrap_or(name));
                std::fs::create_dir_all(dest.parent().unwrap())?;
                std::fs::copy(source.join(name), dest)?;
            }
            std::fs::rename(&stage, &folder)
        };
        if let Err(error) = install() {
            let _ = std::fs::remove_dir_all(&stage);
            if !folder.is_dir() {
                return Err(error);
            }
        }
    }
    open_project(data, &folder)
}

pub fn open_project(data: &Path, folder: &Path) -> io::Result<Value> {
    let folder = std::path::absolute(folder)?;
    let socket = ensure_service(data)?;
    let receipt = call(
        &socket,
        &serde_json::json!({"v":1,"actor":"ui","op":"project.open_folder","id":RequestId::generate(),"args":{"path":folder}}),
    )?;
    if receipt["ok"] != true {
        return Ok(receipt);
    }
    let replay = call(
        &socket,
        &serde_json::json!({"v":1,"actor":"ui","op":"events.replay","id":RequestId::generate(),"project":receipt["project"]["id"],"args":{"job":receipt["job"],"attempt":1,"cursor":0}}),
    )?;
    if replay["ok"] != true {
        return Ok(replay);
    }
    let event = &replay["events"][0];
    if event["kind"] != "completed"
        || event["sequence"] != 1
        || event["payload_ref"] != receipt["revision"]["digest"]
    {
        return Err(io::Error::other("Snapshot journal mismatch"));
    }
    Ok(receipt)
}

/// Read only recognized, regular formulation inputs.
pub(crate) fn snapshot_folder(folder: &Path) -> io::Result<Value> {
    let mut files = std::collections::BTreeMap::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let file = entry.path();
        if !matches!(
            file.extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .as_deref(),
            Some("lp" | "mps")
        ) {
            continue;
        }
        if !entry.file_type()?.is_file() || entry.metadata()?.len() > 16 * 1024 * 1024 {
            return Err(io::Error::other(
                "Expected a regular LP/MPS file up to 16 MiB",
            ));
        }
        let text = std::fs::read_to_string(file)?;
        files.insert(
            entry
                .file_name()
                .into_string()
                .map_err(|_| io::Error::other("Expected UTF-8 filenames"))?,
            text,
        );
    }
    let formulations = files.keys().cloned().collect::<Vec<_>>();
    for name in &formulations {
        for kind in ["mapping.json", "export.json", "sol", "glp"] {
            let sidecar = format!("{name}.{kind}");
            let path = folder.join(&sidecar);
            let meta = match path.symlink_metadata() {
                Ok(meta) => meta,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            };
            if !meta.is_file() || meta.len() > 1024 * 1024 {
                return Err(io::Error::other(format!(
                    "Expected a regular {kind} file up to 1 MiB"
                )));
            }
            files.insert(sidecar, std::fs::read_to_string(path)?);
        }
        // Derive local names from the formulation, never from declaration paths.
        let Some(export) = files
            .get(&format!("{name}.export.json"))
            .and_then(|text| serde_json::from_str::<Value>(text).ok())
        else {
            continue;
        };
        let Some(inputs) = export["inputs"].as_array() else {
            continue;
        };
        for extension in ["mod", "dat"] {
            let sibling = Path::new(name).with_extension(extension);
            let Some(label) = sibling.to_str() else {
                continue;
            };
            if !inputs.iter().any(|entry| entry["name"] == label) {
                continue;
            }
            let path = folder.join(&sibling);
            if let Ok(meta) = path.symlink_metadata()
                && meta.is_file()
                && meta.len() <= 1024 * 1024
                && let Ok(text) = std::fs::read_to_string(path)
                && !text.contains('\0')
            {
                files.insert(label.to_owned(), text);
            }
        }
    }
    Ok(serde_json::json!({"path":folder,"files":files,"formulations":formulations}))
}

/// The socket of a service of this exact build, started if needed; a
/// service from another build is asked to stop first.
pub fn ensure_service(data: &Path) -> io::Result<PathBuf> {
    let absolute = std::path::absolute(data)?;
    let data = absolute.as_path();
    // Folder load, catalog discovery and terminal commands can all arrive at startup.
    // Only one caller may retire a stale service and claim its replacement.
    std::fs::create_dir_all(data)?;
    let startup = std::fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(data.join("service-start.lock"))?;
    startup.lock()?;
    let socket = crate::ipc::endpoint(data);
    let build = server::BUILD;
    let running = server::probe(&socket);
    if running.as_deref() != Some(build) {
        crate::store::check_compatible(&data.join("service.db")).map_err(io::Error::other)?;
    }
    if running.as_deref().is_some_and(|b| b != build) {
        // A service from another build owns the socket: replace it.
        call(
            &socket,
            &serde_json::json!({"v":1,"id":"shutdown","op":"service.shutdown","args":{},"actor":"ui"}),
        )?;
        let start = std::time::Instant::now();
        while server::probe(&socket).is_some() {
            if start.elapsed() > Duration::from_secs(3) {
                return Err(io::Error::other("Previous service did not stop"));
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }
    if running.as_deref() != Some(build) {
        let mut exe = std::env::current_exe()?.with_file_name("studio-service");
        // CreateProcess needs the extension, and the loader applies its DLL
        // search to the exact name.
        if cfg!(windows) {
            exe.set_extension("exe");
        }
        let mut command = crate::process::background(&exe);
        // A service outlives the launching window and its working directory.
        command.current_dir(data);
        command.env_clear();
        command.envs(service_env(std::env::vars_os()));
        let mut child = command
            .arg("--data-dir")
            .arg(data)
            .arg("--socket")
            .arg(&socket)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        #[cfg(feature = "container-worker")]
        let (exit, exited) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            #[cfg(feature = "container-worker")]
            let _ = exit.send(child.wait());
            #[cfg(not(feature = "container-worker"))]
            let _ = child.wait();
        });
        // Initial SQLite syncs on a cold container volume can outlast the
        // desktop startup window. Wait for this child, never start a second.
        let timeout = Duration::from_secs(if cfg!(feature = "container-worker") {
            60
        } else {
            3
        });
        let start = std::time::Instant::now();
        while server::probe(&socket).as_deref() != Some(build) {
            #[cfg(feature = "container-worker")]
            if let Ok(status) = exited.try_recv() {
                return Err(io::Error::other(format!(
                    "Project service exited before startup: {}",
                    status?
                )));
            }
            if start.elapsed() > timeout {
                eprintln!(
                    "studio: service did not answer on {} (last handshake: {:?})",
                    socket.display(),
                    crate::server::probe_error(&socket)
                );
                return Err(io::Error::other("Project service unavailable"));
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }
    Ok(socket)
}

/// One command to the project service, with a fresh idempotency key.
pub fn request(data: &Path, op: &str, project: Option<&str>, args: Value) -> io::Result<Value> {
    let socket = ensure_service(data)?;
    ui_call(&socket, &RequestId::generate(), op, project, None, &args)
}

/// Send an owner UI operation to an already selected service. A retry must
/// retain both the request identity and the original revision, not the current
/// selection. This is local IPC, not an allowlist for network callers.
pub fn ui_call(
    socket: &Path,
    id: &RequestId,
    op: &str,
    project: Option<&str>,
    revision: Option<&str>,
    args: &Value,
) -> io::Result<Value> {
    let mut command = serde_json::json!({
        "v": 1, "actor": "ui", "op": op, "id": id, "project": project, "args": args
    });
    if let Some(revision) = revision {
        command["expected_revision"] = Value::from(revision);
    }
    call(socket, &command)
}

/// Local user commands shared by the console, command palette and composer.
pub fn workbench_command(data: &Path, action: &str) -> Value {
    use serde_json::json;
    match action {
        "status" | "models" | "runs" => {
            request(data, &format!("workbench.{action}"), None, json!({})).unwrap_or_else(|e| {
                match e
                    .get_ref()
                    .and_then(|err| err.downcast_ref::<crate::dispatch::ServiceError>())
                {
                    Some(error) => error.to_json(),
                    None => json!({"ok":false,"code":"service_io","error":e.to_string()}),
                }
            })
        }
        _ => {
            json!({"ok":false,"code":"invalid_argument","error":"Expected status, models or runs"})
        }
    }
}

/// What the service may know of the desktop's environment: where the
/// user's files, tools and Hermes live, and how to reach the network.
/// Nothing else passes, so no credential or token reaches it. Custom builds need Cargo on the service path.
const SERVICE_ENV: [&str; 27] = [
    "STUDIO_WORKBENCH_ENGINE",
    "PATH",
    "HOME",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "SystemRoot",
    "WINDIR",
    "HERMES_HOME",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "RUSTUP_TOOLCHAIN",
    "TMPDIR",
    "TMP",
    "TEMP",
    "LANG",
    "LC_ALL",
    "XDG_DATA_HOME",
    "XDG_CONFIG_HOME",
    "XDG_CACHE_HOME",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "NO_PROXY",
    "https_proxy",
    "no_proxy",
];

fn service_env(
    vars: impl IntoIterator<Item = (std::ffi::OsString, std::ffi::OsString)>,
) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    vars.into_iter()
        .filter(|(key, _)| SERVICE_ENV.iter().any(|k| key.as_os_str() == *k))
        .collect()
}

/// How long a reply may take. The timeout only tells a dead service from a
/// busy one, so commands that read large files, run the engine or copy a
/// database get the time that work takes; everything else answers at once.
fn reply_timeout(op: &str) -> Duration {
    const SLOW: &[&str] = &[
        "settings.map_validate",
        "settings.map_area",
        "workbench.edits",
        "workbench.view",
        "workbench.move_preview",
        "workbench.move_apply",
        "workbench.fill",
        "workbench.fill_apply",
        "workbench.changes",
        "workbench.dataset_create",
        "workbench.dataset_check",
        "workbench.dataset_patch",
        "workbench.evaluate",
        "workbench.draft_submit",
        "workbench.compare",
        "workbench.export",
        "workbench.export_dispatch",
        "workbench.export_optimizer",
        "workbench.model_register",
        "workbench.variant_source",
        "workbench.variant_review",
        "workbench.variant_draft_save",
        "workbench.variant_create",
        "workbench.variant_check",
        "workbench.profile_import",
    ];
    if SLOW.contains(&op) {
        Duration::from_secs(30 * 60)
    } else {
        Duration::from_secs(5)
    }
}

pub fn call(socket: &Path, command: &Value) -> io::Result<Value> {
    let mut stream = crate::ipc::connect(socket)?;
    if !crate::ipc::peer_is_owner(&stream)? {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let op = command["op"].as_str().unwrap_or_default();
    let timeout = if op == "formulation.review" {
        let ms = command["args"]["limits"]["milliseconds"]
            .as_u64()
            .filter(|&ms| ms <= studio_project::revision::MAX_REVIEW_MS)
            .unwrap_or(1000);
        Duration::from_millis(ms) + Duration::from_secs(30)
    } else {
        reply_timeout(op)
    };
    crate::ipc::set_timeouts(&stream, timeout)?;
    writeln!(stream, "{command}")?;
    let mut line = String::new();
    let closed = || {
        io::Error::new(
            io::ErrorKind::UnexpectedEof,
            format!("The service closed the connection without replying to {op}"),
        )
    };
    BufReader::new(stream)
        .read_line(&mut line)
        .map_err(|e| match e.kind() {
            io::ErrorKind::BrokenPipe
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::UnexpectedEof
                if line.is_empty() =>
            {
                closed()
            }
            _ => e,
        })?;
    if line.trim().is_empty() {
        return Err(closed());
    }
    serde_json::from_str(&line).map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::reply_timeout;
    use std::time::Duration;

    #[test]
    fn the_service_gets_where_things_are_and_no_credentials() {
        let vars = [
            ("PATH", "/usr/bin"),
            ("HOME", "/home/a"),
            ("OPENAI_API_KEY", "sk-x"),
            ("GITHUB_TOKEN", "t"),
            ("HERMES_HOME", "/h"),
            ("STUDIO_WORKBENCH_ENGINE", "/opt/solverforge-workbench"),
            ("AWS_SECRET_ACCESS_KEY", "s"),
        ]
        .map(|(k, v)| (k.into(), v.into()));
        let kept: Vec<String> = super::service_env(vars)
            .into_iter()
            .map(|(k, _)| k.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            kept,
            ["PATH", "HOME", "HERMES_HOME", "STUDIO_WORKBENCH_ENGINE"]
        );
    }

    #[test]
    fn work_that_reads_or_copies_data_gets_the_time_it_takes() {
        assert_eq!(
            reply_timeout("workbench.dataset_create"),
            Duration::from_secs(1800)
        );
        assert_eq!(reply_timeout("workbench.status"), Duration::from_secs(5));
    }
}
