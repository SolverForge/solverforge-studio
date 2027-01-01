//! Probe the packaged Pi using the same private RPC client as desktop.
use serde_json::json;
use std::io;
use studio_agent::pi::{Session, executable};

/// No provider, user profile or persistent conversation is required. Never
/// expose the raw RPC result: it includes paths and private session details.
pub fn check() -> io::Result<()> {
    let binary = executable().map_err(io::Error::other)?;
    let data = tempfile::tempdir()?;
    let project = data.path().join("project");
    std::fs::create_dir(&project)?;
    let mut session = Session::open(&binary, data.path(), &project, "studio-web-check")
        .map_err(io::Error::other)?;
    let commands = session
        .call(json!({"type":"get_commands"}))
        .map_err(io::Error::other)?;
    if !commands["commands"].as_array().is_some_and(|items| {
        items
            .iter()
            .any(|item| item["name"] == "skill:solverforge-modeling")
    }) {
        return Err(io::Error::other(
            "Pi did not load the bundled modeling skill",
        ));
    }
    // Only the offline image check runs this fixed command. The catalog can
    // exceed Pi's terminal output limit, so parse the file in our private cwd.
    let result = session
        .call(json!({
            "type": "bash",
            "command": "cargo -V && rustc -V && solverforge --version && /usr/local/bin/studio-service --data-dir /tmp/studio-probe catalog > tools.json",
            "excludeFromContext": true
        }))
        .map_err(io::Error::other)?;
    if result["exitCode"] != 0 || result["cancelled"] != false {
        return Err(io::Error::other(
            "Pi could not run the bundled Studio tools",
        ));
    }
    let catalog: serde_json::Value =
        serde_json::from_slice(&std::fs::read(project.join("tools.json"))?)?;
    for name in [
        "project_open_folder",
        "check_inspect",
        "check_preview",
        "solve",
    ] {
        if !catalog["tools"]
            .as_array()
            .is_some_and(|tools| tools.iter().any(|tool| tool["name"] == name))
        {
            return Err(io::Error::other(format!("Missing Studio tool: {name}")));
        }
    }
    println!(
        "PASS: Pi verified session identity, loaded solverforge-modeling and ran both packaged CLIs"
    );
    Ok(())
}
