//! Compare the two builds of the bundled sample, never project-supplied code.
use super::{FILES, write_kit};
use crate::{process::background, workbench::wait_for};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use studio_project::RequestId;

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn require(ok: bool, reason: &str) -> io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::Error::other(reason))
    }
}

fn invoke(
    dir: &Path,
    binary: &Path,
    args: &[&str],
    input: &Value,
    success: bool,
) -> io::Result<Value> {
    let output = dir.join("answer.json");
    let mut child = background(binary)
        .current_dir(dir)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(fs::File::create(&output)?)
        .spawn()?;
    let sent = writeln!(child.stdin.take().unwrap(), "{input}");
    let code = wait_for(&mut child, Duration::from_secs(20)).map_err(io::Error::other)?;
    sent?;
    require(
        code == if success { 0 } else { 1 },
        "Unexpected sample worker exit",
    )?;
    Ok(serde_json::from_slice(&fs::read(output)?)?)
}

fn binaries(dir: &Path, seeded: bool) -> io::Result<(PathBuf, PathBuf)> {
    if cfg!(feature = "container-worker") {
        let installed = std::env::current_exe()?.with_file_name("replay");
        require(
            fs::read(installed.join("SHA256SUMS"))? == fs::read(dir.join("SHA256SUMS"))?,
            "Sample build does not match the installed source kit",
        )?;
        return Ok((
            installed.join(if seeded { "seeded" } else { "corrected" }),
            installed.join("dispatch-check"),
        ));
    }
    let mut cargo = background("cargo");
    cargo
        .current_dir(dir)
        .args([
            "build",
            "--locked",
            "--workspace",
            "--bins",
            "--jobs",
            "2",
            "--target-dir",
            "target",
        ])
        .stdin(Stdio::null())
        .stderr(fs::File::create(dir.join("build.log"))?);
    if seeded {
        cargo.args(["--features", "dispatch/seed-capacity-fault"]);
    }
    let mut build = cargo
        .spawn()
        .map_err(|e| io::Error::other(format!("Cannot start Cargo: {e}")))?;
    if wait_for(&mut build, Duration::from_secs(600)).map_err(io::Error::other)? != 0 {
        let log = fs::read_to_string(dir.join("build.log"))?;
        return Err(io::Error::other(
            log.lines()
                .find(|line| line.starts_with("error"))
                .unwrap_or("Sample build failed"),
        ));
    }
    let exe = |name: &str| {
        dir.join("target/debug")
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
    };
    Ok((exe("dispatch-service"), exe("dispatch-check")))
}
fn measure(dir: &Path, seeded: bool, items: &Value) -> io::Result<Value> {
    let (model, judge) = binaries(dir, seeded)?;
    let call = |op: Value| -> io::Result<Value> {
        let reply = invoke(
            dir,
            &model,
            &[],
            &json!({"version":1,"id":"sample","operation":op}),
            true,
        )?;
        require(
            reply["id"] == "sample" && reply["version"] == 1 && reply["result"].is_object(),
            "Sample optimizer did not return a result",
        )?;
        Ok(reply["result"].clone())
    };
    let replay = call(json!({"op":"replay","assignments":items}))?;
    require(replay["seeded"] == seeded, "Wrong model build")?;
    let mut report = json!({"replay":replay["score"]});
    for (name, pinned) in [("benchmark", true), ("free", false)] {
        let plan = call(json!({"op":"solve","pin_c101":pinned}))?["plan"].take();
        let valid = pinned || !seeded;
        let flags: &[&str] = if pinned { &["--pin-c101"] } else { &[] };
        let check = invoke(dir, &judge, flags, &plan, valid)?;
        require(
            check["valid"] == valid
                && check["report"]["verdict"] == if valid { "pass" } else { "fail" },
            "Independent capacity check disagreed",
        )?;
        if !valid {
            require(
                check["request"]["assignments"] == *items && plan["score"] == replay["score"],
                "Search did not reproduce the saved failure",
            )?;
        }
        report[name] = json!({"score":plan["score"],"check":check});
    }
    Ok(report)
}

/// Run on a background thread after check.current has verified the saved parent.
pub fn compare(current: &Value) -> io::Result<Value> {
    require(
        current["sample"] == true && current["regression"].is_string(),
        "Save the sample regression first",
    )?;
    let dossier = &current["dossier"];
    let decisions = dossier["parent"]["report"]["mapping"]["decisions"]
        .as_array()
        .ok_or_else(|| io::Error::other("Missing saved assignments"))?;
    let items = Value::Array(
        decisions
            .iter()
            .map(|d| json!({"id":d["id"],"value":d["decoded"]}))
            .collect(),
    );
    let root = std::env::temp_dir().join(format!("studio-sample-{}", RequestId::generate()));
    fs::create_dir(&root)?;
    let scratch = Scratch(root);
    let dir = scratch.0.join("kit");
    write_kit(&dir, FILES)?;
    let manifest = fs::read(dir.join("SHA256SUMS"))?;
    let before = measure(&dir, true, &items)?;
    let after = measure(&dir, false, &items)?;
    for &(path, bytes) in FILES {
        require(
            fs::read(dir.join(path))? == bytes,
            "Sample sources changed during replay",
        )?;
    }
    let objective = dossier["original"]["objective"].as_f64();
    require(
        objective.is_some()
            && [&before["benchmark"], &after["benchmark"], &after["free"]]
                .iter()
                .all(|r| r["check"]["minutes"].as_f64() == objective)
            && before["replay"]["hard"] == 0
            && after["replay"]["hard"].as_i64().is_some_and(|h| h < 0)
            && before["replay"]["soft"] == after["replay"]["soft"],
        "The correction did not preserve the optimum and reject the overload",
    )?;
    Ok(
        json!({"regression":current["regression"],"revision":current["revision"],"kit":format!("{:x}",Sha256::digest(manifest)),"before":before,"after":after}),
    )
}
