//! The service's request loop over the per-user endpoint (`ipc`). One writer
//! per project is enforced by the mutex around the Service.

use crate::dispatch::{Command, Service, ServiceError};
use crate::ipc::{self, Listener, Stream};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Bind the service endpoint for this data directory; refused while a live
/// service owns it.
pub fn bind(endpoint: &Path) -> std::io::Result<Listener> {
    ipc::bind(endpoint)
}

/// The build identity compiled into both the service and its clients.
pub const BUILD: &str = env!("STUDIO_SERVICE_BUILD");

/// Why a probe fails, for diagnostics: connect, transport or a refusal.
pub fn probe_error(socket_path: &Path) -> Option<String> {
    if !ipc::exists(socket_path) {
        return Some("endpoint absent".into());
    }
    match crate::client::call(
        socket_path,
        &serde_json::json!({"v":1,"id":"probe","op":"service.handshake","args":{},"actor":"probe"}),
    ) {
        Err(e) => Some(e.to_string()),
        Ok(reply) if reply["ok"] != true => Some(format!(
            "refused: {}",
            reply["error"].as_str().unwrap_or("unknown")
        )),
        Ok(_) => None,
    }
}

/// The build answering on this socket, if a compatible service answers.
pub fn probe(socket_path: &Path) -> Option<String> {
    if !ipc::exists(socket_path) {
        return None;
    }
    let reply = crate::client::call(
        socket_path,
        &serde_json::json!({"v":1,"id":"probe","op":"service.handshake","args":{},"actor":"probe"}),
    )
    .ok()?;
    (reply["ok"] == true && reply["service"] == "solverforge-studio")
        .then(|| reply["build"].as_str().unwrap_or_default().to_owned())
}

/// Serve until the listener is closed. Each connection is handled to EOF;
/// malformed lines are answered with an error frame, never crash the service.
pub fn serve(listener: Listener, service: Arc<Mutex<Service>>) -> std::io::Result<()> {
    loop {
        let stream = listener.accept()?;
        // A connection can die between connect and accept (a refused second
        // bind's probe does); macOS then fails socket calls on it. That ends
        // the connection, never the service.
        let Ok(owner) = ipc::peer_is_owner(&stream) else {
            continue;
        };
        if !owner {
            let mut stream = stream;
            let _ = stream.write_all(
                b"{\"ok\":false,\"code\":\"peer_denied\",\"error\":\"connection rejected\"}\n",
            );
            continue;
        }
        let service = Arc::clone(&service);
        std::thread::spawn(move || {
            let _ = handle_connection(stream, service);
        });
    }
}

fn handle_connection(stream: Stream, service: Arc<Mutex<Service>>) -> std::io::Result<()> {
    let mut writer = stream.try_clone()?;
    // A probe that connects and never sends must not hold a worker thread
    // forever; close idle connections.
    crate::ipc::set_timeouts(&stream, std::time::Duration::from_secs(30))?;
    let reader = BufReader::new(stream);
    for line in reader.lines() {
        let line = match line {
            Ok(line) => line,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                break;
            }
            Err(e) => return Err(e),
        };
        if line.trim().is_empty() {
            continue;
        }
        let command = serde_json::from_str::<Command>(&line);
        if matches!(&command, Ok(cmd) if cmd.op == "service.shutdown" && cmd.actor == "ui") {
            // Hold the lock so no command is mid-transaction, then exit.
            let _quiet = service.lock();
            writer.write_all(b"{\"ok\":true}\n")?;
            std::process::exit(0);
        }
        let response = match command {
            // Network I/O must never hold the project writer lock.
            Ok(cmd) if cmd.v == 1 && cmd.actor == "ui" && cmd.op == "workbench.tile" => service
                .lock()
                .map_err(|_| ServiceError::new("busy", "service is shutting down"))
                .and_then(|service| service.tile_request(&cmd.args))
                .and_then(crate::workbench::tiles::fetch)
                .unwrap_or_else(|err| err.to_json()),
            Ok(cmd)
                if cmd.op == "formulation.review"
                    && cmd.args["limits"]["milliseconds"]
                        .as_u64()
                        .is_some_and(|ms| ms > 1000) =>
            {
                // Keep the previous single-worker bound without blocking unrelated clients.
                static LONG_SOLVE: Mutex<()> = Mutex::new(());
                match LONG_SOLVE.try_lock() {
                    Ok(_slot) => {
                        Service::review_shared(&service, &cmd).unwrap_or_else(|e| e.to_json())
                    }
                    Err(_) => {
                        ServiceError::new("busy", "A long formulation solve is already running")
                            .to_json()
                    }
                }
            }
            Ok(cmd) => {
                // Locks are per-command; a busy writer never blocks a
                // different project's reads longer than one command.
                service
                    .lock()
                    .map_err(|_| ServiceError::new("busy", "service is shutting down"))
                    .map(|mut service| service.dispatch(&cmd))
                    .unwrap_or_else(|err| err.to_json())
            }
            Err(e) => serde_json::json!({
                "ok": false,
                "code": "invalid_command",
                "error": e.to_string(),
            }),
        };
        writer.write_all(response.to_string().as_bytes())?;
        writer.write_all(b"\n")?;
        if response.get("op_closed").is_some() {
            break;
        }
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::dispatch::Service;
    use serde_json::Value;

    #[test]
    fn socket_roundtrip_and_foreign_probe() {
        let dir = std::env::temp_dir().join(format!("studio-server-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let socket = dir.join("service.sock");
        let listener = bind(&socket).unwrap();
        let service = Arc::new(Mutex::new(Service::open(&dir).unwrap()));
        let server_thread = std::thread::spawn(move || serve(listener, service).unwrap());

        let mut stream = ipc::connect(&socket).unwrap();
        let cmd = serde_json::json!({ "v": 1, "id": "h1", "op": "service.handshake", "args": {}, "actor": "ui" });
        stream.write_all(format!("{cmd}\n").as_bytes()).unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["ok"], true);
        assert_eq!(response["service"], "solverforge-studio");

        // The socket and its directory are owner-only.
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&socket).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0);

        // A second service refuses to bind a live socket.
        let second = bind(&socket);
        assert!(second.is_err());

        // The accept loop outlives the test; process exit reclaims it.
        drop(server_thread);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn malformed_lines_get_error_frames_not_drops() {
        let dir = std::env::temp_dir().join(format!("studio-server-bad-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let socket = dir.join("service.sock");
        let listener = bind(&socket).unwrap();
        let service = Arc::new(Mutex::new(Service::open(&dir).unwrap()));
        std::thread::spawn(move || serve(listener, service).unwrap());

        let mut stream = ipc::connect(&socket).unwrap();
        stream.write_all(b"this is not json\n").unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["code"], "invalid_command");
        std::fs::remove_dir_all(&dir).ok();
    }
}
