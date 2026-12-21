//! Pi's login command owns credential storage. Never capture the entered key in output.
use super::{Error, directory, environment};
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use std::{
    io::{Read, Write},
    path::Path,
    sync::mpsc,
    thread,
    time::Duration,
};
use zeroize::Zeroizing;

fn failed(_: impl std::fmt::Display) -> Error {
    Error::Protocol("Pi sign-in failed. Check the provider and try again.".into())
}

pub fn configure(
    binary: &Path,
    data: &Path,
    provider: &str,
    key: String,
    logout: bool,
) -> Result<(), Error> {
    let key = Zeroizing::new(key);
    if provider.is_empty()
        || !provider.starts_with(|c: char| c.is_ascii_alphanumeric())
        || !provider
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || (!logout
            && (key.is_empty() || key.len() > 4096 || !key.bytes().all(|b| b.is_ascii_graphic())))
    {
        return Err(Error::Protocol("Enter a provider ID and API key.".into()));
    }
    let agent = directory(data)?;
    let pair = native_pty_system()
        .openpty(PtySize::default())
        .map_err(failed)?;
    let mut command = CommandBuilder::new(binary);
    command.env_clear();
    for (name, value) in environment() {
        command.env(name, value);
    }
    command.env("PI_OFFLINE", "1");
    command.cwd(&agent);
    command.arg("--agent-dir");
    command.arg(&agent);
    command.args(["auth", if logout { "logout" } else { "login" }, provider]);
    if !logout {
        command.arg("--api-key");
    }
    let mut output = pair.master.try_clone_reader().map_err(failed)?;
    let mut input = pair.master.take_writer().map_err(failed)?;
    let mut child = pair.slave.spawn_command(command).map_err(failed)?;
    drop(pair.slave);
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buffer = [0; 512];
        let mut prompt = Vec::new();
        let mut sent = logout;
        while let Ok(n) = output.read(&mut buffer) {
            if n == 0 {
                break;
            }
            if !sent {
                prompt.extend_from_slice(&buffer[..n]);
                if prompt.len() > 4096 {
                    break;
                }
                if prompt
                    .windows(8)
                    .any(|s| s.eq_ignore_ascii_case(b"api key:"))
                {
                    sent = true;
                    let _ = tx.send(());
                }
            }
        }
    });
    let result = (|| {
        if !logout {
            rx.recv_timeout(Duration::from_secs(8)).map_err(failed)?;
            input.write_all(key.as_bytes()).map_err(failed)?;
            input.write_all(b"\r").map_err(failed)?;
        }
        for _ in 0..200 {
            if let Some(status) = child.try_wait().map_err(failed)? {
                return if status.success() {
                    Ok(())
                } else {
                    Err(failed("exit"))
                };
            }
            thread::sleep(Duration::from_millis(50));
        }
        Err(failed("timeout"))
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result?;
    let check = std::process::Command::new(binary)
        .env_clear()
        .envs(environment())
        .env("PI_OFFLINE", "1")
        .current_dir(&agent)
        .arg("--agent-dir")
        .arg(&agent)
        .args([
            "auth",
            "check",
            "--provider",
            provider,
            "--json",
            "--no-refresh",
        ])
        .output()
        .map_err(failed)?;
    let verdict: serde_json::Value = serde_json::from_slice(&check.stdout).map_err(failed)?;
    if verdict["status"] != if logout { "not_ready" } else { "ready" } {
        return Err(failed("status"));
    }
    Ok(())
}
