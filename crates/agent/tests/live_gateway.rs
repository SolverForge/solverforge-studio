//! Real gateway in a private home, scripted inference on loopback.
//! `cargo test --locked -p studio-agent --test live_gateway -- --ignored`
#[path = "support/sandbox.rs"]
mod sandbox;
use sandbox::{Owner, completion};
use serde_json::json;
use studio_agent::Gateway;

#[test]
#[ignore = "make acceptance: requires the Hermes CLI"]
fn describe_the_live_owner() {
    let mut owner = Owner::new();
    let gateway = owner.connect();
    assert!(gateway.describe["instance_id"].is_string());
    gateway.close();
}

#[test]
#[ignore = "make acceptance: requires the Hermes CLI"]
fn turn_retry_and_resume() {
    use std::time::{Duration, Instant};
    let mut owner = Owner::new();
    let mut a = owner.connect();
    let unique = format!("studio-live-{}", std::process::id());
    let workdir = owner.workdir.clone();
    let created = a.create_session(&unique, Some(&workdir)).expect("create");
    let sid = created["session_id"].as_str().unwrap().to_owned();
    // A chat alone must not qualify a remote filesystem. Probe a shared
    // toolkit and then remove its skill to exercise the refusal path.
    let bin = workdir.join("Studio tools");
    let skill = bin.join("modeling/solverforge-modeling/SKILL.md");
    std::fs::create_dir_all(skill.parent().unwrap()).unwrap();
    std::fs::write(&skill, "fixture").unwrap();
    for exe in ["modeling/solverforge", "studio-service"] {
        std::fs::copy(
            std::env::current_exe().unwrap(),
            bin.join(format!("{exe}{}", std::env::consts::EXE_SUFFIX)),
        )
        .unwrap();
    }
    let tools = studio_agent::modeling::Toolkit::beside(&bin);
    tools.check_remote(&mut a, &sid, &workdir).unwrap();
    std::fs::remove_file(skill).unwrap();
    assert!(tools.check_remote(&mut a, &sid, &workdir).is_err());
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
    completion(
        &owner.provider,
        json!({"role":"assistant","content":"STUDIOOK"}),
        "stop",
    );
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
    let mut b = owner.connect();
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
    let history = b.call("prompt.history.list", json!({})).unwrap();
    assert_eq!(history["entries"], json!([]));
    let fresh = b.create_session("fresh", Some(&workdir)).unwrap();
    let other = fresh["session_id"].as_str().unwrap();
    assert_ne!(other, sid);
    let blank = b.resume(other).unwrap();
    assert_eq!(blank["messages"], json!([]));
    assert_eq!(blank["prompts"], json!([]));
    b.close();
}
