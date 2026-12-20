use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

#[test]
fn service_recovers_and_matches_the_saved_solution() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_dispatch-service"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut exchange = |line: &str| {
        writeln!(input, "{line}").unwrap();
        let mut response = String::new();
        output.read_line(&mut response).unwrap();
        serde_json::from_str::<Value>(&response).unwrap()
    };
    for invalid in [
        "{",
        &"x".repeat(70000),
        r#"{"version":2,"id":"old","operation":{"op":"solve","pin_c101":false}}"#,
        r#"{"version":1,"id":"bad","operation":{"op":"evaluate","c100":"van-4","c101":"van-2"}}"#,
    ] {
        let response = exchange(invalid);
        assert!(response["error"].is_string());
        assert!(response.get("result").is_none());
    }
    let mapping: Value = serde_json::from_str(include_str!("../../load.lp.mapping.json")).unwrap();
    let mut assignments = mapping["initial_assignments"].clone();
    let mut replay = |items: &Value| {
        exchange(
            &json!({"version":1,"id":"fixed","operation":{"op":"replay","assignments":items}})
                .to_string(),
        )
    };
    assert!(replay(&json!([assignments[0], assignments[0]]))["error"].is_string());
    let seeded = cfg!(feature = "seed-capacity-fault");
    let expected = if seeded { 0 } else { -1 };
    assert_eq!(
        replay(&assignments)["result"],
        json!({"seeded":seeded,"score":{"hard":expected,"soft":0}})
    );
    assignments[1]["value"] = json!("van-2");
    assert_eq!(
        replay(&assignments)["result"]["score"],
        json!({"hard":0,"soft":-6})
    );
    let mut known: Value = serde_json::from_str(include_str!("../../known.json")).unwrap();
    for pinned in [false, true] {
        let id = format!("solve-{pinned}");
        let reply = exchange(
            &json!({"version":1,"id":id,"operation":{"op":"solve","pin_c101":pinned}}).to_string(),
        );
        known["crate_items"][1]["pinned"] = json!(pinned);
        if seeded && !pinned {
            assert_eq!(reply["result"]["plan"]["score"], json!({"hard":0,"soft":0}));
        } else {
            assert_eq!(reply, json!({"version":1,"id":id,"result":{"plan":known}}));
        }
    }
    let rejected = exchange(
        r#"{"version":1,"id":"over","operation":{"op":"evaluate","c100":"van-3","c101":"van-3"}}"#,
    );
    assert_eq!(rejected["id"], "over");
    assert_eq!(rejected["result"]["score"]["hard"], expected);
    drop(input);
    assert!(child.wait().unwrap().success());
}
