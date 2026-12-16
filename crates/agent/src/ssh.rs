//! OpenSSH owns authentication and known hosts. Forward one loopback WebSocket
//! over `-W`; no listening forward shared with other processes on this machine.
use crate::{AgentError, Gateway, attach, connection::loopback_authority};
use std::io;
use std::net::{Shutdown, TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

pub(crate) struct Tunnel(Child);
impl Drop for Tunnel {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn valid_host(alias: &str) -> bool {
    alias
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphanumeric)
        && alias.len() <= 255
        && alias
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

fn ssh() -> Command {
    let mut cmd = Command::new("ssh");
    cmd.args([
        "-T",
        "-oBatchMode=yes",
        "-oStrictHostKeyChecking=yes",
        "-oUpdateHostKeys=no",
        "-oForwardAgent=no",
        "-oForwardX11=no",
        "-oClearAllForwardings=yes",
        "-oControlPath=none",
        "-oConnectTimeout=10",
        "-oServerAliveInterval=15",
        "-oServerAliveCountMax=2",
    ])
    .stderr(Stdio::null());
    cmd
}

fn transport(e: io::Error) -> AgentError {
    AgentError::Transport(format!("SSH: {e}"))
}

// OpenSSH uses 255 for both network outages and trust failures. Retry only
// known transport diagnostics; never surface raw stderr from a remote host.
fn discovery_error(alias: &str, status: Option<i32>, stderr: &[u8]) -> AgentError {
    let diagnostic = String::from_utf8_lossy(stderr);
    if status == Some(255)
        && let Some(line) = diagnostic.lines().last()
        && (line.starts_with("ssh: connect to host ")
            || line.starts_with("ssh: Could not resolve hostname "))
        && let Some((_, reason)) = line.rsplit_once(": ")
        && matches!(
            reason,
            "Connection refused"
                | "Connection timed out"
                | "Network is unreachable"
                | "No route to host"
                | "Temporary failure in name resolution"
        )
    {
        return AgentError::Transport(format!("SSH to {alias}: {reason}"));
    }
    AgentError::Endpoint(format!(
        "SSH to {alias} failed. Check known hosts, key authentication and remote Hermes."
    ))
}

fn relay(mut source: impl io::Read, mut sink: impl io::Write) -> io::Result<()> {
    let mut buffer = [0; 16384];
    loop {
        let count = source.read(&mut buffer)?;
        if count == 0 {
            return Ok(());
        }
        sink.write_all(&buffer[..count])?;
        sink.flush()?;
    }
}

impl Gateway {
    /// A named, previously verified OpenSSH destination. No implicit local fallback.
    pub fn connect_ssh(alias: &str) -> Result<Self, AgentError> {
        if !valid_host(alias) {
            return Err(AgentError::Endpoint(
                "Use a single OpenSSH host alias".into(),
            ));
        }
        let output=ssh().args([alias, "if command -v hermes >/dev/null; then exec hermes gateway attach --start --json; else exec \"$HOME/.local/bin/hermes\" gateway attach --start --json; fi"])
            .env("LC_ALL", "C").stderr(Stdio::piped())
            .stdin(Stdio::null()).output().map_err(transport)?;
        if !output.status.success() {
            return Err(discovery_error(alias, output.status.code(), &output.stderr));
        }
        let mut attach = attach::parse(
            std::str::from_utf8(&output.stdout)
                .unwrap_or_default()
                .trim(),
        )?;
        let authority = loopback_authority(&attach.url)?;
        let (host, port) = authority
            .rsplit_once(':')
            .ok_or_else(|| AgentError::Endpoint("SSH requires a port".into()))?;
        if !matches!(host, "localhost" | "127.0.0.1" | "[::1]")
            || !port.parse::<u16>().is_ok_and(|p| p != 0)
        {
            return Err(AgentError::Endpoint(
                "Invalid remote loopback endpoint".into(),
            ));
        }
        attach.endpoint.profile_id = format!("ssh://{alias}/{}", attach.endpoint.profile_id);
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).map_err(transport)?;
        let client =
            TcpStream::connect(listener.local_addr().map_err(transport)?).map_err(transport)?;
        let (mut bridge, peer) = listener.accept().map_err(transport)?;
        if peer != client.local_addr().map_err(transport)? {
            return Err(AgentError::Endpoint(
                "Unexpected local SSH bridge peer".into(),
            ));
        }
        drop(listener);
        let mut reader = bridge.try_clone().map_err(transport)?;
        let mut tunnel = Tunnel(
            ssh()
                .args(["-W", &authority, alias])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .map_err(transport)?,
        );
        let mut input = tunnel.0.stdin.take().expect("piped SSH input");
        let mut output = tunnel.0.stdout.take().expect("piped SSH output");
        std::thread::spawn(move || {
            let _ = relay(&mut reader, &mut input);
        });
        std::thread::spawn(move || {
            let _ = relay(&mut output, &mut bridge);
            let _ = bridge.shutdown(Shutdown::Both);
        });
        client
            .set_read_timeout(Some(Duration::from_secs(20)))
            .map_err(transport)?;
        Self::open_forwarded(attach, client, tunnel)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_network_failures_retry_and_diagnostics_stay_private() {
        let failure = |line: &str| super::discovery_error("lab", Some(255), line.as_bytes());
        let refused = "ssh: connect to host private port 22: Connection refused\r\n";
        assert_eq!(failure(refused).code(), "transport");
        assert!(!failure(refused).to_string().contains("private"));
        assert_eq!(
            super::discovery_error("lab", Some(1), refused.as_bytes()).code(),
            "endpoint_rejected"
        );
        for line in [
            "Host key verification failed.",
            "Permission denied (publickey).",
            "remote: Connection refused",
        ] {
            assert_eq!(failure(line).code(), "endpoint_rejected");
        }
    }

    #[test]
    fn only_a_single_alias_is_accepted() {
        assert!(super::valid_host("solver-01.lab"));
        for invalid in [
            "",
            "-Fconfig",
            "foo -v",
            "user@server",
            "host:22",
            "a/b",
            "a\nb",
        ] {
            assert!(!super::valid_host(invalid));
        }
    }
}
