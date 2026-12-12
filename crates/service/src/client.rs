//! Thin client over the local socket. The desktop app and the future agent
//! adapter are both clients of the same operations (PLAN §3/§4).

use crate::server;
use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

pub fn socket_path() -> PathBuf {
    std::env::var_os("STUDIO_SOCKET")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("XDG_RUNTIME_DIR")
                .map(PathBuf::from)
                .unwrap_or_default()
                .join("solverforge-studio/service.sock")
        })
}

/// Ensure a service is listening (spawning one beside this binary when the
/// socket is dead), then answer a handshake. Returns the honest state string.
pub fn ensure_connected() -> &'static str {
    let socket = socket_path();
    if !server::probe(&socket) && !spawn_service().map(|()| true).unwrap_or(false) {
        return "service unavailable";
    }
    // The freshly spawned service needs a moment to bind and answer.
    for _ in 0..20 {
        if server::probe(&socket) {
            return "connected (local)";
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    "service unavailable"
}

fn spawn_service() -> std::io::Result<()> {
    let exe_dir = std::env::current_exe()?
        .parent()
        .ok_or_else(|| std::io::Error::other("no exe dir"))?
        .to_path_buf();
    // Installed layout puts both binaries side by side; cargo test runs from
    // deps/, so the build-dir binary is one level up.
    let exe = [
        exe_dir.join("studio-service"),
        exe_dir.parent().unwrap_or(&exe_dir).join("studio-service"),
    ]
    .into_iter()
    .find(|p| p.exists())
    .ok_or_else(|| std::io::Error::other("studio-service binary not found"))?;
    std::process::Command::new(exe)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .stdin(std::process::Stdio::null())
        .spawn()?;
    Ok(())
}

/// Send one command and read the receipt. Bounded by a short timeout: this
/// is a handshake path, never a solve.
pub fn call(command: &Value) -> std::io::Result<Value> {
    let mut stream = UnixStream::connect(socket_path())?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    stream.write_all(format!("{command}\n").as_bytes())?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    serde_json::from_str(&line).map_err(|e| std::io::Error::other(format!("bad receipt: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ensure_connected_spawns_and_answers() {
        // The socket is pointed at scratch so the user's live service (if
        // any) is untouched.
        let dir = std::env::temp_dir().join(format!("studio-client-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        // SAFETY: the client test is the only env writer in this process.
        // Service state stays inside the scratch dir for this test.
        unsafe {
            std::env::set_var("STUDIO_SOCKET", dir.join("service.sock"));
            std::env::set_var("STUDIO_DATA_DIR", dir.join("data"));
        }
        let state = ensure_connected();
        assert_eq!(state, "connected (local)");
        let receipt = call(&serde_json::json!({
            "v": 1, "id": "c1", "op": "service.handshake", "args": {}, "actor": "test"
        }))
        .unwrap();
        assert_eq!(receipt["ok"], true);
        std::fs::remove_dir_all(&dir).ok();
    }
}
