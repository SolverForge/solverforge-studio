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
    fn spawn(data: &Path, project: &str) -> Mcp {
        let mut child = Command::new(env!("CARGO_BIN_EXE_studio-service"))
            .arg("--data-dir")
            .arg(data)
            .args(["--mcp", project])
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
fn legacy_registrations_do_not_silently_gain_the_full_catalog() {
    let bench = Catalog::new("legacy");
    let output = Command::new(env!("CARGO_BIN_EXE_studio-service"))
        .arg("--data-dir")
        .arg(&bench.data)
        .args(["--mcp", &bench.id, "obsolete"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
}

#[test]
fn hermes_project_binding_needs_no_studio_grant() {
    let bench = Catalog::new("direct");
    let mut mcp = bench.mcp();
    let status = mcp.call("status", json!({}));
    assert_eq!(status["status"]["custom_models"]["solverforge"], "0.32.1");
    assert_eq!(status["status"]["custom_models"]["cli"], "4.3.0");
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
fn disconnect_during_solve_preserves_the_run_and_retries_are_idempotent() {
    let data = std::env::temp_dir().join(format!("sf-mcp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let server = start(&data);
    let project = client::open_project(&data, None).unwrap();
    let id = project["project"]["id"].as_str().unwrap();
    let ui = |op: &str, args: Value| client::request(&data, op, Some(id), args).unwrap();
    let card = ui("workbench.model", json!({"model":"employee-scheduling"}));
    let dataset = &card["model"]["datasets"][0]["id"];
    assert!(dataset.is_string(), "{card}");
    let mut mcp = Mcp::spawn(&data, id);
    assert_eq!(
        mcp.rpc("initialize", json!({"protocolVersion":"2025-06-18"}))["protocolVersion"],
        "2025-06-18"
    );
    let solve =
        || json!({"dataset":dataset,"request_id":"first","overrides":{"solve":{"seconds":5}}});
    let mut outside = solve();
    outside["path"] = json!("../protected");
    assert_eq!(mcp.call("solve", outside)["code"], "invalid_argument");
    let first = mcp.call("solve", solve());
    assert_eq!(first["ok"], true, "{first}");
    let run = &first["run"]["id"];
    assert!(run.is_string());
    assert_eq!(mcp.call("solve", solve()), first);
    let mut changed = solve();
    changed["overrides"]["solve"]["seconds"] = json!(4);
    assert_eq!(mcp.call("solve", changed)["code"], "conflict");
    let rename =
        || json!({"run":run,"label":"Agent draft","expected_label":"","request_id":"name"});
    let native = ui("workbench.run_update", json!({"run":run,"label":"Desktop"}));
    assert_eq!(native["run"]["label"], "Desktop");
    let refused = mcp.call("run_update", rename());
    assert_eq!(refused["code"], "stale", "{refused}");
    assert_eq!(
        mcp.call("run", json!({"run":run}))["run"]["label"],
        "Desktop"
    );
    let mut reviewed = rename();
    reviewed["expected_label"] = json!("Desktop");
    reviewed["request_id"] = json!("reviewed");
    let saved = mcp.call("run_update", reviewed.clone());
    assert_eq!(saved["run"]["label"], "Agent draft");
    assert_eq!(mcp.call("run_update", reviewed), saved);
    let fetch = || ui("workbench.run", json!({"run":run}));
    let owner = fetch();
    assert_eq!(owner["run"]["dataset"], *dataset);
    assert!(
        matches!(owner["run"]["status"].as_str(), Some("queued" | "solving")),
        "{owner}"
    );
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

/// A local project and independent native client on the shared service.
struct Catalog {
    root: PathBuf,
    data: PathBuf,
    folder: PathBuf,
    server: Option<Server>,
    id: String,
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
        Catalog {
            root,
            data,
            folder,
            server: Some(server),
            id,
        }
    }
    fn ui(&self, op: &str, args: Value) -> Value {
        client::request(&self.data, op, Some(&self.id), args).unwrap()
    }
    fn mcp(&self) -> Mcp {
        let mut mcp = Mcp::spawn(&self.data, &self.id);
        mcp.rpc("initialize", json!({"protocolVersion":"2025-06-18"}));
        mcp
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
    db.execute_batch(store::migrations()[16]).unwrap();
    let archived: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM legacy_agent_requests r JOIN legacy_agent_grants g ON g.id=r.grant_id WHERE r.id='r' AND r.status='pending' AND g.project='p')",[],|r|r.get(0)).unwrap();
    assert!(archived);
    assert!(db.prepare("SELECT * FROM agent_requests").is_err());
}

#[test]
fn load_tools_apply_the_exact_checked_preview_without_a_second_approval() {
    let bench = Catalog::new("load");
    let project = client::open_project(&bench.data, Some(bench.folder.to_owned())).unwrap();
    let rev = &project["revision"]["id"];
    let socket = client::ensure_service(&bench.data).unwrap();
    let inspected = client::call(&socket, &json!({"v":1,"actor":"ui","op":"dispatch.inspect","id":"inspect","project":bench.id,"expected_revision":rev,"args":{}})).unwrap();
    assert_eq!(inspected["ok"], true, "{inspected}");
    let mut mcp = bench.mcp();
    let parent = &inspected["active"];
    assert_eq!(&mcp.call("load_inspect", json!({}))["active"], parent);
    let focus = |entity: &str, plan: &Value, id: &str| json!({"request_id":id,"revision":rev,"parent":plan,"entity":entity});
    let selected = mcp.call("load_focus", focus("C-101", parent, "focus"));
    assert_eq!(selected["focus"]["entity"], "C-101", "{selected}");
    assert_eq!(
        mcp.call("load_focus", focus("C-101", parent, "focus")),
        selected
    );
    assert_eq!(
        mcp.call("load_focus", focus("C-101", &json!("other"), "wrong-plan"))["ok"],
        false
    );
    assert_eq!(
        mcp.call("load_focus", focus("apply", parent, "wrong-id"))["code"],
        "unmapped"
    );
    assert_eq!(
        mcp.call("load_inspect", json!({}))["focus"]["sequence"],
        selected["sequence"]
    );
    assert_eq!(
        mcp.call("load_capture", json!({"request_id":"save","revision":rev}))["ok"],
        true
    );
    let preview = |entity, key| json!({"revision":rev,"entity":entity,"pins":["C-100"],"parent":parent,"request_id":key});
    assert_eq!(
        mcp.call("load_preview", preview("C-100", "locked"))["code"],
        "invalid_argument"
    );
    let first = mcp.call("load_preview", preview("C-101", "first"));
    let receipt = |p: &Value, key| json!({"revision":rev,"preview":p["preview"],"digest":p["digest"],"request_id":key});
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
    let result = mcp.call("load_apply", receipt(&second, "apply"));
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(mcp.call("load_apply", receipt(&second, "apply")), result);
    let state = mcp.call("load_inspect", json!({}));
    assert_eq!(state["child"], second["diff"]);
    assert_eq!(state["active"], result["digest"]);
    std::fs::write(bench.folder.join("other.lp"), "changed").unwrap();
    client::open_project(&bench.data, Some(bench.folder.to_owned())).unwrap();
    assert_eq!(
        mcp.call("load_preview", preview("C-101", "old-revision"))["code"],
        "stale_preview"
    );
    mcp.close();
}

#[test]
fn catalog_uses_project_relative_paths_and_shared_file_checks() {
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
    let study_tools = if cfg!(target_os = "linux") { 13 } else { 3 };
    assert!(names.contains(&"solverforge_studio_load_focus"));
    assert_eq!(names.len(), 48 + study_tools);
    assert_eq!(
        names
            .iter()
            .filter(|n| n.starts_with("solverforge_studio_study_"))
            .count(),
        study_tools
    );
    assert!(names.contains(&"solverforge_studio_variant_source"));
    assert!(names.contains(&"solverforge_studio_variant_create"));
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
    let source = json!({"model":"employee-scheduling","path":"plan.json"});
    let check = mcp.call("dataset_check", source.clone());
    assert_eq!(check["valid"], true, "{check}");
    assert!(check["check_digest"].is_string());
    let original = std::fs::read(folder.join("plan.json")).unwrap();
    let mut changed: Value = serde_json::from_slice(&original).unwrap();
    changed["employees"][0]["name"] = json!("Edited after review");
    std::fs::write(folder.join("plan.json"), changed.to_string()).unwrap();
    let mut save = source;
    save["name"] = json!("Copy");
    save["check_digest"] = check["check_digest"].clone();
    save["request_id"] = json!("changed-file");
    let refused = mcp.call("dataset_create", save.clone());
    assert_eq!(refused["code"], "stale_preview", "{refused}");
    std::fs::write(folder.join("plan.json"), original).unwrap();
    save["request_id"] = json!("copy");
    let copy = mcp.call("dataset_create", save);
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
        let root = &bench.data;
        std::fs::write(root.join("secret.json"), "{}").unwrap();
        std::os::unix::fs::symlink(root.join("secret.json"), folder.join("link.json")).unwrap();
        let refused = mcp.call(
            "dataset_check",
            json!({"model":"employee-scheduling","path":"link.json"}),
        );
        assert_eq!(refused["code"], "protected_path", "{refused}");
    }

    let deleted = mcp.call(
        "dataset_delete",
        json!({"dataset":dataset,"request_id":"remove"}),
    );
    assert_eq!(deleted["ok"], true, "{deleted}");
    assert_eq!(
        ui("workbench.dataset", json!({"dataset":dataset}))["ok"],
        false
    );
    mcp.close();
}

#[test]
fn study_tools_freeze_the_reviewed_revision_and_refuse_stale_execution() {
    let bench = Catalog::new("study");
    for (name, contents) in [
        ("train.study.vrp", "training"),
        ("guard.study.vrp", "protected"),
    ] {
        std::fs::write(bench.folder.join(name), contents).unwrap();
    }
    let opened = client::open_project(&bench.data, Some(bench.folder.clone())).unwrap();
    let mut mcp = bench.mcp();
    let sources = mcp.call("study_sources", json!({}));
    let revision = &sources["revision"];
    assert_eq!(revision, &opened["revision"]["id"]);
    let contract = json!({
        "hypothesis":"Removing ruin improves median distance", "family":"routing",
        "baseline":"stock", "competitor":"other", "judge":"check", "variants":["lean"],
        "versions":{"stock":"a".repeat(64),"other":"b".repeat(64),"check":"c".repeat(64),"lean":"d".repeat(64)},
        "seeds":[17,29,43,61,83], "training":["train.study.vrp"], "protected":["guard.study.vrp"],
        "files":[],
        "budget":{"wall_ms":300000,"cpu_ms":300000,"trial_ms":5000,"threads":1,"memory_mib":512,"disk_mib":100}
    });
    let preview = mcp.call(
        "study_preview",
        json!({"revision":revision,"contract":contract}),
    );
    assert_eq!(preview["study"]["sealed_trials"], 0, "{preview}");
    assert_eq!(preview["study"]["trials"], 30);
    assert!(preview["study"].get("agent_limits").is_none());
    let freeze = json!({"revision":revision,"contract":contract,"review":preview["review"],"request_id":"freeze"});
    let frozen = mcp.call("study_freeze", freeze.clone());
    assert_eq!(frozen["state"], "frozen", "{frozen}");
    assert_eq!(mcp.call("study_freeze", freeze), frozen);
    assert_eq!(
        mcp.call("study_sources", json!({}))["frozen"]["review"],
        frozen["artifact"]
    );
    #[cfg(target_os = "linux")]
    {
        let empty = mcp.call(
            "study_compare",
            json!({"revision":revision,"review":frozen["artifact"],"candidate":"lean"}),
        );
        assert_eq!(empty["attempted"], 0, "{empty}");
        let export = json!({"revision":revision,"review":frozen["artifact"],"candidate":"lean","evidence":empty["evidence"],"request_id":"empty-export"});
        let saved = mcp.call("study_export", export.clone());
        assert_eq!(saved["state"], "report_exported", "{saved}");
        assert_eq!(mcp.call("study_export", export), saved);
        let path = Path::new(saved["path"].as_str().unwrap());
        assert!(path.starts_with(bench.data.join("reports")));
        assert_eq!(
            serde_json::from_slice::<Value>(&std::fs::read(path).unwrap()).unwrap(),
            empty
        );
        assert_eq!(
            empty["comparisons"][0]["exceptions"]
                .as_array()
                .unwrap()
                .len(),
            10
        );
        assert!(empty["comparisons"][0]["median_percent"].is_null());
        let premature = mcp.call("study_evaluate", json!({"revision":revision,"review":frozen["artifact"],"selection":"missing","ordinal":1,"request_id":"reserved-before-freeze"}));
        assert_eq!(premature["code"], "invalid_study", "{premature}");
        let early = mcp.call("study_select", json!({"revision":revision,"review":frozen["artifact"],"candidate":"lean","request_id":"early"}));
        assert_eq!(early["code"], "invalid_study", "{early}");
    }
    #[cfg(target_os = "linux")]
    for op in ["study_trial", "study_run", "study_cancel"] {
        let mut args =
            json!({"revision":revision,"review":frozen["artifact"],"ordinal":2,"request_id":op});
        let expected = if op == "study_cancel" {
            "invalid_study"
        } else {
            "stale_preview"
        };
        assert_eq!(mcp.call(op, args.clone())["code"], expected);
        args["worker"] = json!("/bin/true");
        assert_eq!(mcp.call(op, args)["code"], "invalid_argument");
    }
    mcp.close();
}

/// Exercise the entire Workbench catalog through the same project connection.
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
        json!({"dataset":dataset,"name":"Tools week 2","expected_edit":made["dataset"]["edit_token"],"request_id":"rename"}),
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
    let pair = json!({"runs":[eval["run"]["id"],run]});
    let compared = call("compare", pair.clone());
    assert_eq!(compared, bench.ui("workbench.compare", pair));
    assert!(compared["score_deltas"][1].is_string());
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
    let view = call("view", json!({"dataset":dataset}));
    let mut proposal = json!({"dataset":dataset,"item":item["id"],"lane":view["view"]["model"]["lanes"][1]["id"],"expected_revision":view["revision"]});
    let preview = call("move_preview", proposal.clone());
    proposal["review"] = preview["review"].clone();
    proposal["request_id"] = json!("assign");
    let reassigned = call("move_apply", proposal);
    assert_eq!(reassigned["dataset"]["parent_id"], dataset);
    call(
        "fill_apply",
        json!({"dataset":dataset,"item":item["id"],"value":item["options"][0]["id"],"expected_revision":fill["revision"],"request_id":"place"}),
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
    assert_eq!(
        call(
            "experiment_delete",
            json!({"experiment":experiment,"confirmed":true,"request_id":"delete-matrix"})
        )["deleted"],
        *experiment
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
    for (tool, args) in [
        ("variant_source", json!({"model":model})),
        (
            "variant_create",
            json!({"model":model,"revision":"stock","path":"variant","edits":{},"request_id":"stock-variant"}),
        ),
    ] {
        used.insert(format!("solverforge_studio_{tool}"));
        let refusal = mcp.call(tool, args);
        assert_eq!(refusal["code"], "invalid_argument", "{refusal}");
        assert!(!bench.folder.join("variant").exists());
    }
    used.insert("solverforge_studio_model_remove".to_owned());
    let stock = mcp.call("model_remove", json!({"model":model,"request_id":"rm"}));
    assert_eq!(stock["code"], "stock_model", "{stock}");
    used.insert("solverforge_studio_model_register".to_owned());
    std::fs::create_dir_all(bench.folder.join("crew")).unwrap();
    assert_eq!(
        mcp.call("model_register", json!({"path":"crew","request_id":"reg"}))["code"],
        "not_a_project"
    );
    for (tool, args) in [
        (
            "profile_delete",
            json!({"model":model,"profile":imported["profile"]["id"],"request_id":"pdel"}),
        ),
        (
            "dataset_delete",
            json!({"dataset":patched["dataset"]["id"],"request_id":"ddel"}),
        ),
    ] {
        used.insert(format!("solverforge_studio_{tool}"));
        let reply = mcp.call(tool, args);
        assert_eq!(reply["ok"], true, "{reply}");
    }
    // A deleted demo stays deleted when the catalog is read again.
    let demos = mcp.call("datasets", json!({"model":"task-scheduling"}));
    let demo = &demos["datasets"][0];
    assert_eq!(demo["origin"], "demo", "{demos}");
    let detail = mcp.call("dataset", json!({"dataset":demo["id"]}));
    let gone = mcp.call(
        "dataset_delete",
        json!({"dataset":demo["id"],"expected_deletion":detail["dataset"]["deletion_token"],"request_id":"demo"}),
    );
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
    let advertised: std::collections::BTreeMap<_, _> = listed["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (t["name"].as_str().unwrap().to_owned(), &t["inputSchema"]))
        .filter(|(name, _)| !name.starts_with("solverforge_studio_load_"))
        .filter(|(name, _)| !name.starts_with("solverforge_studio_study_"))
        .collect();
    let ledger: Value =
        toml::from_str(include_str!("../../../docs/studio/parity/ledger.toml")).unwrap();
    let tools = ledger["tool"].as_array().unwrap();
    let studio_only = [
        "view",
        "move_preview",
        "move_apply",
        "variant_source",
        "variant_create",
    ];
    assert_eq!(tools.len() + studio_only.len(), advertised.len());
    for suffix in studio_only {
        let name = format!("solverforge_studio_{suffix}");
        assert!(advertised.contains_key(&name) && used.remove(&name));
    }
    for row in tools {
        let suffix = row["key"]
            .as_str()
            .unwrap()
            .strip_prefix("solverforge_workbench_")
            .unwrap();
        let name = format!("solverforge_studio_{suffix}");
        assert!(used.remove(&name), "missing or duplicate exercise: {name}");
        assert_eq!(row["studio_command"], format!("workbench.{suffix}"));
        let schema = advertised[&name];
        for field in ["required_args", "optional_args"] {
            for arg in row[field].as_array().unwrap() {
                let key = arg.as_str().unwrap().split_whitespace().next().unwrap();
                assert!(schema["properties"].get(key).is_some(), "{name} lost {key}");
                if field == "required_args" {
                    assert!(
                        schema["required"].as_array().unwrap().contains(arg),
                        "{name} must require {key}"
                    );
                }
            }
        }
    }
    assert!(used.is_empty(), "unmapped tools: {used:?}");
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

/// Follow the same build and removal operations as the native client.
#[test]
#[ignore = "builds a custom engine with cargo; make acceptance runs it"]
fn an_agent_builds_and_removes_a_custom_model() {
    let bench = Catalog::new("custom");
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/custom/crew-tasks"),
        &bench.folder.join("crew-tasks"),
    );
    let mut mcp = bench.mcp();
    let started = mcp.call(
        "model_register",
        json!({"path":"crew-tasks","name":"Crew tasks","request_id":"reg"}),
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
    let source = mcp.call("variant_source", json!({"model":model}));
    let file = "src/constraints/spread_hours.rs";
    let original = source["sources"][file].as_str().unwrap();
    let edited = format!("{original}\n");
    let mut args = json!({"model":model,"revision":"stale","edits":{(file):edited},"path":"alternate","request_id":"stale"});
    assert_eq!(mcp.call("variant_create", args.clone())["code"], "stale");
    args["revision"] = source["revision"].clone();
    args["request_id"] = json!("branch");
    let result = mcp.call("variant_create", args.clone());
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(mcp.call("variant_create", args), result);
    assert_eq!(
        std::fs::read_to_string(bench.folder.join("alternate").join(file)).unwrap(),
        edited
    );
    assert_eq!(
        std::fs::read_to_string(bench.folder.join(model).join(file)).unwrap(),
        original
    );
    let removed = mcp.call("model_remove", json!({"model":model,"request_id":"rm"}));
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
