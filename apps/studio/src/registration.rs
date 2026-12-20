//! Reflect the single Studio connection owned by the local Hermes profile.
//! Use the CLI, never edit a profile in place or accept a command from QML.
use serde_json::{Value, json};
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use studio_agent::attach::locate_hermes;
pub fn tools(data: &Path, op: &str) -> io::Result<Value> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK
        .lock()
        .map_err(|_| io::Error::other("Restart Studio to refresh Hermes"))?;
    let hermes = locate_hermes(None).ok_or_else(|| io::Error::other("Hermes CLI not found"))?;
    let exe = std::env::current_exe()?
        .with_file_name(format!("studio-service{}", std::env::consts::EXE_SUFFIX));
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
    reconcile(data, &exe, op, command)
}

fn reconcile(
    data: &Path,
    exe: &Path,
    op: &str,
    command: impl Fn() -> Command,
) -> io::Result<Value> {
    let changed = || io::Error::other("Hermes did not confirm the connection. Refresh its status.");
    let read = |args: &[&str]| -> io::Result<Value> {
        let output = command()
            .args(args)
            .arg("--json")
            .stdin(Stdio::null())
            .output()?;
        if !output.status.success() {
            return Err(changed());
        }
        serde_json::from_slice(&output.stdout).map_err(|_| changed())
    };
    let list = || -> io::Result<Vec<String>> {
        let rows = read(&["list"])?;
        rows.as_array()
            .ok_or_else(changed)?
            .iter()
            .map(|row| row["name"].as_str().map(str::to_owned).ok_or_else(changed))
            .collect()
    };
    let get = |name: &str| read(&["get", name]);
    let current = || -> io::Result<bool> {
        let saved = get("studio")?;
        if saved["name"] != "studio"
            || saved["transport"] != "stdio"
            || saved["command"] != json!(exe)
            || saved["args"] != json!(["--data-dir", data, "--mcp"])
        {
            return Err(io::Error::other(
                "The studio server points elsewhere. Check it in Hermes.",
            ));
        }
        saved["enabled"].as_bool().ok_or_else(changed)
    };
    let write = |cmd: &mut Command, answer: &[u8]| -> io::Result<()> {
        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::null()).spawn()?;
        if let Some(mut input) = child.stdin.take() {
            let _ = input.write_all(answer);
        }
        if !child.wait()?.success() {
            return Err(changed());
        }
        Ok(())
    };
    let names = list()?;
    let mut enabled = names
        .iter()
        .any(|name| name == "studio")
        .then(current)
        .transpose()?;
    let mut legacy = Vec::new();
    let mut notice = "";
    for name in &names {
        let Some(key) = name.strip_prefix("studio-") else {
            continue;
        };
        if key.len() != 12 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let saved = get(name)?;
        let project = saved["args"][3].as_str().unwrap_or_default();
        if saved["name"] != *name
            || saved["transport"] != "stdio"
            || saved["command"] != json!(exe)
            || saved["args"] != json!(["--data-dir", data, "--mcp", project])
            || !project.strip_prefix("prj-").is_some_and(|id| {
                id.len() == 32 && id.starts_with(key) && id.bytes().all(|b| b.is_ascii_hexdigit())
            })
        {
            notice = "Other Studio installations’ connections were left unchanged.";
            continue;
        }
        legacy.push((name, saved));
    }
    // Adding a server enables every tool. Never silently broaden a Hermes policy.
    let restricted = legacy
        .iter()
        .any(|(_, saved)| saved["enabled"] != true || !saved["tools"].is_null());
    if restricted {
        notice = "Review disabled or filtered project connections in Hermes before migrating them.";
    }
    match (op, enabled) {
        ("hermes.tools", None) if legacy.is_empty() || restricted => (),
        ("hermes.connect" | "hermes.tools", None) if !restricted => {
            write(
                command()
                    .args(["add", "studio", "--command"])
                    .arg(exe)
                    .args(["--args", "--data-dir"])
                    .arg(data)
                    .arg("--mcp"),
                b"\n",
            )?;
            if !current()? {
                return Err(changed());
            }
            enabled = Some(true);
        }
        ("hermes.enable" | "hermes.disable", Some(_)) => {
            let target = op == "hermes.enable";
            write(
                command().args([if target { "enable" } else { "disable" }, "studio"]),
                b"",
            )?;
            if current()? != target {
                return Err(changed());
            }
            enabled = Some(target);
        }
        ("hermes.tools", Some(_)) => (),
        _ => return Err(changed()),
    }
    if !restricted && !legacy.is_empty() {
        for (name, saved) in &legacy {
            if Some(current()?) != enabled || get(name)? != *saved {
                return Err(changed());
            }
            write(command().args(["remove", name]), b"y\n")?;
        }
        let after = list()?;
        if legacy.iter().any(|(name, _)| after.contains(name)) || Some(current()?) != enabled {
            return Err(changed());
        }
    }
    Ok(
        json!({"ok":true,"server":"studio","enabled":enabled,"notice":notice,"restricted":restricted}),
    )
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires Hermes CLI and a built studio-service"]
fn old_per_project_servers_are_replaced_by_one() {
    use std::{fs, os::unix::fs::DirBuilderExt};
    let root = std::env::temp_dir().join(studio_project::RequestId::generate().as_str());
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let home = root.join(".hermes");
    fs::create_dir(&home).unwrap();
    let data = root.join("Studio data");
    fs::create_dir(&data).unwrap();
    let exe = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("studio-service");
    assert!(exe.is_file());
    let cli = || {
        let mut cmd =
            Command::new(std::env::var_os("HERMES_CLI").unwrap_or_else(|| "hermes".into()));
        cmd.env_clear()
            .env("HOME", &root)
            .env("HERMES_HOME", &home)
            .env("PATH", std::env::var_os("PATH").unwrap())
            .envs(
                std::env::var_os("HERMES_INSTALL_STATE_DIR")
                    .map(|dir| ("HERMES_INSTALL_STATE_DIR", dir)),
            )
            .envs(std::env::var_os("HERMES_TEST_SITE_PACKAGES").map(|dir| ("PYTHONPATH", dir)))
            .current_dir(&root);
        cmd
    };
    let path = cli().args(["config", "path"]).output().unwrap();
    let config = home.join("config.yaml");
    assert!(
        path.status.success()
            && String::from_utf8_lossy(&path.stdout).trim() == config.to_str().unwrap()
    );
    let old = |key: char, dir: &Path| json!({"command":exe,"args":["--data-dir",dir,"--mcp",format!("prj-{}",key.to_string().repeat(32))]});
    let mut servers = json!({"studio-aaaaaaaaaaaa":old('a', &data),"studio-bbbbbbbbbbbb":old('b', &data),"studio-cccccccccccc":old('c', &root)});
    let save =
        |entries: &Value| fs::write(&config, json!({"mcp_servers":entries}).to_string()).unwrap();
    let command = || {
        let mut cmd = cli();
        cmd.arg("mcp");
        cmd
    };
    let run = |op| reconcile(&data, &exe, op, command).unwrap();
    servers["studio-aaaaaaaaaaaa"]["enabled"] = json!(false);
    save(&servers);
    assert_eq!(run("hermes.tools")["restricted"], true);
    servers["studio-aaaaaaaaaaaa"]["enabled"] = json!(true);
    save(&servers);
    let migrated = run("hermes.tools");
    assert_eq!(migrated["enabled"], true);
    assert_ne!(migrated["notice"], "");
    assert_eq!(run("hermes.tools"), migrated);
    let rows: Value =
        serde_json::from_slice(&command().args(["list", "--json"]).output().unwrap().stdout)
            .unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 2);
    assert!(
        rows.as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == "studio-cccccccccccc")
    );
    let probe = command()
        .args(["get", "studio", "--json", "--probe"])
        .output()
        .unwrap();
    assert!(probe.status.success());
    let saved: Value = serde_json::from_slice(&probe.stdout).unwrap();
    assert!(
        saved["probe"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["name"] == "solverforge_studio_project_list")
    );
    assert_eq!(run("hermes.disable")["enabled"], false);
    assert_eq!(run("hermes.tools")["enabled"], false);
    assert_eq!(run("hermes.enable")["enabled"], true);
    fs::remove_dir_all(root).unwrap();
}
