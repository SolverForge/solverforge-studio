//! Real stdio adapter and independent owner client sharing one service.
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use studio_service::client;

#[test]
fn revoke_during_solve_blocks_even_receipts_but_preserves_the_run() {
    let data = std::env::temp_dir().join(format!("sf-mcp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    struct Server(std::process::Child);
    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let endpoint = data.join("ipc/service.sock");
    let server = Server(
        Command::new(env!("CARGO_BIN_EXE_studio-service"))
            .arg("--data-dir")
            .arg(&data)
            .arg("--socket")
            .arg(&endpoint)
            .env(
                "STUDIO_WORKBENCH_ENGINE",
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
                    "../../target/workbench/solverforge-workbench{}",
                    std::env::consts::EXE_SUFFIX
                )),
            )
            .spawn()
            .unwrap(),
    );
    let start = std::time::Instant::now();
    while studio_service::server::probe(&endpoint).is_none() {
        assert!(start.elapsed().as_secs() < 10);
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
    let project = client::open_project(&data, None).unwrap();
    let id = project["project"]["id"].as_str().unwrap();
    let ui = |op: &str, args: Value| client::request(&data, op, Some(id), args).unwrap();
    let card = ui("workbench.model", json!({"model":"employee-scheduling"}));
    let dataset = &card["model"]["datasets"][0]["id"];
    assert!(dataset.is_string(), "{card}");
    assert_eq!(
        ui("grant.issue", json!({"dataset":dataset}))["code"],
        "denied"
    );
    let issue = ui("grant.issue", json!({"dataset":dataset,"confirmed":true}));
    let grant = issue["grant"]["id"].as_str().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_studio-service"))
        .arg("--data-dir")
        .arg(&data)
        .args(["--mcp", id, grant])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut seq = 0;
    let mut rpc = |method: &str, params: Value| {
        seq += 1;
        let msg = json!({"jsonrpc":"2.0","id":seq,"method":method,"params":params});
        writeln!(child.stdin.as_mut().unwrap(), "{msg}").unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        let mut reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["id"], seq);
        reply["result"].take()
    };
    assert_eq!(
        rpc("initialize", json!({"protocolVersion":"2025-06-18"}))["protocolVersion"],
        "2025-06-18"
    );
    let tools = rpc("tools/list", json!({}));
    assert!(
        tools["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["name"] == "solverforge_studio_solve")
    );
    let solve = || json!({"name":"solverforge_studio_solve","arguments":{"request_id":"first","seconds":5}});
    let mut outside = solve();
    outside["arguments"]["path"] = json!("../protected");
    assert_eq!(rpc("tools/call", outside)["isError"], true);
    let first = rpc("tools/call", solve());
    assert_eq!(first["isError"], false, "{first}");
    let run = &first["structuredContent"]["run"]["id"];
    assert!(run.is_string());
    assert_eq!(rpc("tools/call", solve()), first);
    let mut changed = solve();
    changed["arguments"]["seconds"] = json!(4);
    assert_eq!(
        rpc("tools/call", changed)["structuredContent"]["code"],
        "conflict"
    );
    let socket = client::ensure_service(&data).unwrap();
    let direct = |p: &str, op: &str, args: Value| {
        client::call(&socket,&json!({"v":1,"actor":format!("mcp:{grant}"),"id":"first","op":op,"project":p,"args":args})).unwrap()
    };
    assert_eq!(
        direct("other", "workbench.run", json!({"run":run}))["code"],
        "denied"
    );
    assert_eq!(
        direct(id, "workbench.runs", json!({"dataset":"other"}))["code"],
        "denied"
    );
    assert_eq!(
        direct(
            id,
            "workbench.export",
            json!({"run":run,"path":"../protected"})
        )["code"],
        "denied"
    );
    let fetch = || ui("workbench.run", json!({"run":run}));
    let owner = fetch();
    assert_eq!(owner["run"]["dataset"], *dataset);
    assert!(
        matches!(owner["run"]["status"].as_str(), Some("queued" | "solving")),
        "{owner}"
    );
    assert_eq!(ui("grant.revoke", json!({"grant":grant}))["ok"], true);
    assert_eq!(
        direct(
            id,
            "workbench.solve",
            json!({"dataset":dataset,"overrides":{"solve":{"seconds":5}}})
        )["code"],
        "denied"
    );
    assert_eq!(
        rpc("tools/call", solve())["structuredContent"]["code"],
        "denied"
    );
    assert_eq!(rpc("tools/list", json!({}))["tools"], json!([]));
    drop(child.stdin.take());
    assert!(child.wait().unwrap().success());
    let start = std::time::Instant::now();
    loop {
        let result = fetch();
        if !matches!(result["run"]["status"].as_str(), Some("queued" | "solving")) {
            assert_eq!(result["run"]["status"], "completed", "{result}");
            break;
        }
        assert!(start.elapsed().as_secs() < 60);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let _ = client::call(
        &socket,
        &json!({"v":1,"actor":"ui","op":"service.shutdown","id":"stop"}),
    );
    drop(server);
    let _ = std::fs::remove_dir_all(data);
}
