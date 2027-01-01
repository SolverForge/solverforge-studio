//! One-shot CLI and independent owner client sharing one service.
use serde_json::{Value, json};
use std::io::Write;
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

struct Cli {
    data: PathBuf,
    project: String,
}

impl Cli {
    fn new(data: &Path, project: &str) -> Self {
        Self {
            data: data.to_owned(),
            project: project.to_owned(),
        }
    }
    fn command(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_studio-service"));
        cmd.arg("--data-dir").arg(&self.data);
        cmd
    }
    fn catalog(&self) -> Value {
        let result = self.command().arg("catalog").output().unwrap();
        assert!(result.status.success());
        serde_json::from_slice(&result.stdout).unwrap()
    }
    fn call(&self, tool: &str, mut arguments: Value) -> Value {
        if !matches!(
            tool,
            "project_list" | "project_open_folder" | "formulation_list" | "formulation_versions"
        ) && !tool.starts_with("problem_")
            && !self.project.is_empty()
        {
            arguments["project"] = json!(self.project);
        }
        let mut child = self
            .command()
            .args(["call", tool])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(child.stdin.take().unwrap(), "{arguments}").unwrap();
        let output = child.wait_with_output().unwrap();
        let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(output.status.success(), reply["ok"] == true, "{reply}");
        reply
    }
}

