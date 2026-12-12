//! Dispatch behavior: idempotency, conflict, stale writes, handshake.

use studio_project::id::ProjectId;
use studio_service::dispatch::{Command, Service};

fn cmd(id: &str, op: &str, project: Option<ProjectId>, args: serde_json::Value) -> Command {
    Command {
        v: 1,
        id: id.into(),
        project,
        expected_revision: None,
        op: op.into(),
        args,
        actor: "ui".into(),
    }
}

#[test]
fn handshake_and_unknown_ops() {
    let dir = std::env::temp_dir().join(format!("studio-dispatch-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let mut service = Service::open(&dir).unwrap();
    let out = service.dispatch(&cmd("k1", "service.handshake", None, serde_json::json!({})));
    assert_eq!(out["ok"], true);
    let out = service.dispatch(&cmd("k2", "nope", None, serde_json::json!({})));
    assert_eq!(out["code"], "unknown_op");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn reads_answer_current_state_not_a_stored_receipt() {
    let dir = std::env::temp_dir().join(format!("studio-dispatch-reads-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let mut service = Service::open(&dir).unwrap();
    let list = |service: &mut Service| {
        service.dispatch(&cmd("probe", "project.list", None, serde_json::json!({})))["projects"]
            .as_array()
            .unwrap()
            .len()
    };
    assert_eq!(list(&mut service), 0);
    let made = service.dispatch(&cmd(
        "make",
        "project.create",
        None,
        serde_json::json!({ "name": "dispatch", "data_dir": dir.join("p") }),
    ));
    assert_eq!(made["ok"], true);
    assert_eq!(list(&mut service), 1);
    let build = service.dispatch(&cmd(
        "probe",
        "service.handshake",
        None,
        serde_json::json!({}),
    ));
    assert_eq!(build["build"], studio_service::server::BUILD);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn same_key_same_body_replays_receipt_changed_body_conflicts() {
    let dir = std::env::temp_dir().join(format!("studio-dispatch-idem-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let mut service = Service::open(&dir).unwrap();
    let first = service.dispatch(&cmd(
        "req-42",
        "project.create",
        None,
        serde_json::json!({ "name": "dispatch", "data_dir": dir.join("p1") }),
    ));
    assert_eq!(first["ok"], true);
    let second = service.dispatch(&cmd(
        "req-42",
        "project.create",
        None,
        serde_json::json!({ "name": "dispatch", "data_dir": dir.join("p1") }),
    ));
    assert_eq!(
        second, first,
        "identical command replays the original receipt"
    );
    let third = service.dispatch(&cmd(
        "req-42",
        "project.create",
        None,
        serde_json::json!({ "name": "dispatch", "data_dir": dir.join("other") }),
    ));
    assert_eq!(third["code"], "conflict");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn revision_commit_rejects_stale_expected_revision() {
    let dir = std::env::temp_dir().join(format!("studio-dispatch-rev-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let mut service = Service::open(&dir).unwrap();
    let created = service.dispatch(&cmd(
        "c1",
        "project.create",
        None,
        serde_json::json!({ "name": "dispatch", "data_dir": dir.join("p") }),
    ));
    let project = ProjectId::parse(created["project"]["id"].as_str().unwrap()).unwrap();

    let mut first = cmd(
        "r1",
        "revision.commit",
        Some(project.clone()),
        serde_json::json!({ "parts": [ { "kind": "source", "bytes": "fn main() {}" } ] }),
    );
    let committed = service.dispatch(&first);
    assert_eq!(committed["ok"], true);
    let rev1 = committed["revision"]["id"].as_str().unwrap().to_owned();

    // Stale: expecting an unknown revision is rejected before any write.
    first.expected_revision = Some(studio_project::RevisionId::parse("rev-not-real").unwrap());
    first.id = "r2".into();
    let stale = service.dispatch(&first);
    assert_eq!(stale["code"], "stale");

    // Correct head expectation commits a child.
    first.id = "r3".into();
    first.expected_revision = studio_project::RevisionId::parse(&rev1);
    let child = service.dispatch(&first);
    assert_eq!(child["ok"], true);
    let parents: Vec<&str> = child["revision"]["parents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(parents, vec![rev1.as_str()]);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn actors_have_separate_receipts() {
    let dir = std::env::temp_dir().join(format!("studio-dispatch-actor-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let mut service = Service::open(&dir).unwrap();
    let mut ui = cmd("req-1", "service.handshake", None, serde_json::json!({}));
    ui.actor = "ui".into();
    let mut agent = ui.clone();
    agent.actor = "agent".into();
    assert_eq!(service.dispatch(&ui)["ok"], true);
    assert_eq!(
        service.dispatch(&agent)["ok"],
        true,
        "a different actor with the same key is not a replay"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn artifacts_are_content_addressed_and_refuse_unknown_digests() {
    let dir = std::env::temp_dir().join(format!("studio-dispatch-art-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let mut service = Service::open(&dir).unwrap();
    let put = service.dispatch(&cmd(
        "a1",
        "artifact.put",
        None,
        serde_json::json!({ "bytes": "evidence payload" }),
    ));
    assert_eq!(put["ok"], true);
    let sha = put["sha256"].as_str().unwrap().to_owned();
    let get = service.dispatch(&cmd(
        "a2",
        "artifact.get",
        None,
        serde_json::json!({ "sha256": sha }),
    ));
    assert_eq!(get["bytes"], "evidence payload");
    let missing = service.dispatch(&cmd(
        "a3",
        "artifact.get",
        None,
        serde_json::json!({ "sha256": "0".repeat(64) }),
    ));
    assert_eq!(missing["code"], "not_found");
    std::fs::remove_dir_all(&dir).ok();
}
