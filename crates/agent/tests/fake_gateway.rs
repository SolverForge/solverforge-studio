//! The desktop's wire behavior against the scripted fake gateway: prompts,
//! controls and answers all name the execution Studio actually displayed,
//! and a refused Stop stays a refusal.

use std::net::TcpListener;
use std::sync::Arc;
use std::time::Duration;
use studio_agent::fake::{Script, attach_verdict};
use studio_agent::{Attach, Endpoint, Fences, Gateway};

fn setup(script: Arc<Script>) -> (Gateway, String) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || studio_agent::fake::serve(listener, script));
    let verdict: serde_json::Value = serde_json::from_str(&attach_verdict(port, "same")).unwrap();
    let attach = Attach {
        url: verdict["url"].as_str().unwrap().to_owned(),
        protocol: verdict["protocol"].as_str().unwrap().to_owned(),
        endpoint: serde_json::from_value::<Endpoint>(verdict["endpoint"].clone()).unwrap(),
        stale_owner: false,
        ticket: studio_agent::Ticket::new("fake-ticket".to_owned()),
    };
    let mut gateway = Gateway::open_direct(attach).expect("dial the fake gateway");
    let sid = gateway
        .create_session("studio-fake-test", None)
        .expect("create")["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    (gateway, sid)
}

#[test]
fn a_gateway_returning_its_default_session_cannot_replace_the_selected_one() {
    let (mut gateway, sid) = setup(Arc::new(Script::new()));
    // Unknown sessions on the scripted owner fall back to its root snapshot.
    for method in ["session.resume", "session.info"] {
        let reply = gateway.call(method, serde_json::json!({"session_id":"missing"}));
        assert!(
            matches!(reply, Err(studio_agent::AgentError::Protocol(_))),
            "{method}"
        );
    }
    assert!(gateway.resume("missing").is_err());
    assert_eq!(gateway.resume(&sid).unwrap()["session_id"], sid);
}

#[test]
fn controls_name_the_running_turn_across_receipt_and_frames() {
    let script = Arc::new(Script::new());
    let (mut gateway, sid) = setup(script.clone());

    let snapshot = gateway.resume(&sid).unwrap();
    let mut fences = Fences::new("studio-fake-test");
    fences.snapshot(&sid, &snapshot);

    // A prompt starts the turn; its receipt names the generation before any
    // stamped frame arrives, and a Stop typed at once still targets it.
    let receipt = gateway
        .submit(&sid, "studio-fake-1", "check the vans", &[])
        .unwrap();
    fences.adopt_receipt(&receipt);
    assert_eq!(receipt["status"], "started");
    assert_eq!(
        fences.interrupt(&sid).unwrap(),
        serde_json::json!({
            "session_id": sid,
            "execution_generation": receipt["execution_generation"],
            "hold_queue": true,
        })
    );

    // The turn's own stamped frames take over and move the fence forward;
    // same epoch, so only the generation moves, never the owner claim.
    script.turn(Duration::ZERO);
    loop {
        let event = gateway
            .next_event(Duration::from_secs(2))
            .unwrap()
            .expect("queued event");
        assert_eq!(
            fences.admit(&event),
            studio_agent::Admission::Apply {
                newer_execution: false
            },
            "{} should admit",
            event.kind
        );
        if event.kind == "message.complete" {
            break;
        }
    }
    assert_eq!(
        fences.generation().unwrap(),
        receipt["execution_generation"].as_i64().unwrap() + 1
    );

    // A correction now names the latest generation the client displayed.
    let params = fences.correction(&sid, "prefer Van 2").unwrap();
    gateway.call("session.redirect", params.clone()).unwrap();
    let calls = script.calls();
    let redirected = calls.iter().find(|(m, _)| m == "session.redirect").unwrap();
    assert_eq!(
        redirected.1["execution_generation"],
        fences.generation().unwrap()
    );
    assert_eq!(redirected.1["text"], "prefer Van 2");
}

