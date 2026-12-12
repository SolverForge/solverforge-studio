//! Local IPC: a per-user service on an owner-only Unix socket with peer
//! credential checks (PLAN §3). One writer per project is enforced by the
//! mutex around the Service.

use crate::dispatch::{Command, Service, ServiceError};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Bind the socket with owner-only permissions. A stale socket from a dead
/// service is replaced.
pub fn bind(socket_path: &Path) -> std::io::Result<UnixListener> {
    if let Some(parent) = socket_path.parent() {
        std::fs::create_dir_all(parent)?;
        restrict_dir(parent)?;
    }
    if socket_path.exists() {
        // Only remove it when no live service answers; a live socket would
        // mean two writers, so probe it first.
        use std::os::unix::fs::FileTypeExt;
        if !socket_path.symlink_metadata()?.file_type().is_socket()
            || !matches!(UnixStream::connect(socket_path),Err(e) if e.kind()==std::io::ErrorKind::ConnectionRefused)
        {
            return Err(std::io::Error::other("a service already owns this socket"));
        }
        std::fs::remove_file(socket_path)?;
    }
    let listener = UnixListener::bind(socket_path)?;
    restrict_socket(socket_path)?;
    Ok(listener)
}

fn restrict_dir(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
}

fn restrict_socket(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
}

/// The build identity compiled into both the service and its clients.
pub const BUILD: &str = env!("STUDIO_SERVICE_BUILD");

/// The build answering on this socket, if a compatible service answers.
pub fn probe(socket_path: &Path) -> Option<String> {
    if !socket_path.exists() {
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
pub fn serve(listener: UnixListener, service: Arc<Mutex<Service>>) -> std::io::Result<()> {
    for stream in listener.incoming() {
        let stream = stream?;
        if !peer_is_owner(&stream)? {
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
    Ok(())
}

fn handle_connection(stream: UnixStream, service: Arc<Mutex<Service>>) -> std::io::Result<()> {
    let mut writer = stream.try_clone()?;
    let reader = BufReader::new(stream);
    for line in reader.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let command = serde_json::from_str::<Command>(&line);
        if matches!(&command, Ok(cmd) if cmd.op == "service.shutdown") {
            // Hold the lock so no command is mid-transaction, then exit.
            let _quiet = service.lock();
            writer.write_all(b"{\"ok\":true}\n")?;
            std::process::exit(0);
        }
        let response = match command {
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

/// Reject peers whose effective uid differs from the socket owner's.
pub(crate) fn peer_is_owner(stream: &UnixStream) -> std::io::Result<bool> {
    let peer_uid = peer_uid(stream)?;
    Ok(peer_uid == nix_uid())
}

fn peer_uid(stream: &UnixStream) -> std::io::Result<u32> {
    use std::os::fd::AsRawFd;
    unsafe {
        let mut ucred = libc::ucred {
            pid: 0,
            uid: 0,
            gid: 0,
        };
        let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
        let rc = libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut ucred as *mut libc::ucred).cast(),
            &mut len,
        );
        if rc != 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(ucred.uid)
    }
}

fn nix_uid() -> u32 {
    unsafe { libc::getuid() }
}

#[cfg(test)]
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

        let mut stream = UnixStream::connect(&socket).unwrap();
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

        let mut stream = UnixStream::connect(&socket).unwrap();
        stream.write_all(b"this is not json\n").unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["code"], "invalid_command");
        std::fs::remove_dir_all(&dir).ok();
    }
}
