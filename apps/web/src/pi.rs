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
    println!("PASS: Pi RPC verified session identity and loaded solverforge-modeling");
    Ok(())
}