#[test]
fn a_refused_stop_and_a_dead_control_stay_refusals() {
    let script = Arc::new(Script::new());
    script.refuse_interrupts();
    let (mut gateway, sid) = setup(script.clone());
    let snapshot = gateway.resume(&sid).unwrap();
    let mut fences = Fences::new("studio-fake-test");
    fences.snapshot(&sid, &snapshot);

    let stopped = fences
        .interrupt(&sid)
        .and_then(|params| gateway.call("session.interrupt", params));
    let err = stopped.expect_err("refused");
    assert!(err.to_string().contains("that turn already ended"));

    // An owner without a method refuses it as -32601; the caller decides.
    let err = gateway
        .call("session.mutate", serde_json::json!({"x": 1}))
        .is_ok();
    assert!(err, "session.mutate exists on the fake owner");

    let missing = gateway.call("plugin.rpc", serde_json::json!({}));
    let Err(err) = missing else {
        panic!("unknown methods must be refused");
    };
    assert_eq!(err.code(), "rpc_error");
}

#[test]
fn a_late_denial_cannot_answer_the_next_approval_or_claim_success() {
    let script = Arc::new(Script::new());
    script.competing_approvals();
    let (mut client, sid) = setup(script.clone());
    let mut fences = Fences::new("viewer");
    let original = fences.snapshot(&sid, &client.resume(&sid).unwrap());
    let first = &original[0];
    let stale = client.respond(&fences, &sid, first, "deny").unwrap_err();
    assert!(stale.to_string().contains("already resolved"));
    let remaining = fences.snapshot(&sid, &client.resume(&sid).unwrap());
    assert_eq!(remaining, original[1..]);
    assert!(client.respond(&fences, &sid, first, "once").is_err());
    assert!(
        client
            .respond(&fences, &sid, &remaining[0], "always")
            .is_err()
    );
    client
        .respond(&fences, &sid, &remaining[0], "deny")
        .unwrap();
    assert_eq!(
        client.resume(&sid).unwrap()["prompts"],
        serde_json::json!([])
    );
    let replies: Vec<_> = script
        .calls()
        .into_iter()
        .filter(|(method, _)| method == "approval.respond")
        .map(|(_, params)| (params["prompt_id"].clone(), params["choice"].clone()))
        .collect();
    assert_eq!(
        serde_json::json!(replies),
        serde_json::json!([["p1", "deny"], ["p2", "deny"]])
    );
}

#[test]
fn lost_queue_reply_is_identifiable_after_reconnect_without_resubmitting() {
    let script = Arc::new(Script::new());
    script.lose_next_queue_reply();
    let (mut client, sid) = setup(script.clone());
    client.submit(&sid, "first", "same words", &[]).unwrap();
    assert!(matches!(
        client.submit(&sid, "second", "same words", &[]),
        Err(studio_agent::AgentError::Transport(_))
    ));
    drop(client);
    let (mut resumed, session) = setup(script.clone());
    assert_eq!(sid, session);
    let snapshot = resumed.resume(&sid).unwrap();
    assert_eq!(snapshot["pending"][0]["input_id"], "second");
    assert_eq!(
        script
            .calls()
            .iter()
            .filter(|(method, _)| method == "prompt.submit")
            .count(),
        2
    );
}

#[test]
fn a_queued_submission_waits_holds_and_runs_when_released() {
    let script = Arc::new(Script::new());
    let (mut gateway, sid) = setup(script.clone());
    let snapshot = gateway.resume(&sid).unwrap();
    let mut fences = Fences::new("studio-fake-test");
    fences.snapshot(&sid, &snapshot);

    // The first prompt starts a turn; a second one queues behind it.
    let first = gateway
        .submit(&sid, "studio-fake-1", "check the vans", &[])
        .unwrap();
    assert_eq!(first["status"], "started");
    let second = gateway
        .submit(&sid, "studio-fake-2", "then the shifts", &[])
        .unwrap();
    assert_eq!(second["status"], "queued");

    let snapshot = gateway.resume(&sid).unwrap();
    assert_eq!(snapshot["queue_held"], false);
    assert_eq!(snapshot["pending"].as_array().map(Vec::len), Some(1));
    assert_eq!(snapshot["pending"][0]["text"], "then the shifts");

    // A Stop holds the queue: the row stays but the FIFO is parked.
    let stopped = {
        let params = fences.interrupt(&sid).unwrap();
        assert_eq!(params["hold_queue"], true);
        gateway.call("session.interrupt", params).unwrap()
    };
    assert_eq!(stopped["status"], "interrupted");
    let snapshot = gateway.resume(&sid).unwrap();
    let end = gateway.next_event(Duration::from_secs(2)).unwrap().unwrap();
    assert_eq!(end.kind, "message.complete");
    assert_eq!(end.payload["status"], "interrupted");
    assert_eq!(snapshot["queue_held"], true);
    assert_eq!(snapshot["pending"].as_array().map(Vec::len), Some(1));

    // Send-now releases the hold and the queued submission runs.
    gateway
        .call(
            "prompt.resume_queue",
            serde_json::json!({"session_id": sid}),
        )
        .unwrap();
    let mut ran = false;
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while std::time::Instant::now() < deadline {
        if let Some(event) = gateway.next_event(Duration::from_millis(200)).unwrap() {
            fences.admit(&event);
            if event.kind == "message.complete" {
                ran = true;
                break;
            }
        }
    }
    assert!(ran, "the released submission ran");
    let snapshot = gateway.resume(&sid).unwrap();
    assert_eq!(snapshot["pending"].as_array().map(Vec::len), Some(0));

    let calls = script.calls();
    assert!(
        calls
            .iter()
            .any(|(m, p)| m == "prompt.resume_queue" && p["session_id"] == sid),
        "resume_queue reached the owner"
    );
}

