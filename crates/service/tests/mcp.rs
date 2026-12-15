//! Real stdio adapter and independent owner client sharing one service.
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use studio_service::client;

struct Server(std::process::Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(data: &Path) -> Server {
    let endpoint = studio_service::ipc::endpoint(data);
    let server = Server(
        Command::new(env!("CARGO_BIN_EXE_studio-service"))
            .arg("--data-dir")
            .arg(data)
            .arg("--socket")
            .arg(&endpoint)
            .env(
                "STUDIO_WORKBENCH_ENGINE",
                Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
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
    server
}

fn stop(data: &Path, server: Server) {
    let socket = client::ensure_service(data).unwrap();
    let _ = client::call(
        &socket,
        &json!({"v":1,"actor":"ui","op":"service.shutdown","id":"stop"}),
    );
    drop(server);
    let _ = std::fs::remove_dir_all(data);
}

struct Mcp {
    child: std::process::Child,
    output: BufReader<std::process::ChildStdout>,
    seq: u64,
}

impl Mcp {
    fn spawn(data: &Path, project: &str, grant: &str) -> Mcp {
        let mut child = Command::new(env!("CARGO_BIN_EXE_studio-service"))
            .arg("--data-dir")
            .arg(data)
            .args(["--mcp", project])
            .args((!grant.is_empty()).then_some(grant))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        Mcp {
            child,
            output,
            seq: 0,
        }
    }
    fn rpc(&mut self, method: &str, params: Value) -> Value {
        self.seq += 1;
        let msg = json!({"jsonrpc":"2.0","id":self.seq,"method":method,"params":params});
        writeln!(self.child.stdin.as_mut().unwrap(), "{msg}").unwrap();
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        let mut reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["id"], self.seq);
        reply["result"].take()
    }
    fn call(&mut self, tool: &str, arguments: Value) -> Value {
        self.rpc(
            "tools/call",
            json!({"name":format!("solverforge_studio_{tool}"),"arguments":arguments}),
        )["structuredContent"]
            .take()
    }
    fn close(mut self) {
        drop(self.child.stdin.take());
        assert!(self.child.wait().unwrap().success());
    }
}

#[test]
fn hermes_project_binding_needs_no_studio_grant() {
    let bench = Catalog::new("direct");
    let mut mcp = Mcp::spawn(&bench.data, &bench.id, "");
    let list = mcp.rpc("tools/list", json!({}));
    let tools = list["tools"].as_array().unwrap();
    for suffix in ["solve", "load_inspect", "dataset_delete"] {
        assert!(
            tools
                .iter()
                .any(|t| t["name"] == format!("solverforge_studio_{suffix}")),
            "missing {suffix}"
        );
    }
    let models = mcp.call("models", json!({}));
    assert!(models["models"].as_array().unwrap().len() >= 4);
    mcp.close();
}
#[test]
fn revoke_during_solve_blocks_even_receipts_but_preserves_the_run() {
    let data = std::env::temp_dir().join(format!("sf-mcp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let server = start(&data);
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
    assert_eq!(issue["grant"]["scope"], "dataset");
    let mut mcp = Mcp::spawn(&data, id, grant);
    assert_eq!(
        mcp.rpc("initialize", json!({"protocolVersion":"2025-06-18"}))["protocolVersion"],
        "2025-06-18"
    );
    let tools = mcp.rpc("tools/list", json!({}));
    assert_eq!(tools["tools"].as_array().unwrap().len(), 8);
    let solve = || json!({"request_id":"first","seconds":5});
    let mut outside = solve();
    outside["path"] = json!("../protected");
    assert_eq!(mcp.call("solve", outside)["code"], "invalid_argument");
    let first = mcp.call("solve", solve());
    assert_eq!(first["ok"], true, "{first}");
    let run = &first["run"]["id"];
    assert!(run.is_string());
    assert_eq!(mcp.call("solve", solve()), first);
    let mut changed = solve();
    changed["seconds"] = json!(4);
    assert_eq!(mcp.call("solve", changed)["code"], "conflict");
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
    assert_eq!(mcp.call("solve", solve())["code"], "denied");
    assert_eq!(mcp.rpc("tools/list", json!({}))["tools"], json!([]));
    mcp.close();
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
    stop(&data, server);
}

/// A service with one project folder outside hidden directories, which the
/// path guards refuse outright, and a catalog grant on it.
struct Catalog {
    root: PathBuf,
    data: PathBuf,
    folder: PathBuf,
    server: Option<Server>,
    id: String,
    grant: String,
}

impl Catalog {
    fn new(name: &str) -> Catalog {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .canonicalize()
            .unwrap()
            .join(format!("sf-mcp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("data");
        let folder = root.join("project");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("load.lp"),
            include_str!("../../../docs/studio/case/load.lp"),
        )
        .unwrap();
        let server = start(&data);
        let project = client::open_project(&data, Some(folder.to_path_buf())).unwrap();
        let id = project["project"]["id"].as_str().unwrap().to_owned();
        let issue = client::request(
            &data,
            "grant.issue",
            Some(&id),
            json!({"scope":"catalog","confirmed":true}),
        )
        .unwrap();
        assert_eq!(issue["grant"]["scope"], "catalog", "{issue}");
        let grant = issue["grant"]["id"].as_str().unwrap().to_owned();
        Catalog {
            root,
            data,
            folder,
            server: Some(server),
            id,
            grant,
        }
    }
    fn ui(&self, op: &str, args: Value) -> Value {
        client::request(&self.data, op, Some(&self.id), args).unwrap()
    }
    fn mcp(&self) -> Mcp {
        let mut mcp = Mcp::spawn(&self.data, &self.id, &self.grant);
        mcp.rpc("initialize", json!({"protocolVersion":"2025-06-18"}));
        mcp
    }
    /// Answers the next agent request as the user would, from another thread.
    fn answer(&self, approve: bool, revoke: bool) -> std::thread::JoinHandle<String> {
        let data = self.data.to_path_buf();
        let id = self.id.to_owned();
        let grant = self.grant.to_owned();
        std::thread::spawn(move || {
            let ui = |op: &str, args: Value| client::request(&data, op, Some(&id), args).unwrap();
            let start = std::time::Instant::now();
            loop {
                let pending = ui("grant.requests", json!({}));
                if let Some(request) = pending["requests"][0].as_object() {
                    let text = request["text"].as_str().unwrap().to_owned();
                    let reply = if revoke {
                        ui("grant.revoke", json!({"grant":grant}))
                    } else {
                        ui(
                            "grant.decide",
                            json!({"request":request["id"],"approve":approve}),
                        )
                    };
                    assert_eq!(reply["ok"], true, "{reply}");
                    return text;
                }
                assert!(start.elapsed().as_secs() < 20);
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        })
    }
}

impl Drop for Catalog {
    fn drop(&mut self) {
        if let Some(server) = self.server.take() {
            stop(&self.data, server);
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn load_scope_migration_preserves_existing_grants_and_pending_requests() {
    use studio_service::store;
    let db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch("PRAGMA foreign_keys=ON").unwrap();
    for sql in &store::migrations()[..15] {
        db.execute_batch(sql).unwrap();
    }
    db.execute_batch(
        "INSERT INTO projects(id,name,data_dir,created_at) VALUES('p','Dispatch','dispatch','1');
        INSERT INTO agent_grants(id,project,scope,created_at) VALUES('g','p','catalog','2');
        INSERT INTO agent_requests(id,grant_id,op,args,text,status,created_at)
        VALUES('r','g','workbench.export','{}','Export?','pending','3');",
    )
    .unwrap();
    db.execute_batch(store::migrations()[15]).unwrap();
    let kept: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM agent_requests r JOIN agent_grants g ON g.id=r.grant_id
         WHERE r.id='r' AND r.status='pending' AND g.scope='catalog' AND g.revision IS NULL AND g.project='p')",[],|r|r.get(0)).unwrap();
    assert!(kept);
    assert!(
        db.execute("DELETE FROM agent_grants WHERE id='g'", [])
            .is_err()
    );
    assert!(
        db.execute("UPDATE agent_grants SET scope='load' WHERE id='g'", [])
            .is_err()
    );
}

#[test]
fn load_grant_reviews_the_exact_preview_before_creating_a_child() {
    let mut bench = Catalog::new("load");
    bench.ui("grant.revoke", json!({"grant":bench.grant}));
    let project = client::open_project(&bench.data, Some(bench.folder.to_owned())).unwrap();
    let rev = &project["revision"]["id"];
    let grant = json!({"confirmed":true,"scope":"load","revision":rev});
    assert_eq!(
        bench.ui("grant.issue", grant.to_owned())["code"],
        "stale_preview"
    );
    let socket = client::ensure_service(&bench.data).unwrap();
    let inspected = client::call(&socket, &json!({"v":1,"actor":"ui","op":"dispatch.inspect","id":"inspect","project":bench.id,"expected_revision":rev,"args":{}})).unwrap();
    assert_eq!(inspected["ok"], true, "{inspected}");
    let issued = bench.ui("grant.issue", grant);
    assert_eq!(&issued["grant"]["revision"], rev);
    bench.grant = issued["grant"]["id"].as_str().unwrap().to_owned();
    let mut mcp = bench.mcp();
    assert_eq!(
        mcp.rpc("tools/list", json!({}))["tools"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
    assert_eq!(mcp.call("solve", json!({}))["code"], "denied");
    let parent = &inspected["active"];
    assert_eq!(&mcp.call("load_inspect", json!({}))["active"], parent);
    assert_eq!(
        mcp.call("load_capture", json!({"request_id":"save"}))["ok"],
        true
    );
    let preview =
        |entity, key| json!({"entity":entity,"pins":["C-100"],"parent":parent,"request_id":key});
    assert_eq!(
        mcp.call("load_preview", preview("C-100", "locked"))["code"],
        "invalid_argument"
    );
    let first = mcp.call("load_preview", preview("C-101", "first"));
    let receipt =
        |p: &Value, key| json!({"preview":p["preview"],"digest":p["digest"],"request_id":key});
    assert_eq!(
        &mcp.call("load_discard", receipt(&first, "discard"))["digest"],
        parent
    );
    assert_eq!(
        mcp.call("load_apply", receipt(&first, "expired"))["code"],
        "stale_preview"
    );
    let second = mcp.call("load_preview", preview("C-101", "second"));
    assert_eq!(second["diff"]["plan"]["minutes"], 6, "{second}");
    for (approve, key) in [(false, "deny"), (true, "confirm")] {
        let user = bench.answer(approve, false);
        let result = mcp.call("load_apply", receipt(&second, key));
        let text = user.join().unwrap();
        assert!(text.contains("C-101") && text.contains("+6 min") && text.contains("C-100"));
        assert_eq!(result["ok"], approve, "{result}");
        assert_eq!(mcp.call("load_apply", receipt(&second, key)), result);
        let state = mcp.call("load_inspect", json!({}));
        if approve {
            assert_eq!(state["child"], second["diff"]);
            assert_eq!(state["active"], result["digest"]);
        } else {
            assert_eq!(&state["active"], parent);
        }
    }
    std::fs::write(bench.folder.join("other.lp"), "changed").unwrap();
    client::open_project(&bench.data, Some(bench.folder.to_owned())).unwrap();
    assert_eq!(mcp.call("load_inspect", json!({}))["code"], "stale_preview");
    bench.ui("grant.revoke", json!({"grant":bench.grant}));
    assert_eq!(
        mcp.call("load_apply", receipt(&second, "confirm"))["code"],
        "denied"
    );
    mcp.close();
}

/// A catalog grant keeps files inside the project folder and waits for the
/// user on deletions.
#[test]
fn a_catalog_grant_confines_files_and_waits_for_the_user_to_delete() {
    let bench = Catalog::new("catalog");
    let (data, folder) = (&bench.data, &bench.folder);
    let ui = |op: &str, args: Value| bench.ui(op, args);
    let mut mcp = bench.mcp();
    let listed = mcp.rpc("tools/list", json!({}));
    let names: Vec<&str> = listed["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert_eq!(names.len(), 37);
    assert!(names.contains(&"solverforge_studio_dataset_patch"));
    assert!(names.contains(&"solverforge_studio_experiment_create"));

    let created = mcp.call(
        "dataset_create",
        json!({"model":"employee-scheduling","demo":"","name":"Agent week","request_id":"make"}),
    );
    assert_eq!(created["ok"], true, "{created}");
    let dataset = created["dataset"]["id"].as_str().unwrap().to_owned();
    let listed = mcp.call(
        "datasets",
        json!({"model":"employee-scheduling","query":"Agent week"}),
    );
    assert_eq!(listed["datasets"][0]["id"], dataset, "{listed}");

    let exported = mcp.call(
        "export",
        json!({"dataset":dataset,"path":"plan.json","request_id":"out"}),
    );
    assert_eq!(exported["ok"], true, "{exported}");
    assert!(folder.join("plan.json").is_file());
    let copy = mcp.call(
        "dataset_create",
        json!({"model":"employee-scheduling","path":"plan.json","name":"Copy","request_id":"copy"}),
    );
    assert_eq!(copy["ok"], true, "{copy}");
    for path in [
        "../escape.json".to_owned(),
        data.join("plan.json").display().to_string(),
    ] {
        let refused = mcp.call(
            "export",
            json!({"dataset":dataset,"path":path,"request_id":format!("p-{path}")}),
        );
        assert_eq!(refused["code"], "protected_path", "{path}: {refused}");
    }
    #[cfg(unix)]
    {
        let root = &bench.root;
        std::fs::write(root.join("secret.json"), "{}").unwrap();
        std::os::unix::fs::symlink(root.join("secret.json"), folder.join("link.json")).unwrap();
        let refused = mcp.call(
            "dataset_check",
            json!({"model":"employee-scheduling","path":"link.json"}),
        );
        assert_eq!(refused["code"], "protected_path", "{refused}");
    }

    // The user answers while the adapter waits, as an approval prompt.
    let answer = |approve, revoke| bench.answer(approve, revoke);
    let user = answer(false, false);
    let declined = mcp.call(
        "dataset_delete",
        json!({"dataset":dataset,"request_id":"del-1"}),
    );
    assert_eq!(
        user.join().unwrap(),
        "Delete the dataset “Agent week” and its 0 runs?"
    );
    assert_eq!(declined["code"], "denied", "{declined}");
    let user = answer(true, false);
    let deleted = mcp.call(
        "dataset_delete",
        json!({"dataset":dataset,"request_id":"del-2"}),
    );
    user.join().unwrap();
    assert_eq!(deleted["ok"], true, "{deleted}");
    assert_eq!(
        ui("workbench.dataset", json!({"dataset":dataset}))["ok"],
        false
    );
    let other = copy["dataset"]["id"].to_owned();
    let user = answer(true, true);
    let revoked = mcp.call(
        "dataset_delete",
        json!({"dataset":other,"request_id":"del-3"}),
    );
    user.join().unwrap();
    assert_eq!(revoked["code"], "denied", "{revoked}");
    assert_eq!(
        ui("workbench.dataset", json!({"dataset":other}))["ok"],
        true
    );
    assert_eq!(ui("grant.requests", json!({}))["requests"], json!([]));
    mcp.close();
}

/// Every tool a catalog grant advertises answers through the adapter, and
/// destructive operations wait for the user's answer.
#[test]
fn every_catalog_tool_answers_through_the_adapter() {
    let bench = Catalog::new("tools");
    let mut mcp = bench.mcp();
    let mut used = std::collections::BTreeSet::new();
    let mut call = |tool: &str, args: Value| {
        used.insert(format!("solverforge_studio_{tool}"));
        let reply = mcp.call(tool, args);
        assert_eq!(reply["ok"], true, "{tool}: {reply}");
        reply
    };
    let model = "employee-scheduling";
    assert_eq!(
        call("status", json!({}))["status"]["engine"]["installed"],
        true
    );
    assert!(
        call("models", json!({}))["models"]
            .as_array()
            .unwrap()
            .len()
            >= 4
    );
    call("model", json!({"model":model}));
    call("model_build", json!({}));
    let made = call(
        "dataset_create",
        json!({"model":model,"demo":"","name":"Tools week","request_id":"make"}),
    );
    let dataset = made["dataset"]["id"].to_owned();
    call("datasets", json!({"model":model}));
    call("dataset", json!({"dataset":dataset}));
    call(
        "export",
        json!({"dataset":dataset,"path":"week.json","request_id":"out"}),
    );
    call("dataset_check", json!({"model":model,"path":"week.json"}));
    call(
        "dataset_update",
        json!({"dataset":dataset,"name":"Tools week 2","request_id":"rename"}),
    );
    call("edits", json!({"dataset":dataset}));
    let patched = call(
        "dataset_patch",
        json!({"dataset":dataset,"operations":[],"name":"Patched","request_id":"patch"}),
    );
    let profile = call(
        "profile_save",
        json!({"model":model,"name":"Agent profile","copy_from":"Standard","request_id":"prof"}),
    );
    let pid = profile["profile"]["id"].to_owned();
    call(
        "profile_default",
        json!({"model":model,"profile":pid,"request_id":"def"}),
    );
    call(
        "profile_export",
        json!({"model":model,"profile":pid,"path":"profile.json","request_id":"pexp"}),
    );
    let imported = call(
        "profile_import",
        json!({"path":"profile.json","name":"Imported","request_id":"pimp"}),
    );
    let eval = call("evaluate", json!({"dataset":dataset,"request_id":"eval"}));
    let before = call("trends", json!({"model":model}));
    assert_eq!(before["solves"], json!([]));
    assert!(before["feasible_share"].is_null());
    let solve = call(
        "solve",
        json!({"dataset":dataset,"overrides":{"solve":{"seconds":2}},"request_id":"solve"}),
    );
    let run = solve["run"]["id"].to_owned();
    call("run", json!({"run":run}));
    call("runs", json!({"dataset":dataset}));
    call(
        "run_update",
        json!({"run":run,"label":"Agent run","request_id":"label"}),
    );
    let start = std::time::Instant::now();
    while bench.ui("workbench.run", json!({"run":run}))["run"]["status"] != "completed" {
        assert!(start.elapsed().as_secs() < 60);
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    call("explain", json!({"run":run}));
    call("changes", json!({"run":run}));
    call("compare", json!({"runs":[eval["run"]["id"],run]}));
    let trends = call("trends", json!({"model":model}));
    assert_eq!(trends, bench.ui("workbench.trends", json!({"model":model})));
    assert_eq!(trends["solves"].as_array().unwrap().len(), 1);
    let point = &trends["solves"][0];
    assert_eq!(point["run_id"], run);
    assert!(!point["kpis"].as_object().unwrap().is_empty());
    for metric in trends["kpis"].as_array().unwrap() {
        let value = &point["kpis"][metric["id"].as_str().unwrap()];
        if value.is_number() {
            assert_eq!(
                metric["points"],
                json!([[point["finished_at"], value, run]])
            );
        }
    }
    let fill = call("fill", json!({"dataset":dataset,"top":1}));
    let item = &fill["items"][0];
    call(
        "fill_apply",
        json!({"dataset":dataset,"item":item["id"],"value":item["options"][0]["id"],"request_id":"place"}),
    );
    let long = call(
        "solve",
        json!({"dataset":dataset,"overrides":{"solve":{"seconds":60}},"request_id":"long"}),
    );
    call(
        "cancel",
        json!({"run":long["run"]["id"],"request_id":"cancel"}),
    );

    let matrix = call(
        "experiment_create",
        json!({"datasets":[dataset,dataset],"profiles":["Standard","employee-scheduling-standard"],"name":"Agent trial","overrides":{"solve":{"seconds":2}},"request_id":"matrix"}),
    );
    let experiment = &matrix["experiment"]["id"];
    assert_eq!(matrix["experiment"]["cells"][0]["runs"], 1);
    let begin = std::time::Instant::now();
    loop {
        let report = call("experiment", json!({"experiment":experiment}));
        let result = &report["experiment"];
        assert_eq!(result["judge_errors"], json!([]), "{result}");
        if result["done"] == true {
            assert_eq!(result["ranking"][0]["finished"], 1, "{result}");
            let best = &result["cells"][0]["best"];
            assert_eq!(
                best["score"],
                bench.ui("workbench.run", json!({"run":best["run_id"]}))["run"]["score"]
            );
            break;
        }
        assert!(begin.elapsed().as_secs() < 60, "{report}");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(
        call("experiments", json!({"model":model}))["experiments"][0]["id"],
        *experiment
    );
    call(
        "experiment_cancel",
        json!({"experiment":experiment,"request_id":"cancel-matrix"}),
    );
    let user = bench.answer(true, false);
    assert_eq!(
        call(
            "experiment_delete",
            json!({"experiment":experiment,"request_id":"delete-matrix"})
        )["deleted"],
        *experiment
    );
    assert_eq!(
        user.join().unwrap(),
        "Delete the experiment “Agent trial” and its 1 run?"
    );
    assert_eq!(
        bench.ui("workbench.experiment", json!({"experiment":experiment}))["code"],
        "unknown_experiment"
    );

    // Behavior outside the keys reaches agents unchanged.
    assert_eq!(patched["dataset"]["origin"], "copy");
    assert_eq!(patched["dataset"]["parent_id"], dataset);
    let check = mcp.call("dataset_check", json!({"model":model,"path":"week.json"}));
    assert!(
        check["size"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["count"] == 50 && s["label"] == "employees"),
        "{check}"
    );
    let frozen = mcp.call(
        "solve",
        json!({"dataset":dataset,"overrides":{"solve":{"freeze_before":"tomorrow"}},"request_id":"freeze"}),
    );
    assert!(
        frozen["error"]
            .as_str()
            .unwrap()
            .contains("local date-time"),
        "{frozen}"
    );
    let bad = mcp.call(
        "dataset_patch",
        json!({"dataset":dataset,"operations":[{"op":"replace","path":"/nobody/[id=x]/name","value":"y"}],"request_id":"bad"}),
    );
    assert_eq!(bad["ok"], false, "{bad}");
    assert!(!bad["error"].as_str().unwrap().is_empty());
    let text = mcp.call(
        "export",
        json!({"dataset":dataset,"path":"week.txt","request_id":"txt"}),
    );
    assert_eq!(text["code"], "invalid_path", "{text}");

    // A stock model cannot go, so there is nothing to ask.
    used.insert("solverforge_studio_model_remove".to_owned());
    let stock = mcp.call("model_remove", json!({"model":model,"request_id":"rm"}));
    assert_eq!(stock["code"], "stock_model", "{stock}");
    assert_eq!(bench.ui("grant.requests", json!({}))["requests"], json!([]));

    // The user declines a build and allows deletions.
    let fixture = bench.folder.join("crew");
    std::fs::create_dir_all(&fixture).unwrap();
    for (tool, args, approve, text) in [
        (
            "model_register",
            json!({"path":"crew","request_id":"reg"}),
            false,
            format!(
                "Build the solverforge-cli project at {} and register it as a model? Building runs the project's own code (build scripts and macros) on this machine.",
                fixture.display()
            ),
        ),
        (
            "profile_delete",
            json!({"model":model,"profile":imported["profile"]["id"],"request_id":"pdel"}),
            true,
            format!(
                "Delete the profile “Imported” of {model}? Runs made with it keep their results."
            ),
        ),
        (
            "dataset_delete",
            json!({"dataset":patched["dataset"]["id"],"request_id":"ddel"}),
            true,
            "Delete the dataset “Patched” and its 0 runs?".to_owned(),
        ),
    ] {
        let user = bench.answer(approve, false);
        used.insert(format!("solverforge_studio_{tool}"));
        let reply = mcp.call(tool, args);
        assert_eq!(user.join().unwrap(), text);
        if approve {
            assert_eq!(reply["ok"], true, "{tool}: {reply}");
        } else {
            assert_eq!(reply["code"], "denied", "{tool}: {reply}");
        }
    }
    // A deleted demo stays deleted when the catalog is read again.
    let demos = mcp.call("datasets", json!({"model":"task-scheduling"}));
    let demo = &demos["datasets"][0];
    assert_eq!(demo["origin"], "demo", "{demos}");
    let user = bench.answer(true, false);
    let gone = mcp.call(
        "dataset_delete",
        json!({"dataset":demo["id"],"request_id":"demo"}),
    );
    user.join().unwrap();
    assert_eq!(gone["ok"], true, "{gone}");
    let models = mcp.call("models", json!({}));
    let card = models["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == "task-scheduling")
        .unwrap();
    assert_eq!(card["datasets"], 0, "{card}");
    let listed = mcp.rpc("tools/list", json!({}));
    let advertised: std::collections::BTreeSet<String> = listed["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(advertised, used);
    mcp.close();
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.file_name().is_some_and(|n| n == "target") {
            continue;
        }
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&path, &to.join(entry.file_name()));
        } else {
            std::fs::copy(&path, to.join(entry.file_name())).unwrap();
        }
    }
}

/// An agent registers a solverforge-cli project in the project folder once
/// the user allows the build, follows it, and removes the model the same way.
#[test]
#[ignore = "builds a custom engine with cargo; make acceptance runs it"]
fn an_agent_builds_and_removes_a_custom_model_with_the_users_yes() {
    let bench = Catalog::new("custom");
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/custom/crew-tasks"),
        &bench.folder.join("crew-tasks"),
    );
    let mut mcp = bench.mcp();
    let user = bench.answer(true, false);
    let started = mcp.call(
        "model_register",
        json!({"path":"crew-tasks","name":"Crew tasks","request_id":"reg"}),
    );
    assert!(
        user.join()
            .unwrap()
            .starts_with("Build the solverforge-cli project at ")
    );
    assert_eq!(started["ok"], true, "{started}");
    let model = "crew-tasks";
    if let Some(build) = started["build"]["id"].as_str() {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1800);
        loop {
            let state = mcp.call("model_build", json!({"build":build}));
            match state["build"]["status"].as_str() {
                Some("done") => break,
                Some("failed") => panic!("{state}"),
                _ => {}
            }
            assert!(std::time::Instant::now() < deadline, "{state}");
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    }
    let card = mcp.call("model", json!({"model":model}));
    assert_eq!(card["ok"], true, "{card}");
    let user = bench.answer(true, false);
    let removed = mcp.call("model_remove", json!({"model":model,"request_id":"rm"}));
    assert!(
        user.join()
            .unwrap()
            .starts_with("Remove the custom model “Crew tasks”")
    );
    assert_eq!(removed["ok"], true, "{removed}");
    assert!(
        bench
            .folder
            .join("crew-tasks/solverforge.app.toml")
            .is_file()
    );
    assert_eq!(mcp.call("model", json!({"model":model}))["ok"], false);
    mcp.close();
}
