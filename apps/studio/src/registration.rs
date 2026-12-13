//! Local Hermes registration is a separate consent step from sharing a dataset.
//! Use the CLI, never edit a profile in place or accept a command from QML.
use serde_json::{Value, json};
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use studio_agent::attach::locate_hermes;
use studio_service::client;

pub fn register(data: &Path, project: &str, args: &Value) -> io::Result<Value> {
    let current = client::request(data, "grant.current", Some(project), json!({}))?;
    let Some(grant) = current["grant"]["id"]
        .as_str()
        .filter(|id| args["grant"] == *id && args["confirmed"] == true)
    else {
        return Ok(json!({"ok":false,"error":"Confirm the current grant first."}));
    };
    let hermes = locate_hermes(None).ok_or_else(|| io::Error::other("Hermes CLI not found"))?;
    let exe = std::env::current_exe()?
        .with_file_name(format!("studio-service{}", std::env::consts::EXE_SUFFIX));
    let name = format!("studio-{}", &grant[4..16]);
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
    let mut add = command()
        .args(["add", &name, "--command"])
        .arg(&exe)
        .args(["--args", "--data-dir"])
        .arg(data)
        .args(["--mcp", project, grant])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()?;
    // The CLI defaults to enabling discovered tools and refusing overwrite.
    if let Some(mut input) = add.stdin.take() {
        let _ = input.write_all(b"\n");
    }
    let status = add.wait()?;
    let get = command()
        .args(["get", &name, "--json"])
        .stdin(Stdio::null())
        .output()?;
    let saved: Value = serde_json::from_slice(&get.stdout).unwrap_or_default();
    if !status.success()
        || !get.status.success()
        || saved["enabled"] != true
        || saved["command"] != json!(exe)
        || saved["args"] != json!(["--data-dir", data, "--mcp", project, grant])
    {
        return Ok(
            json!({"ok":false,"error":"Hermes registration could not be verified. Check the local profile’s MCP settings."}),
        );
    }
    Ok(json!({"ok":true,"server":name}))
}
