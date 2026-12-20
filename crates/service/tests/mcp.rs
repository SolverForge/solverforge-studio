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
    let engine = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../target/workbench/solverforge-workbench{}",
        std::env::consts::EXE_SUFFIX
    ));
    start_with_engine(data, &engine)
}

fn start_with_engine(data: &Path, engine: &Path) -> Server {
    let endpoint = studio_service::ipc::endpoint(data);
    let server = Server(
        Command::new(env!("CARGO_BIN_EXE_studio-service"))
            .arg("--data-dir")
            .arg(data)
            .arg("--socket")
            .arg(&endpoint)
            .env("STUDIO_WORKBENCH_ENGINE", engine)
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
    project: String,
}

impl Mcp {
    fn spawn(data: &Path, project: &str) -> Mcp {
        let mut child = Command::new(env!("CARGO_BIN_EXE_studio-service"))
            .arg("--data-dir")
            .arg(data)
            .arg("--mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        Mcp {
            child,
            output,
            seq: 0,
            project: project.to_owned(),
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
    fn call(&mut self, tool: &str, mut arguments: Value) -> Value {
        if !matches!(tool, "project_list" | "project_open_folder") && !self.project.is_empty() {
            arguments["project"] = json!(self.project);
        }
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
fn a_session_without_a_project_lists_and_opens_projects() {
    let bench = Catalog::new("unbound");
    let mut mcp = Mcp::spawn(&bench.data, "");
    let tools = mcp.rpc("tools/list", json!({}));
    for tool in tools["tools"].as_array().unwrap() {
        let global = matches!(
            tool["name"].as_str(),
            Some("solverforge_studio_project_list" | "solverforge_studio_project_open_folder")
        );
        assert_eq!(
            tool["inputSchema"]["required"]
                .as_array()
                .unwrap()
                .contains(&json!("project")),
            !global,
            "{tool}"
        );
    }
    assert_eq!(
        mcp.call("check_inspect", json!({}))["code"],
        "missing_project"
    );
    let path = bench.root.join("new");
    std::fs::create_dir(&path).unwrap();
    let args = json!({"path":path,"request_id":"new-folder"});
    let opened = mcp.call("project_open_folder", args.clone());
    assert_eq!(opened["ok"], true, "{opened}");
    assert_eq!(mcp.call("project_open_folder", args), opened);
    let projects = mcp.call("project_list", json!({}));
    assert_eq!(projects["projects"].as_array().unwrap().len(), 2);
    for project in [opened["project"]["id"].clone(), json!(bench.id)] {
        assert_eq!(mcp.call("status", json!({"project":project}))["ok"], true);
    }
    mcp.close();
}

#[test]
fn hermes_can_open_a_folder_with_the_same_path_checks() {
    let bench = Catalog::new("folder-checks");
    let mut mcp = Mcp::spawn(&bench.data, "");
    for (id, path) in [
        ("relative", PathBuf::from("relative")),
        ("missing", bench.root.join("missing")),
        ("service", bench.data.clone()),
        ("parent", bench.folder.join("../project")),
    ] {
        let answer = mcp.call("project_open_folder", json!({"request_id":id,"path":path}));
        assert_eq!(answer["ok"], false, "{answer}");
    }
    #[cfg(unix)]
    {
        let link = bench.folder.join("escape");
        std::os::unix::fs::symlink(&bench.data, &link).unwrap();
        let via_agent = mcp.call(
            "project_open_folder",
            json!({"request_id":"symlink","path":link}),
        );
        let via_desktop = client::open_project(&bench.data, &link).unwrap();
        assert_eq!(via_agent["code"], "protected_path");
        assert_eq!(via_agent["code"], via_desktop["code"]);
    }
    assert_eq!(
        mcp.call("project_list", json!({}))["projects"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let plain = mcp.call(
        "project_open_folder",
        json!({"request_id":"plain","path":bench.folder}),
    );
    assert_eq!(plain["project"]["id"], bench.id);
    assert_eq!(plain["formulations"], json!(["load.lp"]));
    mcp.close();
}
#[test]
fn hermes_project_binding_needs_no_studio_grant() {
    let bench = Catalog::new("direct");
    let mut mcp = bench.mcp();
    let status = mcp.call("status", json!({}));
    assert_eq!(status["status"]["custom_models"]["solverforge"], "0.32.2");
    assert_eq!(status["status"]["custom_models"]["cli"], "4.3.1");
    let list = mcp.rpc("tools/list", json!({}));
    let tools = list["tools"].as_array().unwrap();
    for suffix in ["solve", "check_inspect", "dataset_delete"] {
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
    let project = client::open_sample(&data).unwrap();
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
    let socket = client::ensure_service(&data).unwrap();
    let desktop = |seconds| {
        client::call(&socket, &json!({"v":1,"actor":"ui","op":"workbench.solve",
        "project":id,"id":"first","args":{"dataset":dataset,"overrides":{"solve":{"seconds":seconds}}}})).unwrap()
    };
    assert_eq!(desktop(5), first);
    assert_eq!(desktop(4)["code"], "conflict");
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
    let mut resumed = Mcp::spawn(&data, id);
    resumed.rpc("initialize", json!({"protocolVersion":"2025-06-18"}));
    let inspect = || json!({"run":run});
    let current = resumed.call("run", inspect());
    assert_eq!(current["run"]["id"], *run);
    assert_eq!(current["run"]["dataset"], *dataset);
    assert_eq!(current["run"]["label"], "Agent draft");
    assert!(matches!(
        current["run"]["status"].as_str(),
        Some("queued" | "solving" | "completed")
    ));
    let start = std::time::Instant::now();
    loop {
        let result = fetch();
        if !matches!(result["run"]["status"].as_str(), Some("queued" | "solving"))
            && result["run"]["check_pending"] != true
        {
            assert_eq!(result["run"]["status"], "completed", "{result}");
            let final_run = resumed.call("run", inspect());
            assert_eq!(final_run["run"]["judged_score"], final_run["run"]["score"]);
            assert_eq!(
                final_run["run"]["judged_feasible"],
                final_run["run"]["feasible"]
            );
            for key in ["input_digest", "build_digest", "plan_digest"] {
                assert_eq!(final_run["run"][key].as_str().map(str::len), Some(64));
            }
            for key in [
                "id",
                "status",
                "dataset",
                "plan_digest",
                "finished_at",
                "input_digest",
                "build_digest",
                "judged_score",
                "judged_feasible",
            ] {
                assert_eq!(final_run["run"][key], result["run"][key], "{key}");
            }
            resumed.close();
            break;
        }
        assert!(start.elapsed().as_secs() < 60);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    stop(&data, server);
}

#[test]
fn cancellation_crosses_clients_in_both_directions() {
    use std::time::{Duration, Instant};
    let bench = Catalog::new("cross-cancel");
    let mut mcp = bench.mcp();
    let model = bench.ui("workbench.model", json!({"model":"employee-scheduling"}));
    let dataset = &model["model"]["datasets"][0]["id"];
    for from_chat in [true, false] {
        let mut args = json!({"dataset":dataset,"overrides":{"solve":{"seconds":60}}});
        let started = if from_chat {
            args["request_id"] = json!("start-from-chat");
            mcp.call("solve", args)
        } else {
            bench.ui("workbench.solve", args)
        };
        assert_eq!(started["ok"], true, "{started}");
        let run = &started["run"]["id"];
        let fetch = || bench.ui("workbench.run", json!({"run":run}));
        let deadline = Instant::now() + Duration::from_secs(30);
        while fetch()["run"]["status"] == "queued" {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(50));
        }
        let cancelled = if from_chat {
            bench.ui("workbench.cancel", json!({"run":run}))
        } else {
            mcp.call("cancel", json!({"run":run,"request_id":"cancel-from-chat"}))
        };
        assert_eq!(cancelled["ok"], true, "{cancelled}");
        let terminal = loop {
            let current = fetch();
            if current["run"]["status"] != "solving" {
                break current;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(50));
        };
        assert_eq!(terminal["run"]["status"], "incomplete");
        assert_eq!(terminal["run"]["termination"], "cancelled");
        assert_eq!(
            bench.ui("workbench.cancel", json!({"run":run}))["code"],
            "finished"
        );
        let readback = mcp.call("run", json!({"run":run}));
        for field in ["id", "status", "termination", "finished_at", "plan_digest"] {
            assert_eq!(readback["run"][field], terminal["run"][field]);
        }
    }
    mcp.close();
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
            include_str!("../../../samples/van-loading/load.lp"),
        )
        .unwrap();
        std::fs::write(
            folder.join("load.lp.mapping.json"),
            include_str!("../../../samples/van-loading/load.lp.mapping.json"),
        )
        .unwrap();
        let server = start(&data);
        let project = client::open_project(&data, &folder).unwrap();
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
fn check_tools_apply_the_exact_checked_preview_without_a_second_approval() {
    let bench = Catalog::new("load");
    let project = client::open_project(&bench.data, &bench.folder).unwrap();
    let rev = &project["revision"]["id"];
    let socket = client::ensure_service(&bench.data).unwrap();
    let inspected = client::call(&socket, &json!({"v":1,"actor":"ui","op":"check.inspect","id":"inspect","project":bench.id,"expected_revision":rev,"args":{}})).unwrap();
    assert_eq!(inspected["ok"], true, "{inspected}");
    let mut mcp = bench.mcp();
    let parent = &inspected["active"];
    assert_eq!(&mcp.call("check_inspect", json!({}))["active"], parent);
    let focus = |entity: &str, plan: &Value, id: &str| json!({"request_id":id,"revision":rev,"parent":plan,"entity":entity});
    let selected = mcp.call("check_focus", focus("C-101", parent, "focus"));
    assert_eq!(selected["focus"]["entity"], "C-101", "{selected}");
    assert_eq!(
        mcp.call("check_focus", focus("C-101", parent, "focus")),
        selected
    );
    assert_eq!(
        mcp.call("check_focus", focus("C-101", &json!("other"), "wrong-plan"))["ok"],
        false
    );
    assert_eq!(
        mcp.call("check_focus", focus("apply", parent, "wrong-id"))["code"],
        "unmapped"
    );
    assert_eq!(
        mcp.call("check_inspect", json!({}))["focus"]["sequence"],
        selected["sequence"]
    );
    assert_eq!(
        mcp.call("check_capture", json!({"request_id":"save","revision":rev}))["ok"],
        true
    );
    let preview = |entity, key| json!({"revision":rev,"item":entity,"destination":"van-2","pins":["C-100"],"parent":parent,"request_id":key});
    assert_eq!(
        mcp.call("check_preview", preview("C-100", "locked"))["code"],
        "invalid_argument"
    );
    let first = mcp.call("check_preview", preview("C-101", "first"));
    let receipt = |p: &Value, key| json!({"revision":rev,"preview":p["preview"],"digest":p["digest"],"request_id":key});
    assert_eq!(
        &mcp.call("check_discard", receipt(&first, "discard"))["digest"],
        parent
    );
    assert_eq!(
        mcp.call("check_apply", receipt(&first, "expired"))["code"],
        "stale_preview"
    );
    let second = mcp.call("check_preview", preview("C-101", "second"));
    assert_eq!(second["diff"]["plan"]["objective"], 6., "{second}");
    let result = mcp.call("check_apply", receipt(&second, "apply"));
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(mcp.call("check_apply", receipt(&second, "apply")), result);
    let state = mcp.call("check_inspect", json!({}));
    assert_eq!(state["child"], second["diff"]);
    assert_eq!(state["active"], result["digest"]);
    std::fs::write(bench.folder.join("other.lp"), "changed").unwrap();
    client::open_project(&bench.data, &bench.folder).unwrap();
    assert_eq!(
        mcp.call("check_preview", preview("C-101", "old-revision"))["code"],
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
    assert!(names.contains(&"solverforge_studio_check_focus"));
    assert!(names.contains(&"solverforge_studio_experiment_plan"));
    assert!(names.contains(&"solverforge_studio_experiment_final"));
    assert_eq!(names.len(), 52 + study_tools);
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
    let opened = client::open_project(&bench.data, &bench.folder).unwrap();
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

#[test]
fn missing_engine_refuses_solve_before_creating_a_run() {
    let mut bench = Catalog::new("missing-engine");
    let card = bench.ui("workbench.model", json!({"model":"employee-scheduling"}));
    let dataset = &card["model"]["datasets"][0]["id"];
    assert!(dataset.is_string());
    let args = json!({"dataset":dataset});
    let before = bench.ui("workbench.runs", args.clone());
    drop(bench.server.take());
    bench.server = Some(start_with_engine(&bench.data, &bench.root.join("absent")));
    let mut mcp = bench.mcp();
    let refusal = mcp.call("solve", json!({"dataset":dataset,"request_id":"no-worker"}));
    assert_eq!(refusal["code"], "engine_missing", "{refusal}");
    assert!(
        refusal["error"]
            .as_str()
            .unwrap()
            .contains("Reinstall Studio")
    );
    assert_eq!(bench.ui("workbench.runs", args), before);
    mcp.close();
}
#[test]
fn changed_move_digest_is_refused_without_creating_a_child_on_either_transport() {
    let bench = Catalog::new("changed-review");
    let mut mcp = bench.mcp();
    let model = json!({"model":"employee-scheduling"});
    let made = bench.ui(
        "workbench.dataset_create",
        json!({"model":"employee-scheduling","demo":"","name":"Review week"}),
    );
    let id = &made["dataset"]["id"];
    let fill = bench.ui("workbench.fill", json!({"dataset":id,"top":1}));
    let view = bench.ui("workbench.view", json!({"dataset":id}));
    let mut args = json!({"dataset":id,"item":fill["items"][0]["id"],
        "lane":view["view"]["model"]["lanes"][1]["id"],"expected_revision":view["revision"]});
    let preview = mcp.call("move_preview", args.clone());
    let mut digest = preview["review"].as_str().unwrap().to_owned();
    digest.replace_range(..1, if digest.starts_with('0') { "1" } else { "0" });
    args["review"] = json!(digest);
    let before = bench.ui("workbench.datasets", model.clone());
    let socket = client::ensure_service(&bench.data).unwrap();
    let native = client::call(
        &socket,
        &json!({"v":1,"actor":"ui","op":"workbench.move_apply",
        "project":bench.id,"id":"changed-ui","args":args}),
    )
    .unwrap();
    assert_eq!(native["code"], "stale", "{native}");
    args["request_id"] = json!("changed-mcp");
    let agent = mcp.call("move_apply", args);
    assert_eq!(agent["code"], native["code"], "{agent}");
    assert_eq!(bench.ui("workbench.datasets", model), before);
    assert_eq!(bench.ui("workbench.view", json!({"dataset":id})), view);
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
    let projects = call("project_list", json!({}));
    assert_eq!(projects["projects"][0]["id"], bench.id);
    let opened = call(
        "project_open_folder",
        json!({"path":bench.folder,"request_id":"open-existing"}),
    );
    assert_eq!(opened["project"]["id"], bench.id);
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

    let held = call(
        "dataset_patch",
        json!({"dataset":dataset,"operations":[],"name":"Final week","request_id":"hold-copy"}),
    );
    let held = &held["dataset"]["id"];
    call(
        "dataset_update",
        json!({"dataset":held,"held_out":true,"request_id":"hold"}),
    );
    let preview = call(
        "experiment_plan",
        json!({"datasets":[dataset],"profiles":["Standard"],"budget_cpu_s":10,"budget_wall_s":10,"overrides":{"solve":{"seconds":2}}}),
    );
    assert_eq!(preview["plan"]["cpu_s"], 2);
    assert_eq!(preview["plan"]["fits"], true);
    let matrix = call(
        "experiment_create",
        json!({"budget_wall_s":300,"budget_cpu_s":300,"datasets":[dataset,dataset,held],"versions":preview["plan"]["versions"],"name":"Agent trial","overrides":{"solve":{"seconds":2}},"request_id":"matrix"}),
    );
    assert_eq!(
        matrix["experiment"]["versions"],
        preview["plan"]["versions"]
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
        "experiment_final",
        json!({"experiment":experiment,"request_id":"final"}),
    );
    loop {
        let report = call("experiment", json!({"experiment":experiment}));
        if report["experiment"]["done"] == true {
            assert_eq!(report["experiment"]["final"]["cells"][0]["finished"], 1);
            break;
        }
        assert!(begin.elapsed().as_secs() < 60, "{report}");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let preview = call(
        "experiment",
        json!({"experiment":experiment,"include_report":true}),
    );
    let markdown = preview["markdown"].as_str().unwrap();
    assert!(markdown.contains("## Held-out datasets"), "{markdown}");
    let path = bench.folder.join("report.md");
    call(
        "experiment_export",
        json!({"experiment":experiment,"report_digest":preview["report_digest"],"path":path,"request_id":"export-matrix"}),
    );
    assert_eq!(std::fs::read_to_string(path).unwrap(), markdown);
    let saved = call(
        "experiment_save_finding",
        json!({"experiment":experiment,"report_digest":preview["report_digest"],
            "claim":"The final run completed", "conditions":"Held-out dataset with the selected build", "request_id":"finding-matrix"}),
    );
    let updated = call(
        "experiment",
        json!({"experiment":experiment,"include_report":true}),
    );
    assert_eq!(
        updated["experiment"]["findings"][0]["id"],
        saved["finding_id"]
    );
    assert!(
        updated["markdown"]
            .as_str()
            .unwrap()
            .contains("The final run completed")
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
        .filter(|(name, _)| !name.starts_with("solverforge_studio_check_"))
        .filter(|(name, _)| !name.starts_with("solverforge_studio_study_"))
        .collect();
    // The catalog itself is the contract: every advertised tool must have
    // been exercised above, and nothing else may have been.
    for name in advertised.keys() {
        assert!(used.remove(name), "missing or duplicate exercise: {name}");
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

#[test]
fn check_preview_takes_the_destination_from_the_caller() {
    let bench = Catalog::new("rack-choice");
    for (name, bytes) in [
        (
            "packing.lp",
            include_str!("../../../docs/studio/case/packing.lp"),
        ),
        (
            "packing.lp.mapping.json",
            include_str!("../../../docs/studio/case/packing.lp.mapping.json"),
        ),
    ] {
        std::fs::write(bench.folder.join(name), bytes).unwrap();
    }
    std::fs::remove_file(bench.folder.join("load.lp")).unwrap();
    let project = client::open_project(&bench.data, &bench.folder).unwrap();
    let mut mcp = bench.mcp();
    let current = mcp.call("check_inspect", json!({}));
    assert_eq!(current["ok"], true, "{current}");
    for (destination, cost) in [("Rack Y", 5.), ("Rack Z", 4.)] {
        let preview=mcp.call("check_preview",json!({"revision":project["revision"]["id"],"parent":current["active"],"item":"A","destination":destination,"pins":["B","C"],"request_id":format!("move-{cost}")}));
        assert_eq!(preview["ok"], true, "{preview}");
        assert_eq!(preview["diff"]["plan"]["objective"], cost);
        assert_eq!(
            preview["diff"]["plan"]["candidate"]["pins"],
            json!({"B":"Rack X","C":"Rack X"})
        );
        assert_eq!(
            preview["diff"]["plan"]["candidate"]["assignments"]["A"]["normalized"],
            destination
        );
    }
    mcp.close();
}

#[test]
fn sample_tools_and_desktop_share_preview_and_child_receipts() {
    let bench = Catalog::new("sample");
    let folder = bench.data.join("projects/van-loading");
    assert!(!folder.exists());
    let mut mcp = Mcp::spawn(&bench.data, "");
    let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples/van-loading")
        .canonicalize()
        .unwrap();
    let opened = mcp.call(
        "project_open_folder",
        json!({"path":sample,"request_id":"sample-open"}),
    );
    assert_eq!(opened["ok"], true, "{opened}");
    let project = &opened["project"]["id"];
    let rev = &opened["revision"]["id"];
    let check = mcp.call("check_inspect", json!({"project":project}));
    assert_eq!(check["ok"], true, "{check}");
    let args =
        json!({"parent":check["active"],"item":"C-101","destination":"van-2","pins":["C-100"]});
    let agent = |mut args: Value, key: &str| {
        args["project"] = project.clone();
        args["request_id"] = json!(key);
        args["revision"] = rev.clone();
        args
    };
    let preview = mcp.call("check_preview", agent(args.clone(), "sample-preview"));
    assert_eq!(preview["diff"]["plan"]["objective"], 6., "{preview}");
    let apply = json!({"preview":preview["preview"],"digest":preview["digest"]});
    let child = mcp.call("check_apply", agent(apply.clone(), "sample-apply"));
    assert_eq!(child["ok"], true, "{child}");
    mcp.close();
    let socket = client::ensure_service(&bench.data).unwrap();
    let desktop = |op: &str, id: &str, args: Value| {
        client::call(&socket,&json!({"v":1,"actor":"ui","op":op,"project":project,"expected_revision":rev,"id":id,"args":args})).unwrap()
    };
    assert_eq!(desktop("check.preview", "sample-preview", args), preview);
    assert_eq!(desktop("check.apply", "sample-apply", apply), child);
    assert_eq!(
        desktop("check.current", "current", json!({}))["active"],
        child["digest"]
    );
    assert!(!folder.exists());
    let original = client::open_sample(&bench.data).unwrap();
    assert_eq!(original["ok"], true, "{original}");
    assert!(folder.join("optimizer/src/main.rs").is_file());
    assert!(folder.join("Cargo.toml").is_file());
    let file = folder.join("load.lp");
    std::fs::write(&file, "edited").unwrap();
    std::fs::remove_file(folder.join("README.md")).unwrap();
    let reopened = client::open_sample(&bench.data).unwrap();
    assert_eq!(reopened["project"]["id"], original["project"]["id"]);
    assert_ne!(reopened["revision"]["id"], original["revision"]["id"]);
    assert_eq!(std::fs::read_to_string(file).unwrap(), "edited");
    assert!(!folder.join("README.md").exists());
}

#[test]
fn checks_are_scoped_to_the_selected_file_even_for_identical_sources() {
    let bench = Catalog::new("multi-check");
    for suffix in ["", ".mapping.json"] {
        std::fs::copy(
            bench.folder.join(format!("load.lp{suffix}")),
            bench.folder.join(format!("other.lp{suffix}")),
        )
        .unwrap();
    }
    let opened = client::open_project(&bench.data, &bench.folder).unwrap();
    let rev = &opened["revision"]["id"];
    let mut mcp = bench.mcp();
    let first = mcp.call("check_inspect", json!({}));
    let other = mcp.call("check_inspect", json!({"file":"other.lp"}));
    assert_eq!(other["dossier"]["file"], "other.lp", "{other}");
    assert_eq!(first["active"], other["active"]);
    let focus = mcp.call("check_focus",json!({"file":"other.lp","revision":rev,"parent":other["active"],"entity":"C-101","request_id":"select-other"}));
    assert_eq!(focus["ok"], true, "{focus}");
    let preview=mcp.call("check_preview",json!({"file":"other.lp","revision":rev,"parent":other["active"],"item":"C-101","destination":"van-2","pins":["C-100"],"request_id":"other-preview"}));
    assert_eq!(preview["ok"], true, "{preview}");
    let apply = |file, key| json!({"file":file,"revision":rev,"preview":preview["preview"],"digest":preview["digest"],"request_id":key});
    assert_eq!(
        mcp.call("check_apply", apply("load.lp", "wrong"))["code"],
        "stale_preview"
    );
    let child = mcp.call("check_apply", apply("other.lp", "right"));
    assert_eq!(child["ok"], true, "{child}");
    let untouched = mcp.call("check_inspect", json!({"file":"load.lp"}));
    assert_eq!(untouched["active"], first["active"]);
    assert!(untouched["focus"].is_null());
    assert!(untouched["child"].is_null());
    assert_eq!(
        mcp.call("check_inspect", json!({"file":"other.lp"}))["active"],
        child["digest"]
    );
    mcp.close();
}
