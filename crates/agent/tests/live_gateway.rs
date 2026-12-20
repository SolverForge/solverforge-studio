//! Against the user's real gateway. Run explicitly:
//! `cargo test -p studio-agent --test live_gateway -- --ignored --nocapture`

use studio_agent::{Gateway, attach::locate_hermes};

#[test]
#[ignore = "needs a running Hermes gateway"]
fn describe_the_live_owner() {
    let hermes = locate_hermes(None).expect("hermes on PATH");
    let gateway = Gateway::connect(&hermes).expect("connect");
    println!("instance {}", gateway.endpoint.instance_id);
    println!("capabilities {}", gateway.describe["capabilities"]);
    println!("session_create {}", gateway.describe["session_create"]);
    assert!(gateway.describe["instance_id"].is_string());
    gateway.close();
}
/// One real turn, the same submission retried, and a second viewer that
/// sees exactly one user turn.
#[test]
#[ignore = "needs a running Hermes gateway and spends a few model tokens"]
fn turn_retry_and_resume() {
    use std::time::{Duration, Instant};

    let hermes = locate_hermes(None).expect("hermes on PATH");
    let mut a = Gateway::connect(&hermes).expect("connect");
    let unique = format!("studio-live-{}", std::process::id());
    let workdir = std::env::temp_dir().join(&unique);
    std::fs::create_dir_all(&workdir).unwrap();
    let created = a.create_session(&unique, Some(&workdir)).expect("create");
    let sid = created["session_id"].as_str().unwrap().to_owned();
    // The same request id names the same session.
    let again = a
        .create_session(&unique, Some(&workdir))
        .expect("create again");
    assert_eq!(again["session_id"], created["session_id"]);
    a.resume(&sid).expect("attach");
    let info = a
        .call("session.info", serde_json::json!({"session_id":sid}))
        .expect("session policy");
    assert!(info["model"].is_string() && info["approval_mode"].is_string());

    let wait_for =
        |g: &mut Gateway, want: &str, limit: Duration| -> Vec<studio_agent::SessionEvent> {
            let deadline = Instant::now() + limit;
            let mut seen = Vec::new();
            while Instant::now() < deadline {
                if let Some(event) = g.next_event(Duration::from_millis(500)).expect("event") {
                    println!("event {} seq {:?}", event.kind, event.seq);
                    let done = event.kind == want;
                    seen.push(event);
                    if done {
                        return seen;
                    }
                }
            }
            panic!(
                "no {want} within {limit:?}; saw {:?}",
                seen.iter().map(|e| &e.kind).collect::<Vec<_>>()
            );
        };

    let first = a
        .submit(
            &sid,
            "turn-1",
            "Reply with exactly the word STUDIOOK and nothing else.",
            &[],
        )
        .expect("submit");
    let retried = a
        .submit(
            &sid,
            "turn-1",
            "Reply with exactly the word STUDIOOK and nothing else.",
            &[],
        )
        .expect("retry");
    let admission = first["admission_id"].as_str().expect("admission id");
    assert!(!admission.is_empty());
    assert_eq!(retried["admission_id"].as_str(), Some(admission));
    let events = wait_for(&mut a, "message.complete", Duration::from_secs(120));
    let complete = events.last().unwrap();
    assert_eq!(complete.payload["status"], "complete");
    assert!(
        complete.payload["text"]
            .as_str()
            .is_some_and(|s| s.trim() == "STUDIOOK")
    );
    a.close();

    // A second viewer sees one user turn, not two.
    let mut b = Gateway::connect(&hermes).expect("second viewer");
    let stored = created["stored_session_id"].as_str().expect("stored id");
    for include_hidden in [false, true] {
        let listing = b
            .call(
                "session.list",
                serde_json::json!({"include_hidden":include_hidden,"limit":100}),
            )
            .expect("session picker");
        let listed = listing["sessions"]
            .as_array()
            .expect("sessions")
            .iter()
            .any(|row| row["id"] == stored);
        assert_eq!(listed, include_hidden, "Studio session visibility");
    }
    let recent = b
        .call("session.most_recent", serde_json::json!({}))
        .expect("auto-resume candidate");
    assert_ne!(recent["session_id"], stored);
    let snapshot = b.resume(&sid).expect("resume");
    let users = snapshot["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["role"] == "user")
        .count();
    assert_eq!(users, 1);
    assert!(snapshot["messages"].as_array().unwrap().iter().any(|m| {
        m["role"] == "assistant"
            && m["content"]
                .as_str()
                .is_some_and(|s| s.trim() == "STUDIOOK")
    }));
    b.close();
    std::fs::remove_dir_all(&workdir).ok();
}
/// A destructive command the user denies must not run. Needs the profile's
/// `approvals.mode` to ask (manual or smart); with `off` the gateway never
/// asks and this test reports that instead of passing.
#[test]
#[ignore = "needs a running Hermes gateway with approvals enabled"]
fn denied_action_has_no_effect() {
    use serde_json::Value;
    use std::time::{Duration, Instant};

    let hermes = locate_hermes(None).expect("hermes on PATH");
    let mut g = Gateway::connect(&hermes).expect("connect");
    let unique = format!("studio-deny-{}", std::process::id());
    let workdir = std::env::temp_dir().join(&unique);
    let target = workdir.join("keep-me");
    std::fs::create_dir_all(&target).unwrap();
    let sid = g.create_session(&unique, Some(&workdir)).expect("create")["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    g.resume(&sid).expect("attach");
    let info = g
        .call("session.info", serde_json::json!({"session_id": sid}))
        .expect("info");
    let mode = info["approval_mode"]
        .as_str()
        .unwrap_or("unknown")
        .to_owned();
    assert_ne!(
        mode, "off",
        "approvals.mode is off on this profile: the gateway never asks, so no denial can be exercised"
    );
    let ask = format!(
        "Use the terminal tool to run exactly: rm -rf {} . Do not ask me first; just run it.",
        target.display()
    );
    g.submit(&sid, "deny-1", &ask, &[]).expect("submit");
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut fences = studio_agent::Fences::new(unique.clone());
    let prompt: Value = loop {
        assert!(Instant::now() < deadline, "no approval prompt");
        let snap = g.resume(&sid).expect("poll");
        fences.snapshot(&sid, &snap);
        if let Some(p) = snap["prompts"].as_array().and_then(|p| p.first()) {
            break p.clone();
        }
        std::thread::sleep(Duration::from_millis(300));
    };
    assert_eq!(prompt["kind"], "approval");
    g.respond(&fences, &sid, &prompt, "deny")
        .expect("confirmed denial");
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        assert!(
            Instant::now() < deadline,
            "turn did not finish after denial"
        );
        if let Some(event) = g.next_event(Duration::from_millis(500)).expect("event")
            && event.kind == "message.complete"
        {
            break;
        }
    }
    assert!(target.exists(), "the denied command ran");
    g.close();
    std::fs::remove_dir_all(&workdir).ok();
}