#[test]
fn a_queued_submission_can_be_cancelled() {
    let script = Arc::new(Script::new());
    let (mut gateway, sid) = setup(script.clone());
    gateway
        .submit(&sid, "studio-fake-1", "check the vans", &[])
        .unwrap();
    let second = gateway
        .submit(&sid, "studio-fake-2", "then the shifts", &[])
        .unwrap();
    let admission = second["admission_id"].as_str().unwrap().to_owned();
    gateway
        .call(
            "prompt.cancel",
            serde_json::json!({"session_id": sid, "admission_id": admission}),
        )
        .unwrap();
    let snapshot = gateway.resume(&sid).unwrap();
    assert_eq!(snapshot["pending"].as_array().map(Vec::len), Some(0));
}

#[test]
fn an_attached_submission_reaches_the_owner_with_mimes() {
    let script = Arc::new(Script::new());
    let (mut gateway, sid) = setup(script.clone());
    gateway
        .submit(
            &sid,
            "studio-fake-1",
            "what is in these?",
            &[
                ("/tmp/plan.png".to_owned(), "image/png".to_owned()),
                ("/tmp/notes.txt".to_owned(), "text/plain".to_owned()),
            ],
        )
        .unwrap();
    let calls = script.calls();
    let submitted = calls.iter().find(|(m, _)| m == "prompt.submit").unwrap();
    assert_eq!(
        submitted.1["attachments"],
        serde_json::json!([
            {"path": "/tmp/plan.png", "mime": "image/png"},
            {"path": "/tmp/notes.txt", "mime": "text/plain"},
        ])
    );
}

#[test]
fn profile_approval_mode_rejects_stale_and_invalid_choices_before_writing() {
    let script = Arc::new(Script::new());
    let (mut client, sid) = setup(script.clone());
    client.change_approvals(&sid, "manual", "smart").unwrap();
    assert!(client.change_approvals(&sid, "manual", "off").is_err());
    assert!(client.change_approvals(&sid, "smart", "once").is_err());
    assert_eq!(client.resume(&sid).unwrap()["approval_mode"], "smart");
    client.change_approvals(&sid, "smart", "off").unwrap();
    let writes: Vec<_> = script
        .calls()
        .into_iter()
        .filter(|(method, _)| method == "config.set")
        .map(|(_, params)| params)
        .collect();
    assert_eq!(
        writes,
        ["smart", "off"]
            .map(|mode| serde_json::json!({"key":"approvals.mode","value":mode,"session_id":sid}))
    );
}

