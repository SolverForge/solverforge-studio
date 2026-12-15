//! Reflect the project tool connection owned by the local Hermes profile.
//! Use the CLI, never edit a profile in place or accept a command from QML.
use serde_json::{Value, json};
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use studio_agent::attach::locate_hermes;
pub fn tools(data: &Path, project: &str, op: &str) -> io::Result<Value> {
    let context =
        studio_service::client::request(data, "project.context", Some(project), json!({}))?;
    if context["ok"] != true {
        return Ok(context);
    }
    let Some(key) = project.strip_prefix("prj-").and_then(|id| id.get(..12)) else {
        return Err(io::Error::other("Select a Studio project first"));
    };
    let hermes = locate_hermes(None).ok_or_else(|| io::Error::other("Hermes CLI not found"))?;
    let exe = std::env::current_exe()?
        .with_file_name(format!("studio-service{}", std::env::consts::EXE_SUFFIX));
    let name = format!("studio-{key}");
    let command = || {
        let mut cmd = Command::new(&hermes);
        cmd.env_clear();
        for key in [
            "PATH",
            "HOME",
            "USER",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "SystemRoot",
            "WINDIR",
            "TEMP",
            "TMP",
            "TMPDIR",
            "LANG",
            "HERMES_HOME",
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_RUNTIME_DIR",
        ] {
            if let Some(value) = std::env::var_os(key) {
                cmd.env(key, value);
            }
        }
        cmd.arg("mcp").stderr(Stdio::null());
        cmd
    };
    let read = || -> io::Result<Option<bool>> {
        let get = command()
            .args(["get", &name, "--json"])
            .stdin(Stdio::null())
            .output()?;
        if !get.status.success() {
            if [&get.stdout, &get.stderr]
                .iter()
                .any(|s| String::from_utf8_lossy(s).contains("not found in config"))
            {
                return Ok(None);
            }
            return Err(io::Error::other(
                "Cannot read the local Hermes tool connection",
            ));
        }
        let saved: Value = serde_json::from_slice(&get.stdout)?;
        if saved["command"] != json!(exe)
            || saved["args"] != json!(["--data-dir", data, "--mcp", project])
        {
            return Err(io::Error::other(
                "This Hermes connection points to a different Studio installation. Check it in Hermes.",
            ));
        }
        saved["enabled"]
            .as_bool()
            .map(Some)
            .ok_or_else(|| io::Error::other("Hermes did not report the connection state"))
    };
    let current = read()?;
    if op == "hermes.tools" {
        return Ok(json!({"ok":true,"enabled":current,"server":name}));
    }
    let status = match (op, current) {
        ("hermes.connect", None) => {
            let mut add = command()
                .args(["add", &name, "--command"])
                .arg(&exe)
                .args(["--args", "--data-dir"])
                .arg(data)
                .args(["--mcp", project])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()?;
            // The CLI defaults to enabling discovered tools and refusing overwrite.
            if let Some(mut input) = add.stdin.take() {
                let _ = input.write_all(b"\n");
            }
            add.wait()?
        }
        ("hermes.enable" | "hermes.disable", Some(_)) => command()
            .args([
                if op == "hermes.enable" {
                    "enable"
                } else {
                    "disable"
                },
                &name,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .status()?,
        _ => {
            return Err(io::Error::other(
                "The Hermes connection changed. Refresh its status.",
            ));
        }
    };
    let enabled = read()?;
    if !status.success() || enabled != Some(op != "hermes.disable") {
        return Err(io::Error::other(
            "Hermes did not confirm the change. Refresh the connection.",
        ));
    }
    Ok(json!({"ok":true,"server":name,"enabled":enabled}))
}
