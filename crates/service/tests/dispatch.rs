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
fn rename_survives_reopen_without_moving_the_folder() {
    let dir = std::env::temp_dir().join(format!(
        "studio-rename-{}",
        studio_project::RequestId::generate()
    ));
    let mut service = Service::open(&dir).unwrap();
    let open = |id| {
        cmd(
            id,
            "project.open",
            None,
            serde_json::json!({"path":dir,"files":{}}),
        )
    };
    let first = service.dispatch(&open("first"));
    let id = &first["project"]["id"];
    assert!(id.is_string());
    let rename = cmd(
        "rename",
        "project.rename",
        None,
        serde_json::json!({"id":id,"name":" Packing "}),
    );
    assert_eq!(service.dispatch(&rename)["ok"], true);
    drop(service);
    let mut service = Service::open(&dir).unwrap();
    let next = service.dispatch(&open("again"));
    assert_eq!(&next["project"]["id"], id);
    assert_eq!(next["project"]["name"], "Packing");
    assert_eq!(next["project"]["path"], serde_json::json!(dir));
    drop(service);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn handshake_and_unknown_ops() {
    let dir = std::env::temp_dir().join(format!("studio-check-{}", std::process::id()));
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
    let dir = std::env::temp_dir().join(format!("studio-check-reads-{}", std::process::id()));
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
    let dir = std::env::temp_dir().join(format!("studio-check-idem-{}", std::process::id()));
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
    let dir = std::env::temp_dir().join(format!("studio-check-rev-{}", std::process::id()));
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
fn receipt_survives_restart_and_a_change_of_client() {
    let dir = std::env::temp_dir().join(studio_project::RequestId::generate().as_str());
    let mut service = Service::open(&dir).unwrap();
    let folder = dir.join("projects/workspace");
    std::fs::create_dir_all(&folder).unwrap();
    let ui = cmd(
        "req-1",
        "project.open_folder",
        None,
        serde_json::json!({"path":folder}),
    );
    let receipt = service.dispatch(&ui);
    assert_eq!(receipt["ok"], true, "{receipt}");
    drop(service);
    let mut service = Service::open(&dir).unwrap();
    let mut agent = ui;
    agent.actor = "cli".into();
    std::fs::write(folder.join("new.txt"), "not part of the original snapshot").unwrap();
    assert_eq!(service.dispatch(&agent), receipt);
    agent.args["path"] = serde_json::json!(dir);
    assert_eq!(service.dispatch(&agent)["code"], "conflict");
    drop(service);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn artifacts_are_content_addressed_and_refuse_unknown_digests() {
    let dir = std::env::temp_dir().join(format!("studio-check-art-{}", std::process::id()));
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
    let index = service.dispatch(&cmd(
        "index",
        "artifact.list",
        None,
        serde_json::json!({"query":sha}),
    ));
    assert_eq!(index["artifacts"][0]["sha256"], sha);
    assert_eq!(index["artifacts"][0]["size"], "evidence payload".len());
    let get = service.dispatch(&cmd(
        "a2",
        "artifact.get",
        None,
        serde_json::json!({ "sha256": sha }),
    ));
    assert_eq!(get["bytes"], "evidence payload");
    let preview = |digest: &str| {
        cmd(
            "preview",
            "artifact.get",
            None,
            serde_json::json!({"sha256": digest, "preview": true}),
        )
    };
    let shown = service.dispatch(&preview(&sha));
    assert_eq!(shown["preview"], "evidence payload");
    assert_eq!(shown["truncated"], false);
    let large = service.dispatch(&cmd(
        "big",
        "artifact.put",
        None,
        serde_json::json!({"bytes": "a".repeat(40000)}),
    ));
    let excerpt = service.dispatch(&preview(large["sha256"].as_str().unwrap()));
    assert_eq!(excerpt["truncated"], true);
    assert_eq!(excerpt["preview"].as_str().unwrap().len(), 32768);
    assert_eq!(excerpt["size"], 40000);
    let missing = service.dispatch(&cmd(
        "a3",
        "artifact.get",
        None,
        serde_json::json!({ "sha256": "0".repeat(64) }),
    ));
    assert_eq!(missing["code"], "not_found");
    std::fs::remove_dir_all(&dir).ok();
}
#[test]
fn switching_profiles_keeps_identical_gateway_session_ids_separate() {
    use serde_json::json;
    let dir = std::env::temp_dir().join(format!("studio-profile-switch-{}", std::process::id()));
    let mut service = Service::open(&dir).unwrap();
    let mut requests = Vec::new();
    let profiles = ["/profiles/one", "/profiles/two"];
    for profile in profiles {
        let reservation = service.dispatch(&cmd(
            &format!("reserve-{profile}"),
            "conversation.reserve",
            None,
            json!({"gateway_profile":profile}),
        ));
        let request = reservation["conversation"]["request_id"].clone();
        assert!(request.is_string());
        for action in ["conversation.bind", "conversation.title"] {
            let result = service.dispatch(&cmd(
                &format!("{action}-{profile}"), action, None,
                json!({"gateway_profile":profile,"request_id":request,"session_id":"local-1","title":profile}),
            ));
            assert_eq!(result["ok"], true, "{result}");
        }
        requests.push(request);
    }
    assert_ne!(requests[0], requests[1]);
    drop(service);
    let mut service = Service::open(&dir).unwrap();
    for i in [0, 1, 0] {
        let current = service.dispatch(&cmd(
            "latest",
            "conversation.current",
            None,
            json!({"gateway_profile":profiles[i]}),
        ));
        assert_eq!(current["conversation"]["request_id"], requests[i]);
        for action in [
            "conversation.current",
            "conversation.title",
            "conversation.bind",
        ] {
            let wrong = service.dispatch(&cmd(&format!("wrong-{action}-{i}"), action, None,
                json!({"gateway_profile":profiles[i],"request_id":requests[1-i],"session_id":"local-1","title":"wrong"})));
            assert_eq!(wrong["code"], "not_found", "{wrong}");
        }
    }
    let history = service.dispatch(&cmd("list", "conversation.list", None, json!({})));
    let rows = history["sessions"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    for row in rows {
        assert_eq!(row["title"], row["profile"]);
    }
    drop(service);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conversation_owners_are_disjoint() {
    use serde_json::json;
    let dir = std::env::temp_dir().join(format!(
        "studio-owners-{}",
        studio_project::RequestId::generate()
    ));
    let mut service = Service::open(&dir).unwrap();
    for harness in ["hermes", "pi"] {
        let owner = json!({"gateway_profile":"local","harness":harness});
        let reserved = service.dispatch(&cmd(harness, "conversation.reserve", None, owner.clone()));
        let mut args = owner;
        args["request_id"] = reserved["conversation"]["request_id"].clone();
        args["session_id"] = json!("identical");
        assert_eq!(
            service.dispatch(&cmd(
                &format!("bind-{harness}"),
                "conversation.bind",
                None,
                args.clone()
            ))["ok"],
            true
        );
        args["model"] = json!(harness);
        assert_eq!(
            service.dispatch(&cmd(
                &format!("model-{harness}"),
                "conversation.model",
                None,
                args.clone()
            ))["ok"],
            true
        );
        args["harness"] = json!(if harness == "pi" { "hermes" } else { "pi" });
        assert_eq!(
            service.dispatch(&cmd("lookup", "conversation.current", None, args))["code"],
            "not_found"
        );
    }
    drop(service);
    let mut service = Service::open(&dir).unwrap();
    let list = service.dispatch(&cmd("list", "conversation.list", None, json!({})));
    assert_eq!(list["sessions"].as_array().unwrap().len(), 2);
    for row in list["sessions"].as_array().unwrap() {
        assert_eq!(row["model"], row["harness"]);
    }
    drop(service);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conversations_reserve_bind_and_resume() {
    let dir = std::env::temp_dir().join(format!("studio-check-conv-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let mut service = Service::open(&dir).unwrap();
    let folder = dir.join("dispatch");
    std::fs::create_dir_all(&folder).unwrap();
    let opened = service.dispatch(&cmd(
        "open",
        "project.open",
        None,
        serde_json::json!({"path": folder, "files": {"load.lp": "Minimize\n x\nEnd\n"}}),
    ));
    assert_eq!(opened["ok"], true, "{opened}");
    let project: ProjectId = serde_json::from_value(opened["project"]["id"].clone()).unwrap();
    let gw = serde_json::json!({"gateway_profile": "/home/u/.hermes"});
    let current = |service: &mut Service| {
        service.dispatch(&cmd(
            "q",
            "conversation.current",
            Some(project.clone()),
            gw.clone(),
        ))
    };
    assert!(current(&mut service)["conversation"].is_null());

    let reserved = service.dispatch(&cmd(
        "r1",
        "conversation.reserve",
        Some(project.clone()),
        gw.clone(),
    ));
    let retried = service.dispatch(&cmd(
        "r1",
        "conversation.reserve",
        Some(project.clone()),
        gw.clone(),
    ));
    assert_eq!(
        reserved, retried,
        "a retried reserve is the same reservation"
    );
    let request_id = reserved["conversation"]["request_id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        current(&mut service)["conversation"]["request_id"],
        request_id.as_str()
    );

    let bind = |service: &mut Service, key: &str, sid: &str| {
        service.dispatch(&cmd(
            key,
            "conversation.bind",
            Some(project.clone()),
            serde_json::json!({"gateway_profile": "/home/u/.hermes", "request_id": request_id, "session_id": sid}),
        ))
    };
    assert_eq!(bind(&mut service, "b1", "local-1")["ok"], true);
    assert_eq!(
        bind(&mut service, "b2", "local-1")["ok"],
        true,
        "rebinding the same session is fine"
    );
    assert_eq!(bind(&mut service, "b3", "local-2")["code"], "conflict");
    assert_eq!(
        current(&mut service)["conversation"]["session_id"],
        "local-1"
    );

    let other = service.dispatch(&cmd(
        "x",
        "conversation.current",
        Some(project.clone()),
        serde_json::json!({"gateway_profile": "/elsewhere"}),
    ));
    assert!(
        other["conversation"].is_null(),
        "profiles never share conversations"
    );
    let list = cmd("list", "conversation.list", None, serde_json::json!({}));
    assert_eq!(
        service.dispatch(&list)["sessions"][0]["session_id"],
        "local-1"
    );
    let loose = service.dispatch(&cmd("loose", "conversation.reserve", None, gw.clone()));
    let key = &loose["conversation"]["request_id"];
    assert_eq!(
        service.dispatch(&list)["sessions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let binding = serde_json::json!({"gateway_profile":gw["gateway_profile"],"request_id":key,"session_id":"local-2"});
    assert_eq!(
        service.dispatch(&cmd(
            "bind-loose",
            "conversation.bind",
            None,
            binding.clone()
        ))["ok"],
        true
    );
    drop(service);
    let mut service = Service::open(&dir).unwrap();
    let history = service.dispatch(&list);
    let sessions = history["sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 2);
    assert!(sessions[0]["project"].is_null());
    assert_eq!(sessions[0]["session_id"], "local-2");
    assert_eq!(sessions[1]["session_id"], "local-1");
    assert_eq!(
        service.dispatch(&cmd(
            "wrong",
            "conversation.current",
            Some(project.to_owned()),
            binding.clone()
        ))["code"],
        "not_found"
    );
    assert_eq!(
        service.dispatch(&cmd("exact", "conversation.current", None, binding.clone()))["conversation"]
            ["session_id"],
        "local-2"
    );
    let mut titled = binding;
    titled["title"] = serde_json::json!("Van check");
    assert_eq!(
        service.dispatch(&cmd("title", "conversation.title", None, titled.clone()))["ok"],
        true
    );
    assert_eq!(
        service.dispatch(&cmd(
            "title-wrong",
            "conversation.title",
            Some(project),
            titled
        ))["code"],
        "not_found"
    );
    assert_eq!(service.dispatch(&list)["sessions"][0]["title"], "Van check");
    let remote = serde_json::json!({"gateway_profile":"https://gateway.test:9119//home/u/.hermes"});
    for (key, profile, path) in [
        ("local-path", &gw, "/srv/load"),
        ("relative", &remote, "../load"),
    ] {
        let mut args = profile.clone();
        args["cwd"] = path.into();
        assert_eq!(
            service.dispatch(&cmd(key, "conversation.reserve", None, args))["code"],
            "invalid_argument"
        );
    }
    let mut reservation =
        service.dispatch(&cmd("remote", "conversation.reserve", None, remote.clone()));
    let mut selected = remote;
    selected["request_id"] = reservation["conversation"]["request_id"].take();

    drop(service);
    let mut service = Service::open(&dir).unwrap();
    let resumed = service.dispatch(&cmd(
        "pending",
        "conversation.current",
        None,
        selected.clone(),
    ));
    assert_eq!(
        resumed["conversation"]["request_id"],
        selected["request_id"]
    );
    assert!(resumed["conversation"]["session_id"].is_null());
    selected["session_id"] = serde_json::json!("remote-1");
    assert_eq!(
        service.dispatch(&cmd(
            "remote-bind",
            "conversation.bind",
            None,
            selected.clone()
        ))["ok"],
        true
    );
    selected["gateway_profile"] = gw["gateway_profile"].clone();
    assert_eq!(
        service.dispatch(&cmd("wrong-host", "conversation.current", None, selected))["code"],
        "not_found"
    );
    drop(service);
    let sessions = Service::open(&dir).unwrap().dispatch(&list);
    assert_eq!(
        sessions["sessions"][0]["address"],
        "https://gateway.test:9119"
    );
    assert_eq!(sessions["sessions"][1]["address"], "");
    std::fs::remove_dir_all(&dir).ok();
}