#[test]
fn a_model_pick_switches_and_confirms_expensive_models_once() {
    let script = Arc::new(Script::new());
    let (mut gateway, sid) = setup(script.clone());

    // The picker's catalog reaches the client.
    let options = gateway.model_catalog(&sid).unwrap();
    assert_eq!(options["providers"][0]["slug"], "openai");

    let mut fences = Fences::new("pick");
    fences.snapshot(&sid, &gateway.resume(&sid).unwrap());
    let mut other = Fences::new("viewer");
    other.snapshot(&sid, &gateway.resume(&sid).unwrap());
    let pick = serde_json::json!({"model":"claude-fake-4","provider":"anthropic"});
    gateway
        .mutate(&mut fences, &sid, "model", pick.clone())
        .unwrap();
    assert_eq!(gateway.resume(&sid).unwrap()["model"], pick["model"]);
    assert!(gateway.mutate(&mut other, &sid, "model", pick).is_err());
    let mut guarded = serde_json::json!({"model":"gpt-5.2-expensive","provider":"openai"});
    let challenge = gateway
        .mutate(&mut other, &sid, "model", guarded.clone())
        .unwrap();
    assert_eq!(challenge["status"], "confirmation_required");
    assert_eq!(gateway.resume(&sid).unwrap()["model"], "claude-fake-4");
    guarded["confirm"] = challenge["confirm"].clone();
    gateway.mutate(&mut other, &sid, "model", guarded).unwrap();
    assert_eq!(gateway.resume(&sid).unwrap()["model"], "gpt-5.2-expensive");
    let legacy = gateway.call(
        "config.set",
        serde_json::json!({
            "session_id":sid,"key":"model","value":"gpt-5.2 --provider openai"
        }),
    );
    assert!(
        matches!(legacy, Err(studio_agent::AgentError::Rpc { data, .. }) if data["reason"] == "use_session_mutation_model")
    );
}

#[test]
fn branching_preserves_parent_and_stale_rewind_cannot_remove_a_turn() {
    use serde_json::json;
    let script = Arc::new(Script::new());
    script.auto_turn(Duration::from_millis(100));
    let (mut gateway, sid) = setup(script);
    let mut guard = Fences::new("history");
    let mut stale = Fences::new("stale");
    let snap = gateway.resume(&sid).unwrap();
    guard.snapshot(&sid, &snap);
    stale.snapshot(&sid, &snap);
    let child = gateway
        .mutate(&mut guard, &sid, "branch", json!({"through_message_id":11}))
        .unwrap();
    let child_id = child["branched_session_id"].as_str().unwrap();
    assert_ne!(child_id, sid);
    assert_eq!(
        gateway.resume(child_id).unwrap()["messages"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let target = json!({"target_message_id":11});
    assert!(
        gateway
            .mutate(&mut stale, &sid, "rewind", target.clone())
            .is_err()
    );
    assert_eq!(gateway.resume(&sid).unwrap()["messages"], snap["messages"]);
    gateway.mutate(&mut guard, &sid, "rewind", target).unwrap();
    assert_eq!(gateway.resume(&sid).unwrap()["messages"], json!([]));
    assert_eq!(
        gateway.resume(child_id).unwrap()["messages"][0]["content"],
        "hello"
    );
    let ack = gateway
        .submit(child_id, "child-input", "child only", &[])
        .unwrap();
    assert_eq!(ack["session_id"], child_id);
    loop {
        let event = gateway
            .next_event(Duration::from_secs(2))
            .unwrap()
            .expect("branch event");
        assert_eq!(event.session_id, child_id);
        if event.kind == "message.complete" {
            break;
        }
    }
    assert_eq!(gateway.resume(&sid).unwrap()["messages"], json!([]));
    assert_eq!(
        gateway.resume(child_id).unwrap()["messages"][1]["content"],
        "child only"
    );
}

#[test]
fn staging_uses_gateway_path_and_type() {
    let (mut gateway, sid) = setup(Arc::new(Script::new()));
    let image = gateway.stage_image(&sid, b"\x89PNG\r\n\x1a\n").unwrap();
    assert_eq!(image, ("/fake/cache/image.png".into(), "image/png".into()));
}

#[test]
fn snapshots_carry_the_list_fields_the_desktop_renders() {
    let script = Arc::new(Script::new());
    script.busy_input_mode("steer");
    let (mut gateway, sid) = setup(script);
    let snapshot = gateway.resume(&sid).unwrap();
    assert_eq!(snapshot["title"], "Scripted session");
    assert_eq!(snapshot["model"], "fake-model");
    assert_eq!(snapshot["prompts"], serde_json::json!([]));
    assert_eq!(snapshot["queue_held"], false);
    let info = gateway
        .call(
            "config.get",
            serde_json::json!({"key": "busy", "session_id": sid}),
        )
        .unwrap();
    assert_eq!(info["value"], "steer");
}
