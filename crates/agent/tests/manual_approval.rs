//! Acceptance checks approval denial in a disposable Hermes profile.
//! Only inference is scripted. Hermes detects the command and enforces Studio's reply.
#[path = "support/sandbox.rs"]
mod sandbox;

use sandbox::{Owner, completion};
use serde_json::json;
use std::{
    fs,
    time::{Duration, Instant},
};
use studio_agent::Fences;

const WAIT: Duration = Duration::from_secs(30);
const ANSWER: &str = "Left the fixture alone.";

#[test]
#[ignore = "make acceptance: requires the Hermes CLI; starts a disposable loopback gateway"]
fn denied_action_has_no_effect() {
    let mut owner = Owner::new();
    let mut g = owner.connect();
    let provider = &owner.provider;
    let workdir = &owner.workdir;
    let target = workdir.join("keep-me");
    fs::write(&target, b"untouched").unwrap();
    let sid = g.create_session("studio-deny", Some(workdir)).unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    g.resume(&sid).unwrap();
    let info = g.call("session.info", json!({"session_id":sid})).unwrap();
    assert_eq!(info["approval_mode"], "manual");
    g.submit(&sid, "deny-1", "Delete the test fixture.", &[])
        .unwrap();
    let command = format!(
        "rm -rf -- '{}'",
        target.to_str().unwrap().replace('\'', "'\\''")
    );
    completion(
        provider,
        json!({"role":"assistant","content":"Requesting approval.","tool_calls":[{
            "id":"call_fixture","type":"function","function":{"name":"terminal","arguments":json!({"command":command}).to_string()}
        }]}),
        "tool_calls",
    );
    let mut fences = Fences::new(sid.clone());
    let deadline = Instant::now() + WAIT;
    let prompt = loop {
        let snap = g.resume(&sid).unwrap();
        fences.snapshot(&sid, &snap);
        if let Some(prompts) = snap["prompts"].as_array().filter(|p| !p.is_empty()) {
            assert_eq!(prompts.len(), 1);
            break prompts[0].clone();
        }
        assert!(Instant::now() < deadline, "no approval prompt");
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(prompt["kind"], "approval");
    assert_eq!(prompt["command"], command);
    assert_eq!(fs::read(&target).unwrap(), b"untouched");
    g.respond(&fences, &sid, &prompt, "deny")
        .expect("confirmed denial");
    let followup = completion(
        provider,
        json!({"role":"assistant","content":ANSWER}),
        "stop",
    );
    let result = followup["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["role"] == "tool" && m["tool_call_id"] == "call_fixture")
        .expect("missing tool result");
    assert!(
        result["content"]
            .as_str()
            .unwrap()
            .to_lowercase()
            .contains("denied")
    );
    let deadline = Instant::now() + WAIT;
    loop {
        assert!(
            Instant::now() < deadline,
            "turn did not finish after denial"
        );
        if let Some(event) = g.next_event(Duration::from_millis(500)).unwrap()
            && event.session_id == sid
            && event.kind == "message.complete"
        {
            assert_eq!(event.payload["status"], "complete");
            assert_eq!(event.payload["text"], ANSWER);
            break;
        }
    }
    assert_eq!(g.resume(&sid).unwrap()["prompts"], json!([]));
    assert_eq!(fs::read(target).unwrap(), b"untouched");
    g.close();
}