#[test]
fn invalid_input_and_retired_server_never_launch_a_service() {
    let data = std::env::temp_dir().join(format!("sf-no-server-{}", std::process::id()));
    let cli = Cli::new(&data, "");
    for args in [
        &["--mcp"][..],
        &["call"],
        &["call", "project_list"],
        &["catalog", "extra"],
    ] {
        assert!(
            !cli.command()
                .args(args)
                .stdin(Stdio::null())
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    assert!(!data.exists());
}

#[test]
fn retrying_a_ui_write_does_not_overwrite_a_later_edit() {
    let bench = Catalog::new("ui-retry");
    let socket = client::ensure_service(&bench.data).unwrap();
    let write = studio_project::RequestId::generate();
    let read = studio_project::RequestId::generate();
    let rename = |name: &str| json!({"id":bench.id,"name":name});
    let send = |name: &str| {
        client::ui_call(&socket, &write, "project.rename", None, None, &rename(name)).unwrap()
    };
    let current = || {
        let list = client::ui_call(&socket, &read, "project.list", None, None, &json!({})).unwrap();
        list["projects"][0]["name"].clone()
    };
    let first = send("First");
    assert_eq!(first["ok"], true, "{first}");
    assert_eq!(current(), "First");
    let second = client::request(&bench.data, "project.rename", None, rename("Second")).unwrap();
    assert_eq!(second["ok"], true, "{second}");
    assert_eq!(send("First"), first);
    assert_eq!(send("Changed")["code"], "conflict");
    assert_eq!(current(), "Second");
}

#[test]
fn a_session_without_a_project_lists_and_opens_projects() {
    let bench = Catalog::new("unbound");
    let cli = Cli::new(&bench.data, "");
    let tools = cli.catalog();
    for tool in tools["tools"].as_array().unwrap() {
        let needs_snapshot = tool["name"].as_str().unwrap().starts_with("check_");
        assert_eq!(
            tool["inputSchema"]["required"]
                .as_array()
                .unwrap()
                .contains(&json!("project")),
            needs_snapshot,
            "{tool}"
        );
    }
    assert_eq!(
        cli.call("check_inspect", json!({}))["code"],
        "missing_project"
    );
    let path = bench.root.join("new");
    std::fs::create_dir(&path).unwrap();
    let args = json!({"path":path,"request_id":"new-folder"});
    let opened = cli.call("project_open_folder", args.clone());
    assert_eq!(opened["ok"], true, "{opened}");
    assert_eq!(cli.call("project_open_folder", args), opened);
    let projects = cli.call("project_list", json!({}));
    assert_eq!(projects["projects"].as_array().unwrap().len(), 2);
    for project in [opened["project"]["id"].clone(), json!(bench.id)] {
        assert_eq!(cli.call("status", json!({"project":project}))["ok"], true);
    }
}

#[test]
fn hermes_can_open_a_folder_with_the_same_path_checks() {
    let bench = Catalog::new("folder-checks");
    let cli = Cli::new(&bench.data, "");
    // Joining onto a verbatim Windows path would erase the parent component.
    let mut parent = bench.folder.as_os_str().to_owned();
    let sep = std::path::MAIN_SEPARATOR;
    parent.push(format!("{sep}..{sep}project"));
    let parent = PathBuf::from(parent);
    assert!(
        parent
            .components()
            .any(|c| c == std::path::Component::ParentDir)
    );
    for (id, path) in [
        ("relative", PathBuf::from("relative")),
        ("missing", bench.root.join("missing")),
        ("service", bench.data.clone()),
        ("parent", parent),
    ] {
        let answer = cli.call("project_open_folder", json!({"request_id":id,"path":path}));
        assert_eq!(answer["ok"], false, "{answer}");
        if id == "parent" {
            assert_eq!(answer["code"], "invalid_path", "{answer}");
        }
    }
    #[cfg(unix)]
    {
        let link = bench.folder.join("escape");
        std::os::unix::fs::symlink(&bench.data, &link).unwrap();
        let via_agent = cli.call(
            "project_open_folder",
            json!({"request_id":"symlink","path":link}),
        );
        let via_desktop = client::open_project(&bench.data, &link).unwrap();
        assert_eq!(via_agent["code"], "protected_path");
        assert_eq!(via_agent["code"], via_desktop["code"]);
    }
    assert_eq!(
        cli.call("project_list", json!({}))["projects"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let plain = cli.call(
        "project_open_folder",
        json!({"request_id":"plain","path":bench.folder}),
    );
    assert_eq!(plain["project"]["id"], bench.id);
    assert_eq!(plain["formulations"], json!(["load.lp"]));
}
#[test]
fn hermes_project_binding_needs_no_studio_grant() {
    let bench = Catalog::new("direct");
    let cli = bench.cli();
    let status = cli.call("status", json!({}));
    assert_eq!(status["status"]["custom_models"]["solverforge"], "0.32.2");
    assert_eq!(status["status"]["custom_models"]["cli"], "4.4.0");
    let list = cli.catalog();
    let tools = list["tools"].as_array().unwrap();
    for suffix in ["solve", "check_inspect", "dataset_delete"] {
        assert!(
            tools.iter().any(|t| t["name"] == suffix),
            "missing {suffix}"
        );
    }
    let models = cli.call("models", json!({}));
    assert!(models["models"].as_array().unwrap().len() >= 4);
}
#[test]
fn disconnect_during_solve_preserves_the_run_and_retries_are_idempotent() {
    let data = std::env::temp_dir().join(format!("sf-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let server = start(&data);
    let project = client::open_sample(&data).unwrap();
    let id = project["project"]["id"].as_str().unwrap();
    let ui = |op: &str, args: Value| client::request(&data, op, Some(id), args).unwrap();
    let card = ui("workbench.model", json!({"model":"employee-scheduling"}));
    let dataset = &card["model"]["datasets"][0]["id"];
    assert!(dataset.is_string(), "{card}");
    let cli = Cli::new(&data, id);
    let solve =
        || json!({"dataset":dataset,"request_id":"first","overrides":{"solve":{"seconds":5}}});
    let mut outside = solve();
    outside["path"] = json!("../protected");
    assert_eq!(cli.call("solve", outside)["code"], "invalid_argument");
    let first = cli.call("solve", solve());
    assert_eq!(first["ok"], true, "{first}");
    let run = &first["run"]["id"];
    assert!(run.is_string());
    assert_eq!(cli.call("solve", solve()), first);
    let socket = client::ensure_service(&data).unwrap();
    let desktop = |seconds| {
        client::call(&socket, &json!({"v":1,"actor":"ui","op":"workbench.solve",
        "project":id,"id":"first","args":{"dataset":dataset,"overrides":{"solve":{"seconds":seconds}}}})).unwrap()
    };
    assert_eq!(desktop(5), first);
    assert_eq!(desktop(4)["code"], "conflict");
    let mut changed = solve();
    changed["overrides"]["solve"]["seconds"] = json!(4);
    assert_eq!(cli.call("solve", changed)["code"], "conflict");
    let rename =
        || json!({"run":run,"label":"Agent draft","expected_label":"","request_id":"name"});
    let native = ui("workbench.run_update", json!({"run":run,"label":"Desktop"}));
    assert_eq!(native["run"]["label"], "Desktop");
    let refused = cli.call("run_update", rename());
    assert_eq!(refused["code"], "stale", "{refused}");
    assert_eq!(
        cli.call("run", json!({"run":run}))["run"]["label"],
        "Desktop"
    );
    let mut reviewed = rename();
    reviewed["expected_label"] = json!("Desktop");
    reviewed["request_id"] = json!("reviewed");
    let saved = cli.call("run_update", reviewed.clone());
    assert_eq!(saved["run"]["label"], "Agent draft");
    assert_eq!(cli.call("run_update", reviewed), saved);
    let fetch = || ui("workbench.run", json!({"run":run}));
    let owner = fetch();
    assert_eq!(owner["run"]["dataset"], *dataset);
    assert!(
        matches!(owner["run"]["status"].as_str(), Some("queued" | "solving")),
        "{owner}"
    );
    let resumed = Cli::new(&data, id);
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
    let cli = bench.cli();
    let model = bench.ui("workbench.model", json!({"model":"employee-scheduling"}));
    let dataset = &model["model"]["datasets"][0]["id"];
    for from_chat in [true, false] {
        let mut args = json!({"dataset":dataset,"overrides":{"solve":{"seconds":60}}});
        let started = if from_chat {
            args["request_id"] = json!("start-from-chat");
            cli.call("solve", args)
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
            cli.call("cancel", json!({"run":run,"request_id":"cancel-from-chat"}))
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
        let readback = cli.call("run", json!({"run":run}));
        for field in ["id", "status", "termination", "finished_at", "plan_digest"] {
            assert_eq!(readback["run"][field], terminal["run"][field]);
        }
    }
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
            .join(format!("sf-cli-{name}-{}", std::process::id()));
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
    fn cli(&self) -> Cli {
        Cli::new(&self.data, &self.id)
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
    let cli = bench.cli();
    let source = cli.call(
        "check_formulation_source",
        json!({"file":"load.lp","line":1}),
    );
    assert_eq!(source["revision"], *rev, "{source}");
    let review =
        json!({"file":"load.lp","mode":"original","revision":rev,"request_id":"cli-original"});
    let original = cli.call("check_formulation_review", review.clone());
    assert_eq!(original["digest"], source["digest"], "{original}");
    assert_eq!(original, cli.call("check_formulation_review", review));
    assert_eq!(
        cli.call("check_formulation_current", json!({"file":"load.lp"}))["report"],
        original["report"]
    );
    let refused = cli.call("check_formulation_save",json!({"file":"load.lp","revision":rev,"request_id":"bad-check","review":"unknown","artifact":original["artifact"],"link_only":true}));
    assert_ne!(refused["ok"], true);
    let parent = &inspected["active"];
    assert_eq!(&cli.call("check_inspect", json!({}))["active"], parent);
    let focus = |entity: &str, plan: &Value, id: &str| json!({"request_id":id,"revision":rev,"parent":plan,"entity":entity});
    let selected = cli.call("check_focus", focus("C-101", parent, "focus"));
    assert_eq!(selected["focus"]["entity"], "C-101", "{selected}");
    assert_eq!(
        cli.call("check_focus", focus("C-101", parent, "focus")),
        selected
    );
    assert_eq!(
        cli.call("check_focus", focus("C-101", &json!("other"), "wrong-plan"))["ok"],
        false
    );
    assert_eq!(
        cli.call("check_focus", focus("apply", parent, "wrong-id"))["code"],
        "unmapped"
    );
    assert_eq!(
        cli.call("check_inspect", json!({}))["focus"]["sequence"],
        selected["sequence"]
    );
    assert_eq!(
        cli.call("check_capture", json!({"request_id":"save","revision":rev}))["ok"],
        true
    );
    let preview = |entity, key| json!({"revision":rev,"item":entity,"destination":"van-2","pins":["C-100"],"parent":parent,"request_id":key});
    assert_eq!(
        cli.call("check_preview", preview("C-100", "locked"))["code"],
        "invalid_argument"
    );
    let first = cli.call("check_preview", preview("C-101", "first"));
    let receipt = |p: &Value, key| json!({"revision":rev,"preview":p["preview"],"digest":p["digest"],"request_id":key});
    assert_eq!(
        &cli.call("check_discard", receipt(&first, "discard"))["digest"],
        parent
    );
    assert_eq!(
        cli.call("check_apply", receipt(&first, "expired"))["code"],
        "stale_preview"
    );
    let second = cli.call("check_preview", preview("C-101", "second"));
    assert_eq!(second["diff"]["plan"]["objective"], 6., "{second}");
    let result = cli.call("check_apply", receipt(&second, "apply"));
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(cli.call("check_apply", receipt(&second, "apply")), result);
    let state = cli.call("check_inspect", json!({}));
    assert_eq!(state["child"], second["diff"]);
    assert_eq!(state["active"], result["digest"]);
    std::fs::write(bench.folder.join("other.lp"), "changed").unwrap();
    client::open_project(&bench.data, &bench.folder).unwrap();
    assert_eq!(
        cli.call("check_preview", preview("C-101", "old-revision"))["code"],
        "stale_preview"
    );
}

#[test]
fn catalog_uses_project_relative_paths_and_shared_file_checks() {
    let bench = Catalog::new("catalog");
    let (data, folder) = (&bench.data, &bench.folder);
    let ui = |op: &str, args: Value| bench.ui(op, args);
    let cli = bench.cli();
    let listed = cli.catalog();
    let names: Vec<&str> = listed["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(names.contains(&"check_focus"));
    assert!(names.contains(&"experiment_plan"));
    assert!(names.contains(&"experiment_final"));
    let catalog: Vec<Value> = serde_json::from_str(include_str!("../src/commands.json")).unwrap();
    let mut expected: Vec<_> = catalog
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    expected.extend([
        "check_inspect",
        "check_focus",
        "check_preview",
        "check_discard",
        "check_apply",
        "check_capture",
        "check_formulation_current",
        "check_formulation_source",
        "check_formulation_review",
        "check_formulation_save",
    ]);
    expected.sort_unstable();
    let mut advertised = names.clone();
    advertised.sort_unstable();
    assert_eq!(advertised, expected);
    assert!(names.contains(&"variant_source"));
    assert!(names.contains(&"variant_review"));
    assert!(names.contains(&"variant_create"));
    assert!(names.contains(&"dataset_patch"));
    assert!(names.contains(&"experiment_create"));

    let created = cli.call(
        "dataset_create",
        json!({"model":"employee-scheduling","demo":"","name":"Agent week","request_id":"make"}),
    );
    assert_eq!(created["ok"], true, "{created}");
    let dataset = created["dataset"]["id"].as_str().unwrap().to_owned();
    let listed = cli.call(
        "datasets",
        json!({"model":"employee-scheduling","query":"Agent week"}),
    );
    assert_eq!(listed["datasets"][0]["id"], dataset, "{listed}");

    let exported = cli.call(
        "export",
        json!({"dataset":dataset,"path":"plan.json","request_id":"out"}),
    );
    assert_eq!(exported["ok"], true, "{exported}");
    assert!(folder.join("plan.json").is_file());
    let source = json!({"model":"employee-scheduling","path":"plan.json"});
    let check = cli.call("dataset_check", source.clone());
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
    let refused = cli.call("dataset_create", save.clone());
    assert_eq!(refused["code"], "stale_preview", "{refused}");
    std::fs::write(folder.join("plan.json"), original).unwrap();
    save["request_id"] = json!("copy");
    let copy = cli.call("dataset_create", save);
    assert_eq!(copy["ok"], true, "{copy}");
    for path in [
        "../escape.json".to_owned(),
        data.join("plan.json").display().to_string(),
    ] {
        let refused = cli.call(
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
        let refused = cli.call(
            "dataset_check",
            json!({"model":"employee-scheduling","path":"link.json"}),
        );
        assert_eq!(refused["code"], "protected_path", "{refused}");
    }

    let deleted = cli.call(
        "dataset_delete",
        json!({"dataset":dataset,"request_id":"remove"}),
    );
    assert_eq!(deleted["ok"], true, "{deleted}");
    assert_eq!(
        ui("workbench.dataset", json!({"dataset":dataset}))["ok"],
        false
    );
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
    let cli = bench.cli();
    let refusal = cli.call("solve", json!({"dataset":dataset,"request_id":"no-worker"}));
    assert_eq!(refusal["code"], "engine_missing", "{refusal}");
    assert!(
        refusal["error"]
            .as_str()
            .unwrap()
            .contains("Reinstall Studio")
    );
    assert_eq!(bench.ui("workbench.runs", args), before);
}
#[test]
fn changed_move_digest_is_refused_without_creating_a_child_on_either_transport() {
    let bench = Catalog::new("changed-review");
    let cli = bench.cli();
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
    let preview = cli.call("move_preview", args.clone());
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
    args["request_id"] = json!("changed-cli");
    let agent = cli.call("move_apply", args);
    assert_eq!(agent["code"], native["code"], "{agent}");
    assert_eq!(bench.ui("workbench.datasets", model), before);
    assert_eq!(bench.ui("workbench.view", json!({"dataset":id})), view);
}
/// Exercise the entire Workbench catalog through the same project connection.
#[test]
fn every_catalog_tool_answers_through_the_adapter() {
    let bench = Catalog::new("tools");
    let cli = bench.cli();
    let mut used = std::collections::BTreeSet::new();
    let mut call = |tool: &str, args: Value| {
        used.insert(tool.to_string());
        let reply = cli.call(tool, args);
        assert_eq!(reply["ok"], true, "{tool}: {reply}");
        reply
    };
    let projects = call("project_list", json!({}));
    assert_eq!(call("problem_list", json!({}))["items"], json!([]));
    let problem = call(
        "problem_create",
        json!({"name":"Coverage","request_id":"create-p"}),
    )["problem"]["id"]
        .clone();
    call(
        "problem_update",
        json!({"name":"Roster","definition":"Every shift staffed","problem":problem,"problem_revision":1,"request_id":"edit-p"}),
    );
    assert_eq!(
        call("problem_get", json!({"problem":problem}))["problem"]["revision"],
        2
    );
    let uses = |reply: Value| {
        reply["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|i| i["linked"] == true)
            .map(|i| i["id"].clone())
            .collect::<Vec<_>>()
    };
    call(
        "problem_link",
        json!({"problem":problem,"kind":"model","target":"employee-scheduling","request_id":"link-p"}),
    );
    assert_eq!(
        uses(call(
            "problem_targets",
            json!({"problem":problem,"kind":"model"})
        )),
        [json!("employee-scheduling")]
    );
    call(
        "problem_prefer",
        json!({"problem":problem,"model":"employee-scheduling","profile":"Standard","request_id":"prefer-p"}),
    );
    call(
        "problem_unlink",
        json!({"problem":problem,"kind":"model","target":"employee-scheduling","request_id":"unlink-p"}),
    );
    assert_eq!(projects["projects"][0]["id"], bench.id);
    let opened = call(
        "project_open_folder",
        json!({"path":bench.folder,"request_id":"open-existing"}),
    );
    assert_eq!(opened["project"]["id"], bench.id);
    let files = call("formulation_list", json!({}));
    let file = &files["items"][0];
    let versions = call("formulation_versions", json!({"formulation":file["id"]}));
    assert_eq!(versions["versions"][0]["digest"], file["digest"]);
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
    let draft = call("run_preview", json!({"dataset":dataset}));
    let eval = call(
        "evaluate",
        json!({"dataset":dataset,"preview_token":draft["preview_token"],"request_id":"eval"}),
    );
    call("dataset_check", json!({"path":"week.json"}));
    call("compatible", json!({"dataset":dataset}));
    let repeat = call(
        "draft_save",
        json!({"from_run":eval["run"]["id"],"request_id":"repeat"}),
    )["draft"]
        .clone();
    assert_eq!(repeat["changes"], json!([]), "{repeat}");
    assert_eq!(call("drafts", json!({}))["drafts"][0]["id"], repeat["id"]);
    let again = call(
        "draft_submit",
        json!({"draft":repeat["id"],"preview_token":repeat["preview"]["preview_token"],"request_id":"again"}),
    );
    assert_eq!(again["run"]["score"], eval["run"]["score"]);
    let unused = call("draft_save", json!({"request_id":"unused"}))["draft"]["id"].clone();
    call(
        "draft_delete",
        json!({"draft":unused,"request_id":"discard"}),
    );
    let inputs = call("related", json!({"kind":"run","id":eval["run"]["id"]}));
    assert_eq!(inputs["items"][0]["revision"], draft["input"]["revision"]);
    call(
        "problem_file",
        json!({"problem":problem,"kind":"run","target":eval["run"]["id"],"request_id":"file-p"}),
    );
    assert_eq!(
        uses(call(
            "problem_targets",
            json!({"problem":problem,"kind":"run"})
        )),
        [eval["run"]["id"].clone()]
    );
    assert_eq!(
        call("problem_activity", json!({"problem":problem}))["items"][0]["id"],
        eval["run"]["id"]
    );
    call(
        "problem_delete",
        json!({"problem":problem,"problem_revision":2,"request_id":"delete-p"}),
    );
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
    // The solver can finish before the judge publishes its verdict. Compare
    // the two transports only once they can read the same settled record.
    loop {
        let reply = bench.ui("workbench.run", json!({"run":run}));
        let record = &reply["run"];
        if record["status"] == "completed" && record["check_pending"] == false {
            assert!(record["judged_score"].is_string(), "{record}");
            assert!(record["judged_feasible"].is_boolean(), "{record}");
            break;
        }
        assert!(start.elapsed().as_secs() < 60, "{record}");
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
    let impact = call("impact", json!({"kind":"experiment","id":experiment}));
    assert!(
        impact["protected_by"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b == "Finding: The final run completed")
    );
    assert!(
        impact["blockers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["kind"] == "experiment" && b["id"] == *experiment)
    );
    let protected = cli.call(
        "experiment_delete",
        json!({"experiment":experiment,"confirmed":true,"request_id":"keep-evidence"}),
    );
    assert_eq!(protected["code"], "in_use");
    assert_eq!(
        call(
            "experiment",
            json!({"experiment":experiment,"include_report":true})
        )["experiment"]["findings"][0]["id"],
        saved["finding_id"]
    );

    // Exercise successful deletion separately, on a matrix with no cited results.
    let disposable = call(
        "experiment_create",
        json!({"budget_wall_s":300,"budget_cpu_s":300,"datasets":[dataset],"profiles":["Standard"],"overrides":{"solve":{"seconds":1}},"request_id":"disposable"}),
    );
    let experiment = &disposable["experiment"]["id"];
    let begin = std::time::Instant::now();
    while call("experiment", json!({"experiment":experiment}))["experiment"]["done"] != true {
        assert!(begin.elapsed().as_secs() < 60);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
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
    let check = cli.call("dataset_check", json!({"model":model,"path":"week.json"}));
    assert!(
        check["size"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["count"] == 50 && s["label"] == "employees"),
        "{check}"
    );
    let frozen = cli.call(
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
    let bad = cli.call(
        "dataset_patch",
        json!({"dataset":dataset,"operations":[{"op":"replace","path":"/nobody/[id=x]/name","value":"y"}],"request_id":"bad"}),
    );
    assert_eq!(bad["ok"], false, "{bad}");
    assert!(!bad["error"].as_str().unwrap().is_empty());
    let text = cli.call(
        "export",
        json!({"dataset":dataset,"path":"week.txt","request_id":"txt"}),
    );
    assert_eq!(text["code"], "invalid_path", "{text}");

    // A stock model cannot go, so there is nothing to ask.
    used.insert("variant_drafts".to_owned());
    assert_eq!(cli.call("variant_drafts", json!({}))["drafts"], json!([]));
    used.insert("variant_draft_discard".to_owned());
    assert_eq!(
        cli.call(
            "variant_draft_discard",
            json!({"id":"missing","request_id":"missing-draft"})
        )["code"],
        "stale"
    );
    for (tool, args) in [
        (
            "variant_draft_save",
            json!({"model":model,"revision":"stock","edits":{},"request_id":"stock-draft"}),
        ),
        ("variant_source", json!({"model":model})),
        (
            "variant_check",
            json!({"model":model,"datasets":["missing"],"request_id":"stock-check"}),
        ),
        (
            "variant_review",
            json!({"model":model,"revision":"stock","edits":{}}),
        ),
        (
            "variant_create",
            json!({"model":model,"revision":"stock","path":"variant","edits":{},"request_id":"stock-variant"}),
        ),
    ] {
        used.insert(tool.to_string());
        let refusal = cli.call(tool, args);
        assert_eq!(refusal["code"], "invalid_argument", "{refusal}");
        assert!(!bench.folder.join("variant").exists());
    }
    used.insert("model_remove".to_owned());
    let stock = cli.call("model_remove", json!({"model":model,"request_id":"rm"}));
    assert_eq!(stock["code"], "stock_model", "{stock}");
    used.insert("model_register".to_owned());
    std::fs::create_dir_all(bench.folder.join("crew")).unwrap();
    assert_eq!(
        cli.call("model_register", json!({"path":"crew","request_id":"reg"}))["code"],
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
        used.insert(tool.to_string());
        let reply = cli.call(tool, args);
        assert_eq!(reply["ok"], true, "{reply}");
    }
    // A deleted demo stays deleted when the catalog is read again.
    let demos = cli.call("datasets", json!({"model":"task-scheduling"}));
    let demo = &demos["datasets"][0];
    assert_eq!(demo["origin"], "demo", "{demos}");
    let detail = cli.call("dataset", json!({"dataset":demo["id"]}));
    let gone = cli.call(
        "dataset_delete",
        json!({"dataset":demo["id"],"expected_deletion":detail["dataset"]["deletion_token"],"request_id":"demo"}),
    );
    assert_eq!(gone["ok"], true, "{gone}");
    let models = cli.call("models", json!({}));
    let card = models["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == "task-scheduling")
        .unwrap();
    assert_eq!(card["datasets"], 0, "{card}");
    let listed = cli.catalog();
    let advertised: std::collections::BTreeMap<_, _> = listed["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (t["name"].as_str().unwrap().to_owned(), &t["inputSchema"]))
        .filter(|(name, _)| !name.starts_with("check_"))
        .collect();
    // The catalog itself is the contract: every advertised tool must have
    // been exercised above, and nothing else may have been.
    for name in advertised.keys() {
        assert!(used.remove(name), "missing or duplicate exercise: {name}");
    }
    assert!(used.is_empty(), "unmapped tools: {used:?}");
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
    let cli = bench.cli();
    let started = cli.call(
        "model_register",
        json!({"path":"crew-tasks","name":"Crew tasks","request_id":"reg"}),
    );
    assert_eq!(started["ok"], true, "{started}");
    let model = "crew-tasks";
    if let Some(build) = started["build"]["id"].as_str() {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1800);
        loop {
            let state = cli.call("model_build", json!({"build":build}));
            match state["build"]["status"].as_str() {
                Some("done") => break,
                Some("failed") => panic!("{state}"),
                _ => {}
            }
            assert!(std::time::Instant::now() < deadline, "{state}");
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    }
    let card = cli.call("model", json!({"model":model}));
    assert_eq!(card["ok"], true, "{card}");
    let source = cli.call("variant_source", json!({"model":model}));
    let file = "src/constraints/spread_hours.rs";
    let original = source["sources"][file].as_str().unwrap();
    let edited = format!("{original}\n");
    let mut args = json!({"model":model,"revision":"stale","edits":{(file):edited},"path":"alternate","request_id":"stale"});
    assert_eq!(cli.call("variant_create", args.clone())["code"], "stale");
    args["revision"] = source["revision"].clone();
    args["request_id"] = json!("branch");
    let review = cli.call(
        "variant_review",
        json!({"model":model,"revision":source["revision"],"edits":args["edits"]}),
    );
    assert_eq!(review["changes"][0]["file"], file, "{review}");
    assert!(!bench.folder.join("alternate").exists());
    let mut save = json!({"model":model,"revision":source["revision"],"edits":args["edits"],"request_id":"draft-1"});
    let first = cli.call("variant_draft_save", save.clone());
    assert!(first["id"].is_string(), "{first}");
    assert_eq!(first, cli.call("variant_draft_save", save.clone()));
    save["request_id"] = json!("draft-2");
    save["id"] = first["id"].clone();
    let next = cli.call("variant_draft_save", save.clone());
    assert_ne!(first["id"], next["id"]);
    save["request_id"] = json!("late");
    assert_eq!(
        cli.call("variant_draft_save", save.clone())["code"],
        "stale"
    );
    let drafts = cli.call("variant_drafts", json!({"model":model}));
    assert_eq!(drafts["drafts"].as_array().unwrap().len(), 1);
    assert_eq!(drafts["drafts"][0]["proposed_by"], "cli");
    assert_eq!(drafts["drafts"][0]["edits"], args["edits"]);
    let discard = json!({"id":next["id"],"request_id":"discard-draft"});
    let removed = cli.call("variant_draft_discard", discard.clone());
    assert_eq!(removed["discarded"], next["id"]);
    assert_eq!(removed, cli.call("variant_draft_discard", discard));
    save.as_object_mut().unwrap().remove("id");
    save["request_id"] = json!("draft-3");
    args["id"] = cli.call("variant_draft_save", save)["id"].clone();
    let result = cli.call("variant_create", args.clone());
    assert_eq!(result["record"]["accepted_by"], "cli", "{result}");
    assert_eq!(
        cli.call("variant_drafts", json!({"model":model}))["drafts"],
        json!([])
    );
    assert_eq!(result["record"]["variant"], review["variant"]);
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(cli.call("variant_create", args), result);
    assert_eq!(
        std::fs::read_to_string(bench.folder.join("alternate").join(file)).unwrap(),
        edited
    );
    assert_eq!(
        std::fs::read_to_string(bench.folder.join(model).join(file)).unwrap(),
        original
    );
    let removed = cli.call("model_remove", json!({"model":model,"request_id":"rm"}));
    assert_eq!(removed["ok"], true, "{removed}");
    assert!(
        bench
            .folder
            .join("crew-tasks/solverforge.app.toml")
            .is_file()
    );
    assert_eq!(cli.call("model", json!({"model":model}))["ok"], false);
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
    let cli = bench.cli();
    let current = cli.call("check_inspect", json!({}));
    assert_eq!(current["ok"], true, "{current}");
    for (destination, cost) in [("Rack Y", 5.), ("Rack Z", 4.)] {
        let preview=cli.call("check_preview",json!({"revision":project["revision"]["id"],"parent":current["active"],"item":"A","destination":destination,"pins":["B","C"],"request_id":format!("move-{cost}")}));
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
}

#[test]
fn native_investigation_refreshes_state_without_reapplying_a_retry() {
    use studio_project::RequestId;
    let bench = Catalog::new("native-view");
    let opened = client::open_sample(&bench.data).unwrap();
    let project = opened["project"]["id"].as_str().unwrap();
    let revision = opened["revision"]["id"].as_str().unwrap();
    let socket = client::ensure_service(&bench.data).unwrap();
    let send = |id: &RequestId, op: &str, body: &Value| {
        client::investigate(&socket, id, project, revision, op, body).unwrap()
    };
    let call = |op: &str, body: &Value| send(&RequestId::generate(), op, body);
    let check = call("check.inspect", &json!({}));
    assert_eq!(check["ok"], true, "{check}");
    let args =
        json!({"parent":check["active"],"item":"C-101","destination":"van-2","pins":["C-100"]});
    let preview = || call("check.preview", &args)["proposal"].clone();
    let receipt = |p: &Value| json!({"preview":p["preview"],"digest":p["digest"]});
    let first = preview();
    assert_eq!(first["diff"]["plan"]["objective"], 6.0, "{first}");
    let cancelled = call("check.discard", &receipt(&first));
    assert_eq!(cancelled["active"], check["active"]);
    let key = RequestId::generate();
    let saved = send(&key, "check.capture", &json!({}));
    assert!(saved["regression"].is_string(), "{saved}");
    let second = preview();
    let applied = call("check.apply", &receipt(&second));
    assert_eq!(
        applied["active"], second["diff"]["plan"]["digest"],
        "{applied}"
    );
    assert_ne!(applied["active"], saved["active"]);
    let retry = send(&key, "check.capture", &json!({}));
    assert_eq!(retry["active"], applied["active"]);
    assert_eq!(retry["regression"], saved["regression"]);
    let stale = call("check.correct_sample", &json!({"regression":"different"}));
    assert_eq!(stale, retry);
    assert!(!client::is_investigation("service.shutdown"));
}

#[test]
fn sample_tools_and_desktop_share_preview_and_child_receipts() {
    let bench = Catalog::new("sample");
    let folder = bench.data.join("projects/van-loading");
    assert!(!folder.exists());
    let cli = Cli::new(&bench.data, "");
    let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples/van-loading")
        .canonicalize()
        .unwrap();
    let opened = cli.call(
        "project_open_folder",
        json!({"path":sample,"request_id":"sample-open"}),
    );
    assert_eq!(opened["ok"], true, "{opened}");
    let project = &opened["project"]["id"];
    let rev = &opened["revision"]["id"];
    let check = cli.call("check_inspect", json!({"project":project}));
    assert_eq!(check["ok"], true, "{check}");
    let args =
        json!({"parent":check["active"],"item":"C-101","destination":"van-2","pins":["C-100"]});
    let agent = |mut args: Value, key: &str| {
        args["project"] = project.clone();
        args["request_id"] = json!(key);
        args["revision"] = rev.clone();
        args
    };
    let preview = cli.call("check_preview", agent(args.clone(), "sample-preview"));
    assert_eq!(preview["diff"]["plan"]["objective"], 6., "{preview}");
    let apply = json!({"preview":preview["preview"],"digest":preview["digest"]});
    let child = cli.call("check_apply", agent(apply.clone(), "sample-apply"));
    assert_eq!(child["ok"], true, "{child}");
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
    let cli = bench.cli();
    let first = cli.call("check_inspect", json!({}));
    let other = cli.call("check_inspect", json!({"file":"other.lp"}));
    assert_eq!(other["dossier"]["file"], "other.lp", "{other}");
    assert_eq!(first["active"], other["active"]);
    let focus = cli.call("check_focus",json!({"file":"other.lp","revision":rev,"parent":other["active"],"entity":"C-101","request_id":"select-other"}));
    assert_eq!(focus["ok"], true, "{focus}");
    let preview=cli.call("check_preview",json!({"file":"other.lp","revision":rev,"parent":other["active"],"item":"C-101","destination":"van-2","pins":["C-100"],"request_id":"other-preview"}));
    assert_eq!(preview["ok"], true, "{preview}");
    let apply = |file, key| json!({"file":file,"revision":rev,"preview":preview["preview"],"digest":preview["digest"],"request_id":key});
    assert_eq!(
        cli.call("check_apply", apply("load.lp", "wrong"))["code"],
        "stale_preview"
    );
    let child = cli.call("check_apply", apply("other.lp", "right"));
    assert_eq!(child["ok"], true, "{child}");
    let untouched = cli.call("check_inspect", json!({"file":"load.lp"}));
    assert_eq!(untouched["active"], first["active"]);
    assert!(untouched["focus"].is_null());
    assert!(untouched["child"].is_null());
    assert_eq!(
        cli.call("check_inspect", json!({"file":"other.lp"}))["active"],
        child["digest"]
    );
}
