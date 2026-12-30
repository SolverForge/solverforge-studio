//! S04 acceptance: the engine drives the whole flow for every
//! stock model — describe → demo → evaluate → solve → explain → export —
//! plus the behaviors the catalog calls out: cancel keeps the best plan, a
//! dead worker is reported instead of solving forever, unknown models and
//! constraints are refused with their codes, runs survive a service reopen.

#[path = "workbench/drafts.rs"]
mod drafts;
#[path = "workbench/maps.rs"]
mod maps;

use serde_json::{Value, json};
use std::time::{Duration, Instant};
use studio_service::dispatch::{Command, Service};

const ENGINE: &str = if cfg!(windows) {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../target/workbench/solverforge-workbench.exe"
    )
} else {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../target/workbench/solverforge-workbench"
    )
};

const MODELS: [&str; 4] = [
    "employee-scheduling",
    "task-scheduling",
    "pickup-delivery-routing",
    "field-service-routing",
];

/// Time limit for each stock model's full-matrix solve. The engine runs in a
/// one-core scope, and construction of the largest stock dataset (task
/// scheduling's "Factory week") needs more than 10 s of one laptop core.
const MATRIX_SECONDS: u64 = 30;

/// `STUDIO_WORKBENCH_ENGINE` is process-global: tests that point it
/// anywhere unusual hold this lock for their whole run.
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Fixture {
    _guard: std::sync::MutexGuard<'static, ()>,
    dir: std::path::PathBuf,
    service: Service,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

fn cmd(id: &str, op: &str, args: serde_json::Value) -> Command {
    Command {
        v: 1,
        id: id.into(),
        project: None,
        expected_revision: None,
        op: op.into(),
        args,
        actor: "ui".into(),
    }
}

fn fixture(name: &str) -> Fixture {
    let guard = ENV_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    // SAFETY: test setup, before any service touches the variable; the
    // ENV_LOCK keeps tests from racing on it.
    unsafe { std::env::set_var("STUDIO_WORKBENCH_ENGINE", ENGINE) };
    // Cargo's per-target temp dir: exports refuse hidden directories, and
    // the system temp dir may sit under one.
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("studio-workbench-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let service = Service::open(&dir).unwrap();
    Fixture {
        _guard: guard,
        dir,
        service,
    }
}

impl Fixture {
    /// Where exports go: beside the service's data, which refuses them.
    fn exports(&self) -> std::path::PathBuf {
        let dir = self.dir.with_extension("exports");
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn call(&mut self, id: &str, op: &str, args: serde_json::Value) -> Value {
        let out = self.service.dispatch(&cmd(id, op, args));
        assert_eq!(out["ok"], true, "{op} -> {out}");
        out
    }

    fn first_demo_dataset(&mut self, model: &str) -> String {
        let datasets =
            self.call("m", "workbench.model", json!({"model": model}))["model"]["datasets"]
                .as_array()
                .cloned()
                .unwrap_or_default();
        if datasets.is_empty() {
            panic!("no demo dataset seeded for {model}: {datasets:?}");
        }
        datasets[0]["id"].as_str().unwrap().to_string()
    }

    fn wait_finished(&mut self, run: &str, timeout: Duration) -> Value {
        let start = Instant::now();
        loop {
            let run = self
                .service
                .dispatch(&cmd("r", "workbench.run", json!({"run": run})))["run"]
                .clone();
            if !matches!(run["status"].as_str(), Some("queued") | Some("solving")) {
                return run;
            }
            assert!(start.elapsed() < timeout, "{run}: still solving");
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn points(&mut self, run: &str) -> usize {
        self.service
            .dispatch(&cmd("p", "workbench.run", json!({"run": run})))["run"]["points"]
            .as_array()
            .unwrap()
            .len()
    }
}

fn code(out: &Value) -> &str {
    out["code"].as_str().unwrap_or("ok")
}

#[test]
fn unknown_actions_and_non_object_bodies_are_refused_before_dispatch() {
    let mut f = fixture("action-body");
    for (op, args, code) in [
        ("workbench.nope", json!({}), "unknown_op"),
        (
            "workbench.solve",
            json!(["not", "an", "object"]),
            "invalid_argument",
        ),
        ("workbench.runs", json!(null), "invalid_argument"),
        ("workbench.export", json!("path"), "invalid_argument"),
    ] {
        let reply = f.service.dispatch(&cmd("action", op, args));
        assert_eq!(reply["ok"], false, "{op}");
        assert_eq!(reply["code"], code, "{op}: {reply}");
    }
    assert_eq!(
        f.call("action", "workbench.runs", json!({}))["runs"],
        json!([])
    );
}

#[test]
fn move_requires_the_reviewed_roster_and_creates_only_one_child() {
    let mut f = fixture("move");
    let dataset = f.first_demo_dataset("employee-scheduling");
    let source = json!({"dataset":dataset});
    let view = f.call("start", "workbench.view", source.clone());
    let lanes = view["view"]["model"]["lanes"].as_array().unwrap();
    let open = lanes.iter().find(|row| row["id"] == "open").unwrap();
    let targets: Vec<_> = lanes.iter().filter(|row| row["id"] != "open").collect();
    let mut args = json!({"dataset":dataset,"item":open["items"][0]["id"],"lane":targets[0]["id"],"expected_revision":view["revision"]});
    let preview = f.call("preview", "workbench.move_preview", args.clone());
    assert!(preview["move"]["score"].is_string());
    assert!(preview["move"]["changes"].is_array());
    args["review"] = preview["review"].clone();
    let mut stale = args.clone();
    stale["lane"] = targets[1]["id"].clone();
    assert_eq!(
        f.service
            .dispatch(&cmd("changed", "workbench.move_apply", stale))["code"],
        "stale"
    );
    let mut old = args.clone();
    old["expected_revision"] = json!("stale");
    assert_eq!(
        f.service.dispatch(&cmd("old", "workbench.move_apply", old))["code"],
        "stale"
    );
    let problem =
        f.call("owner", "problem.create", json!({"name":"Roster"}))["problem"]["id"].clone();
    args["problem"] = problem.clone();
    args["problem_revision"] = json!(1);
    let result = f.call("apply", "workbench.move_apply", args.clone());
    let targets = f.call(
        "linked",
        "problem.targets",
        json!({"problem":problem,"kind":"dataset"}),
    );
    assert!(
        targets["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["id"] == result["dataset"]["id"] && d["linked"] == true)
    );
    assert_eq!(
        result,
        f.call("apply", "workbench.move_apply", args.clone())
    );
    assert_eq!(
        view["revision"],
        f.call("parent", "workbench.view", source)["revision"]
    );
    let child = f.call(
        "child",
        "workbench.view",
        json!({"dataset":result["dataset"]["id"]}),
    );
    let lane = child["view"]["model"]["lanes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == args["lane"])
        .unwrap();
    assert!(
        lane["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["id"] == args["item"])
    );
}

#[test]
fn explanations_never_replay_write_receipts_or_create_new_ones() {
    let mut f = fixture("explain-reads");
    let dataset = f.first_demo_dataset("employee-scheduling");
    let project = f.call(
        "open",
        "project.create",
        json!({"name":"Roster","data_dir":f.dir.join("roster")}),
    );
    let mut write = cmd("evaluate", "workbench.evaluate", json!({"dataset":dataset}));
    write.project = Some(serde_json::from_value(project["project"]["id"].clone()).unwrap());
    write.actor = "cli".into();
    let receipt = f.service.dispatch(&write);
    let id = receipt["run"]["id"].as_str().expect("evaluation run");
    assert_eq!(receipt["run"]["submitted_by"], "cli");
    assert_eq!(
        receipt["run"]["submitted_project"],
        project["project"]["id"]
    );
    let finished = f.wait_finished(id, Duration::from_secs(30));
    assert_eq!(finished["status"], "completed");
    let mut read = cmd("evaluate", "workbench.explain", json!({"run":id}));
    read.project = write.project.clone();
    let native = f.service.dispatch(&read);
    assert_eq!(native["run_id"], id);
    read.actor = write.actor.clone();
    assert_eq!(f.service.dispatch(&read), native);
    f.service = Service::open(&f.dir).unwrap();
    read.args["constraint"] = finished["analysis"][0]["name"].clone();
    let runs = f.call("history", "workbench.runs", json!({}));
    assert_eq!(runs["runs"][0]["project_name"], "Roster");
    assert_eq!(runs["runs"][0]["submitted_by"], "cli");
    let filtered = f.service.dispatch(&read);
    assert_eq!(filtered["constraints"].as_array().unwrap().len(), 1);
    assert_eq!(filtered["constraints"][0]["name"], read.args["constraint"]);
    let rule = &filtered["constraints"][0];
    assert_eq!(rule["match_count"], 426);
    assert_eq!(rule["recorded_count"], 100);
    assert_eq!(rule["matches"].as_array().unwrap().len(), 20);
    read.args = json!({"run":id,"entity":"early","limit":1});
    let by_shift = f.service.dispatch(&read);
    assert_eq!(by_shift["partial"], true);
    let subset = &by_shift["constraints"][0];
    assert_eq!(subset["recorded_count"], 100);
    assert!(subset["matching_count"].as_u64().unwrap() > 1);
    assert_eq!(subset["matches"].as_array().unwrap().len(), 1);
    read.args = json!({"run":id,"entity":"no-such-shift"});
    let absent = f.service.dispatch(&read);
    assert_eq!(absent["partial"], true);
    assert_eq!(absent["constraints"], json!([]));
    assert_eq!(f.service.dispatch(&write), receipt);
    let db = rusqlite::Connection::open(f.dir.join("service.db")).unwrap();
    let count: i64 = db
        .query_row(
            "SELECT count(*) FROM receipts WHERE project_id=?1",
            [write.project.unwrap().0],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);
}

#[test]
fn watch_reports_each_transition_once_per_window_even_when_scores_repeat() {
    let mut f = fixture("watch");
    let dataset = f.first_demo_dataset("employee-scheduling");
    let db = rusqlite::Connection::open(f.dir.join("service.db")).unwrap();
    let mut poll = |cursor: &Value| f.call("watch", "workbench.watch", json!({"cursor":cursor}));
    let idle = poll(&json!({}));
    assert_eq!(idle["events"], json!([]));
    assert_eq!(idle["busy"], false);
    db.execute("INSERT INTO wb_runs(id,dataset,model,status,created_at) VALUES ('r',?1,'employee-scheduling','queued','1')", [dataset]).unwrap();
    let queued = poll(&idle["cursor"]);
    assert_eq!(queued["status"]["queued"], 1);
    assert_eq!(queued["events"][0]["status"], "queued");
    assert_eq!(poll(&idle["cursor"]), queued);
    assert_eq!(poll(&queued["cursor"])["events"], json!([]));
    db.execute_batch(
        "UPDATE wb_runs SET status='solving',score='0hard/-1soft' WHERE id='r';
        INSERT INTO wb_run_points(run,elapsed_ms,score) VALUES ('r',1,'0hard/-1soft');
        INSERT INTO wb_builds(id,model,name,path,status,phase,compiled,total,created_at)
        VALUES ('b','crew','Crew','/crew','building','Compiling',3,90,'1');",
    )
    .unwrap();
    let working = poll(&queued["cursor"]);
    assert_eq!(working["status"]["solving"], 1);
    assert_eq!(working["events"][0]["points"], 1);
    assert_eq!(working["events"][1]["compiled"], 3);
    db.execute_batch(
        "INSERT INTO wb_run_points(run,elapsed_ms,score) VALUES ('r',2,'0hard/-1soft');",
    )
    .unwrap();
    let point = poll(&working["cursor"]);
    assert_eq!(point["events"].as_array().unwrap().len(), 1);
    assert_eq!(point["events"][0]["points"], 2);
    assert_eq!(point["events"][0]["score"], working["events"][0]["score"]);
    db.execute_batch("UPDATE wb_runs SET status='completed' WHERE id='r'; UPDATE wb_builds SET compiled=4 WHERE id='b';").unwrap();
    let building = poll(&point["cursor"]);
    assert_eq!(building["events"].as_array().unwrap().len(), 2);
    assert_eq!(building["events"][0]["finished"], true);
    assert_eq!(building["events"][0]["id"], "r");
    assert_eq!(building["events"][1]["compiled"], 4);
    db.execute_batch("UPDATE wb_builds SET status='done' WHERE id='b';")
        .unwrap();
    let done = poll(&building["cursor"]);
    assert_eq!(done["busy"], false);
    assert_eq!(
        done["events"],
        json!([{"kind":"build","model":"crew","id":"b","finished":true}])
    );
    let settled = poll(&done["cursor"]);
    assert_eq!(settled["events"], json!([]));
    assert_eq!(settled["busy"], false);

    // A rebuild that starts and finishes between two polls is still reported.
    db.execute_batch(
        "INSERT INTO wb_builds(id,model,name,path,status,phase,compiled,total,created_at,finished_at)
        VALUES ('b2','crew','Crew','/crew','done','Ready',90,90,'2','3');",
    )
    .unwrap();
    let quick = poll(&settled["cursor"]);
    assert_eq!(
        quick["events"],
        json!([{"kind":"build","model":"crew","id":"b2","finished":true}])
    );
    assert_eq!(quick["busy"], false);
    assert_eq!(poll(&quick["cursor"])["events"], json!([]));
}

#[test]
fn opening_a_held_out_dataset_is_recorded() {
    let mut f = fixture("held-out");
    let first = f.first_demo_dataset("employee-scheduling");
    let copy = f.call(
        "copy",
        "workbench.dataset_patch",
        json!({"dataset":first,"operations":[],"name":"Final week"}),
    );
    let id = &copy["dataset"]["id"];
    let marked = f.call(
        "mark",
        "workbench.dataset_update",
        json!({"dataset":id,"held_out":true}),
    );
    assert_eq!(marked["dataset"]["held_out"], true);
    let args = json!({"datasets":[first,id],"profiles":["Standard"],"budget_cpu_s":120,"budget_wall_s":120,"overrides":{"solve":{"seconds":1}}});
    let plan = f.call("plan", "workbench.experiment_plan", args);
    assert_eq!(plan["plan"]["held_out_count"], 1);
    assert_eq!(plan["plan"]["runs"], 1);
    let db = rusqlite::Connection::open(f.dir.join("service.db")).unwrap();
    let access = || {
        db.query_row(
            "SELECT held_out_opened_at FROM wb_datasets WHERE id=?1",
            [id.as_str().unwrap()],
            |r| r.get::<_, Option<String>>(0),
        )
        .unwrap()
    };
    assert_eq!(access(), None);
    let opened = f.call(
        "open",
        "workbench.dataset",
        json!({"dataset":id,"include_plan":true}),
    );
    assert!(opened["dataset"]["held_out_opened_at"].is_string());
    assert_eq!(opened["dataset"]["held_out_opened_at"], json!(access()));
}
#[test]
fn held_out_datasets_run_only_in_the_final_run() {
    let mut f = fixture("held-final");
    let first = f.first_demo_dataset("employee-scheduling");
    let copy = f.call(
        "copy",
        "workbench.dataset_patch",
        json!({"dataset":first,"operations":[],"name":"Final week"}),
    );
    let id = &copy["dataset"]["id"];
    let marked = f.call(
        "mark",
        "workbench.dataset_update",
        json!({"dataset":id,"held_out":true}),
    );
    assert_eq!(marked["dataset"]["held_out"], true);
    let args = json!({"datasets":[first,id],"profiles":["Standard"],"budget_cpu_s":120,"budget_wall_s":120,"overrides":{"solve":{"seconds":1}}});
    let created = f.call("create", "workbench.experiment_create", args);
    let args = json!({"experiment":created["experiment"]["id"]});
    let wait = |f: &mut Fixture| {
        let start = Instant::now();
        loop {
            let result = f.call("poll", "workbench.experiment", args.clone());
            assert_eq!(result["experiment"]["judge_errors"], json!([]));
            if result["experiment"]["done"] == true {
                return result;
            }
            assert!(start.elapsed().as_secs() < 30, "{result}");
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    let before = wait(&mut f);
    for (key, dataset, count) in [("working", json!(first), 1), ("reserved", id.clone(), 0)] {
        let blocked = f.service.dispatch(&cmd(
            key,
            "workbench.dataset_delete",
            json!({"dataset":dataset,"confirmed":true,"expected_runs":count}),
        ));
        assert_eq!(blocked["code"], "in_use", "{blocked}");
        let detail = f.call(
            "dependencies",
            "workbench.dataset",
            json!({"dataset":dataset}),
        );
        assert_eq!(
            detail["dataset"]["protected_by"][0],
            format!(
                "Experiment: {}",
                before["experiment"]["name"].as_str().unwrap()
            )
        );
    }
    let edit = f.service.dispatch(&cmd(
        "edit-reserved",
        "workbench.dataset_patch",
        json!({"dataset":id,"in_place":true}),
    ));
    assert_eq!(edit["code"], "in_use", "{edit}");
    let version = &before["experiment"]["versions"][0];
    assert_eq!(version["model"], "employee-scheduling");
    assert_eq!(version["profile"], "employee-scheduling-standard");
    assert_eq!(version["build"].as_str().unwrap().len(), 64);
    assert!(before["experiment"]["final_run_at"].is_null());
    let key = id.as_str().unwrap();
    assert_eq!(before["experiment"]["dataset_names"][key], "Final week");
    assert_eq!(before["experiment"]["held_out_runs"][key], 0);
    assert_eq!(before["experiment"]["cells"].as_array().unwrap().len(), 1);
    assert_eq!(before["experiment"]["cells"][0]["dataset_id"], first);
    f.call(
        "release",
        "workbench.dataset_update",
        json!({"dataset":id,"held_out":false}),
    );
    assert_eq!(
        f.service
            .dispatch(&cmd("stale", "workbench.experiment_final", args.clone()))["code"],
        "stale_experiment"
    );
    f.call(
        "restore",
        "workbench.dataset_update",
        json!({"dataset":id,"held_out":true}),
    );
    let db = rusqlite::Connection::open(f.dir.join("service.db")).unwrap();
    db.execute("UPDATE wb_experiments SET budget_cpu_s=charged_cpu_s", [])
        .unwrap();
    assert_eq!(
        f.service
            .dispatch(&cmd("spent", "workbench.experiment_final", args.clone()))["code"],
        "budget_spent"
    );
    assert!(wait(&mut f)["experiment"]["final_run_at"].is_null());
    db.execute("UPDATE wb_experiments SET budget_cpu_s=120", [])
        .unwrap();
    let receipt = f.call("final", "workbench.experiment_final", args.clone());
    let after = wait(&mut f);
    let e = &after["experiment"];
    assert!(e["final_run_at"].is_string());
    assert_eq!(e["held_out_runs"][key], 1);
    assert_eq!(e["final"]["versions"], before["experiment"]["versions"]);
    assert_eq!(e["cells"], before["experiment"]["cells"]);
    assert_eq!(e["final"]["cells"][0]["dataset_id"], *id);
    assert_eq!(e["final"]["cells"][0]["finished"], 1);
    assert_eq!(e["members"][1]["held"], true);
    assert_eq!(e["members"][1]["verified"], true);
    assert_eq!(e["budget"]["spent_cpu_s"], 2);
    f.service = Service::open(&f.dir).unwrap();
    assert_eq!(
        f.call("final", "workbench.experiment_final", args.clone()),
        receipt
    );
    assert_eq!(
        f.service
            .dispatch(&cmd("again", "workbench.experiment_final", args))["code"],
        "already_final"
    );
    assert_eq!(
        f.call("usage", "workbench.dataset", json!({"dataset":id}))["dataset"]["held_out_runs"],
        1
    );
}
#[test]
fn a_busy_writer_does_not_stop_the_engine_from_returning_its_plan() {
    let mut f = fixture("writer-backpressure");
    let dataset = f.first_demo_dataset("employee-scheduling");
    let created = f.call(
        "create",
        "workbench.experiment_create",
        json!({"budget_wall_s":60,"budget_cpu_s":2,"datasets":[dataset],"profiles":["Standard"],"overrides":{"solve":{"seconds":2}}}),
    );
    let db = rusqlite::Connection::open(f.dir.join("service.db")).unwrap();
    let start = Instant::now();
    loop {
        let ready: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM wb_runs WHERE initial_score IS NOT NULL AND status='solving')", [], |row| row.get(0)).unwrap();
        if ready {
            break;
        }
        assert!(start.elapsed().as_secs() < 15);
        std::thread::sleep(Duration::from_millis(5));
    }
    // Hold the writer past the engine watchdog, within the experiment deadline.
    db.execute_batch("BEGIN IMMEDIATE").unwrap();
    std::thread::sleep(Duration::from_secs(9));
    db.execute_batch("COMMIT").unwrap();
    loop {
        let result = f.call(
            "poll",
            "workbench.experiment",
            json!({"experiment":created["experiment"]["id"]}),
        );
        let e = &result["experiment"];
        if e["done"] == true {
            assert_eq!(e["cells"][0]["finished"], 1, "{}", e["statuses"]);
            break;
        }
        assert!(start.elapsed().as_secs() < 45, "{e}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn experiment_runs_in_parallel_within_its_budget() {
    let mut f = fixture("matrix-repeats");
    let status = f.call("slots", "workbench.status", json!({}));
    let slots = status["status"]["parallel_solves"].as_u64().unwrap();
    assert_eq!(
        slots,
        std::thread::available_parallelism().unwrap().get() as u64
    );
    let mut peak = 0;
    let model = "employee-scheduling";
    let first = f.first_demo_dataset(model);
    let second = f.call(
        "second",
        "workbench.dataset_patch",
        json!({"dataset":first,"operations":[],"name":"Second week"}),
    );
    let variant = f.call(
        "variant",
        "workbench.profile_save",
        json!({"model":model,"name":"Variant","copy_from":"Standard"}),
    );
    let created=f.call("admit","workbench.experiment_create",json!({"budget_wall_s":300,"budget_cpu_s":16,"datasets":[first,second["dataset"]["id"]],"profiles":["Standard",variant["profile"]["id"]],"repeats":2,"overrides":{"solve":{"seconds":2}}}));
    let start = Instant::now();
    let report = loop {
        let report = f.call(
            "watch",
            "workbench.experiment",
            json!({"experiment":created["experiment"]["id"]}),
        );
        let e = &report["experiment"];
        assert_eq!(e["judge_errors"], json!([]));
        let active = e["statuses"]["solving"].as_u64().unwrap_or(0);
        peak = peak.max(active);
        assert!(active <= slots);
        assert!(
            e["budget"]["spent_cpu_s"].as_u64().unwrap()
                + e["budget"]["reserved_cpu_s"].as_u64().unwrap()
                <= 16
        );
        if e["done"] == true {
            break e.clone();
        }
        assert!(start.elapsed().as_secs() < 120, "{report}");
        std::thread::sleep(Duration::from_millis(200));
    };
    assert!(
        peak >= slots.min(2),
        "expected concurrent runs when cores permit"
    );
    assert_eq!(report["budget"]["spent_cpu_s"], 16);
    assert_eq!(report["ranking"].as_array().unwrap().len(), 2);
    if report["statuses"]["completed"] != 8 {
        for cell in report["cells"].as_array().unwrap() {
            for id in cell["run_ids"].as_array().unwrap() {
                let result = f.call("diagnose", "workbench.run", json!({"run":id}));
                let run = &result["run"];
                eprintln!(
                    "{id}: {} {} {}",
                    run["status"], run["error"], run["termination"]
                );
            }
        }
    }
    assert_eq!(
        report["ranking"][0]["finished"], 4,
        "{}",
        report["statuses"]
    );
    let cells = report["cells"].as_array().unwrap();
    assert_eq!(cells.len(), 4);
    let mut seen = std::collections::BTreeSet::new();
    for cell in cells {
        assert_eq!(cell["finished"], 2, "{cell}");
        assert_eq!(cell["best"]["score"], cell["median"]);
        if cell["column"] == 1 {
            assert_eq!(cell["paired"]["planned"], 2);
            assert_eq!(cell["paired"]["matched"], 2, "{cell}");
            assert!(cell["paired"]["minimum"].is_string());
            assert!(cell["paired"]["maximum"].is_string());
        }
        for (i, sample) in cell["samples"].as_array().unwrap().iter().enumerate() {
            assert_eq!(sample["run_id"], cell["run_ids"][1 - i]);
            assert_eq!(sample["repeat"], i + 1);
            assert!(sample["elapsed_ms"].is_number(), "{sample}");
            assert!(sample["unassigned"].is_u64(), "{sample}");
            assert!(
                sample["checked_plan_ms"].as_u64().unwrap()
                    <= sample["elapsed_ms"].as_u64().unwrap()
            );
            assert_eq!(sample["frontier"].is_boolean(), sample["feasible"] == true);
            if cell["profile_id"] != report["profiles"][0] {
                assert!(sample["delta"].is_string(), "{sample}");
            }
        }
        for id in cell["run_ids"].as_array().unwrap() {
            assert!(seen.insert(id.as_str().unwrap()));
            let reply = f.call("detail", "workbench.run", json!({"run":id}));
            let run = &reply["run"];
            assert_eq!(run["dataset"], cell["dataset_id"]);
            assert_eq!(run["profile"], cell["profile_id"]);
            let sample = cell["samples"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["run_id"] == *id)
                .unwrap();
            let stats = &sample["search"];
            for key in [
                "moves_per_second",
                "improvements_per_second",
                "first_feasible_ms",
            ] {
                assert_eq!(stats[key], run["telemetry"][key]);
            }
            assert!(stats["improvements_per_second"].is_number(), "{stats}");
            assert_eq!(
                stats["phases"][0]["elapsed_ms"],
                run["telemetry"]["phases"][0]["elapsed_ms"]
            );
            assert_eq!(
                stats["selectors"][0]["rejected"],
                run["telemetry"]["selectors"][0]["moves_acceptor_rejected"]
            );
            assert_eq!(run["score"], run["judged_score"]);
        }
    }
    assert_eq!(seen.len(), 8);
    let mut worker = rusqlite::Connection::open(f.dir.join("service.db")).unwrap();
    let _writing = worker
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .unwrap();
    let snapshot = f.call(
        "watch",
        "workbench.experiment",
        json!({"experiment":created["experiment"]["id"]}),
    );
    assert_eq!(snapshot["experiment"], report);
}

#[test]
fn restart_recovers_evaluation_without_running_search_again() {
    let mut f = fixture("judge-recovery");
    let dataset = f.first_demo_dataset("employee-scheduling");
    let created = f.call(
        "create",
        "workbench.experiment_create",
        json!({"budget_wall_s":300,"budget_cpu_s":300,"datasets":[dataset],"profiles":["Standard"],"overrides":{"solve":{"seconds":2}}}),
    );
    let args = json!({"experiment":created["experiment"]["id"]});
    let wait = |f: &mut Fixture| {
        let start = Instant::now();
        loop {
            let result = f.call("poll", "workbench.experiment", args.clone());
            assert_eq!(result["experiment"]["judge_errors"], json!([]));
            if result["experiment"]["done"] == true {
                return result;
            }
            assert!(start.elapsed().as_secs() < 30, "{result}");
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    let original = wait(&mut f);
    let run = &original["experiment"]["cells"][0]["best"]["run_id"];
    let before = f.call("run", "workbench.run", json!({"run":run}));
    // Reproduce a shutdown between the solve commit and common evaluation.
    let db = rusqlite::Connection::open(f.dir.join("service.db")).unwrap();
    assert_eq!(
        db.execute(
            "UPDATE wb_runs SET judged_score=NULL,judged_feasible=NULL WHERE id=?1",
            [run.as_str().unwrap()]
        )
        .unwrap(),
        1
    );
    f.service = Service::open(&f.dir).unwrap();
    let pending = f.call("poll", "workbench.experiment", args.clone());
    assert_eq!(pending["experiment"]["awaiting_judge"], 1);
    assert_eq!(pending["experiment"]["done"], false);
    assert!(pending["experiment"]["cells"][0]["best"].is_null());
    // A concurrent command can hold the writer beyond SQLite's default
    // busy timeout. Its lock must not invalidate an independent verdict.
    f.service.set_parallel_solves(1);
    db.execute_batch("BEGIN IMMEDIATE").unwrap();
    f.service.resume_workbench();
    std::thread::sleep(Duration::from_secs(6));
    db.execute_batch("COMMIT").unwrap();
    assert_eq!(wait(&mut f), original);
    assert_eq!(f.call("run", "workbench.run", json!({"run":run})), before);
}

#[test]
fn restart_releases_unstarted_reservations() {
    let mut f = fixture("restart-budget");
    let dataset = f.first_demo_dataset("employee-scheduling");
    let created=f.call("create","workbench.experiment_create",json!({"datasets":[dataset],"profiles":["Standard"],"repeats":2,"overrides":{"solve":{"seconds":2}},"budget_cpu_s":2,"budget_wall_s":120}));
    let args = json!({"experiment":created["experiment"]["id"]});
    let p = f.call("p", "problem.create", json!({"name":"Rota"}))["problem"]["id"].clone();
    f.call(
        "file",
        "problem.file",
        json!({"problem":p,"kind":"experiment","target":args["experiment"]}),
    );
    let children = f.call("kids", "workbench.runs", json!({"problem":p}))["runs"].clone();
    assert_eq!(children.as_array().unwrap().len(), 2, "{children}");
    let child = f.service.dispatch(&cmd(
        "child",
        "problem.file",
        json!({"problem":p,"kind":"run","target":children[0]["id"]}),
    ));
    assert_eq!(child["code"], "owned", "{child}");
    assert_eq!(
        f.call("e", "workbench.experiment", args.clone())["experiment"]["problem_name"],
        "Rota"
    );
    let begin = Instant::now();
    loop {
        let e = f.call("read", "workbench.experiment", args.clone());
        if e["experiment"]["done"] == true && e["experiment"]["budget"]["reserved_memory_mb"] == 0 {
            break;
        }
        assert!(begin.elapsed() < Duration::from_secs(60), "{e}");
        std::thread::sleep(Duration::from_millis(100));
    }
    let db = rusqlite::Connection::open(f.dir.join("service.db")).unwrap();
    let plan: String = db
        .query_row(
            "SELECT plan_digest FROM wb_runs WHERE charged_cpu_s=2",
            [],
            |r| r.get(0),
        )
        .unwrap();
    // Crash with one charged worker and another between claim and start.
    db.execute_batch("UPDATE wb_experiments SET budget_cpu_s=4;
        UPDATE wb_runs SET status='solving',judged_score=NULL,judged_feasible=NULL,termination=NULL,error=NULL,finished_at=NULL,reserved_memory_mb=4096,reserved_cpu_s=2-charged_cpu_s;").unwrap();
    f.service = Service::open(&f.dir).unwrap();
    let e = f.call("read", "workbench.experiment", args.clone());
    let report = &e["experiment"];
    assert_eq!(report["statuses"]["queued"], 1);
    assert_eq!(
        report["awaiting_judge"], 0,
        "an interrupted run cannot leave the matrix waiting forever"
    );
    assert_eq!(report["budget"]["reserved_cpu_s"], 0);
    assert_eq!(report["budget"]["reserved_memory_mb"], 0);
    assert_eq!(report["budget"]["spent_cpu_s"], 2);
    assert_eq!(
        db.query_row(
            "SELECT plan_digest FROM wb_runs WHERE termination='interrupted' AND charged_cpu_s=2",
            [],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        plan
    );
    f.service.resume_workbench();
    loop {
        let e = f.call("read", "workbench.experiment", args.clone());
        if e["experiment"]["done"] == true {
            assert_eq!(e["experiment"]["budget"]["spent_cpu_s"], 4);
            assert_eq!(e["experiment"]["statuses"]["completed"], 1);
            break;
        }
        assert!(begin.elapsed() < Duration::from_secs(90), "{e}");
        std::thread::sleep(Duration::from_millis(100));
    }
    let list = f.call("list", "workbench.experiments", json!({}));
    assert_eq!(list["experiments"][0]["done"], true);
    assert_eq!(list["experiments"][0]["inputs"], 1);
    assert_eq!(list["experiments"][0]["versions"], 1);
    // The worker that was solving when the service crashed.
    assert_eq!(list["experiments"][0]["failed"], 1);
    f.call(
        "delete",
        "workbench.experiment_delete",
        json!({"experiment":args["experiment"],"confirmed":true}),
    );
}
#[test]
fn experiment_output_limit_survives_reopen_and_stops_admission() {
    let mut f = fixture("disk-budget");
    f.service.set_parallel_solves(1);
    let dataset = f.first_demo_dataset("employee-scheduling");
    let created = f.call(
        "start",
        "workbench.experiment_create",
        json!({
            "datasets":[dataset],"profiles":["Standard"],"repeats":3,
            "overrides":{"solve":{"seconds":4}},"budget_cpu_s":12,"budget_wall_s":90,"disk_mb":64
        }),
    );
    let args = json!({"experiment":created["experiment"]["id"]});
    let db = rusqlite::Connection::open(f.dir.join("service.db")).unwrap();
    let start = Instant::now();
    loop {
        let report = f.call("read", "workbench.experiment", args.clone());
        if report["experiment"]["budget"]["disk_used_bytes"]
            .as_u64()
            .unwrap()
            > 0
        {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "{report}");
        std::thread::sleep(Duration::from_millis(40));
    }
    // Leave a single byte for the next event from the running engine.
    db.execute(
        "UPDATE wb_experiments SET disk_used_bytes=disk_mb*1048576-1",
        [],
    )
    .unwrap();
    loop {
        let report = f.call("read", "workbench.experiment", args.clone());
        let e = &report["experiment"];
        if e["done"] == true && e["budget"]["reserved_memory_mb"] == 0 {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(45), "{e}");
        std::thread::sleep(Duration::from_millis(50));
    }
    f.service = Service::open(&f.dir).unwrap();
    let report = f.call("reopened", "workbench.experiment", args);
    let e = &report["experiment"];
    assert_eq!(e["status"], "budget_spent");
    assert_eq!(e["statuses"]["incomplete"], 3);
    assert_eq!(e["budget"]["disk_used_bytes"], 64 * 1048576 - 1);
    assert_eq!(e["budget"]["spent_cpu_s"], 4);
}
fn spent_experiment(f: &mut Fixture) -> Value {
    f.service.set_parallel_solves(4);
    let a = f.first_demo_dataset("employee-scheduling");
    let mut args = json!({"datasets":[a],"profiles":["Standard"],"repeats":4,"overrides":{"solve":{"seconds":2}},"budget_cpu_s":1,"budget_wall_s":120});
    let op = "workbench.experiment_create";
    assert_eq!(
        f.service.dispatch(&cmd("small", op, args.clone()))["code"],
        "budget_too_small"
    );
    args["budget_cpu_s"] = json!(2);
    let created = f.call("create", op, args);
    let id = &created["experiment"]["id"];
    let start = Instant::now();
    loop {
        let report = f.call("read", "workbench.experiment", json!({"experiment":id}));
        let e = &report["experiment"];
        let budget = &e["budget"];
        assert_eq!(
            budget["spent_cpu_s"].as_u64().unwrap()
                + budget["reserved_cpu_s"].as_u64().unwrap()
                + budget["left_cpu_s"].as_u64().unwrap(),
            2
        );
        if e["done"] == true {
            return e.clone();
        }
        assert!(start.elapsed() < Duration::from_secs(60), "{e}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn budget_spent_stops_admission_and_keeps_results() {
    let e = spent_experiment(&mut fixture("budget-stop"));
    let budget = &e["budget"];
    assert_eq!(e["status"], "budget_spent");
    assert_eq!(e["statuses"]["completed"], 1, "{e}");
    assert_eq!(e["statuses"]["incomplete"], 3);
    assert_eq!(budget["spent_cpu_s"], 2);
    assert_eq!(e["ranking"][0]["finished"], 1);
}

#[test]
fn finding_freezes_all_attempts_and_requires_conditions() {
    let mut f = fixture("finding");
    let e = spent_experiment(&mut f);
    let preview = json!({"experiment":e["id"],"include_report":true});
    let reviewed = f.call("preview", "workbench.experiment", preview.clone());
    let op = "workbench.experiment_save_finding";
    let mut args = json!({"experiment":e["id"], "report_digest":reviewed["report_digest"],
        "claim":"One attempt finished", "conditions":"   "});
    assert_eq!(
        f.service.dispatch(&cmd("blank", op, args.clone()))["code"],
        "invalid_argument"
    );
    args["conditions"] = json!("Two CPU seconds");
    let receipt = f.call("save", op, args.clone());
    f.service = Service::open(&f.dir).unwrap();
    assert_eq!(f.call("save", op, args.clone()), receipt);
    assert_eq!(
        f.service.dispatch(&cmd("stale", op, args))["code"],
        "stale_report"
    );
    let result = f.call("preview", "workbench.experiment", preview);
    let entries = result["experiment"]["findings"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    let evidence = &entries[0]["evidence"];
    assert_eq!(evidence["versions"], e["versions"]);
    assert_eq!(evidence["runs"].as_array().unwrap().len(), 4);
    for id in e["cells"][0]["run_ids"].as_array().unwrap() {
        assert!(
            evidence["runs"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["id"] == *id)
        );
    }
    assert!(
        result["markdown"]
            .as_str()
            .unwrap()
            .contains("Conditions: Two CPU seconds")
    );
}

#[test]
fn report_lists_every_run_and_the_budget() {
    let mut f = fixture("report-export");
    let e = spent_experiment(&mut f);
    let id = &e["id"];
    let preview = f.call(
        "preview-report",
        "workbench.experiment",
        json!({"experiment":id,"include_report":true}),
    );
    let md = preview["markdown"].as_str().unwrap();
    assert!(md.contains("CPU: 2 / 2 s charged"), "{md}");
    assert!(md.contains("budget_spent"));
    for run in e["cells"][0]["run_ids"].as_array().unwrap() {
        assert!(md.contains(run.as_str().unwrap()), "{md}");
    }
    let plan = md
        .lines()
        .skip_while(|s| s.trim() != "studio-service call experiment_plan")
        .nth(1)
        .unwrap();
    let replay = f.call(
        "replan",
        "workbench.experiment_plan",
        serde_json::from_str(plan).unwrap(),
    );
    assert_eq!(replay["plan"]["versions"], e["versions"]);
    let export = "workbench.experiment_export";
    let path = f.exports().join("matrix.md");
    let digest = &preview["report_digest"];
    for (reason, target, hash) in [
        ("stale_report", path.clone(), json!("old")),
        ("protected_path", f.dir.join("matrix.md"), digest.clone()),
        ("invalid_path", path.with_extension("json"), digest.clone()),
    ] {
        let error = f.service.dispatch(&cmd(
            reason,
            export,
            json!({"path":target,"experiment":id,"report_digest":hash}),
        ));
        assert_eq!(error["code"], reason, "{error}");
        assert!(!target.exists());
    }
    let request = json!({"path":path,"experiment":id,"report_digest":digest});
    let saved = f.call("save", export, request.clone());
    assert_eq!(saved, f.call("save", export, request.clone()));
    assert_eq!(
        f.service.dispatch(&cmd("overwrite", export, request))["code"],
        "export_failed"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), md);
    std::fs::remove_file(path).unwrap();
}
#[test]
fn submission_rejects_a_changed_preview_before_creating_a_run() {
    let mut f = fixture("preview-change");
    let dataset = f.first_demo_dataset("employee-scheduling");
    let mut args = json!({"dataset":dataset,"overrides":{"solve":{"seconds":3}}});
    let preview = f.call("preview", "workbench.settings", args.clone());
    args["preview_token"] = preview["preview_token"].clone();
    args["overrides"]["solve"]["seconds"] = json!(4);
    for op in ["workbench.solve", "workbench.evaluate"] {
        assert_eq!(
            f.service.dispatch(&cmd(op, op, args.clone()))["code"],
            "stale_preview"
        );
    }
    assert_eq!(
        f.call("empty", "workbench.runs", json!({}))["runs"],
        json!([])
    );
    args["overrides"]["solve"]["seconds"] = json!(3);
    args["build"] = preview["build"].clone();
    args["model"] = json!("task-scheduling");
    assert_eq!(
        f.service
            .dispatch(&cmd("wrong-reader", "workbench.evaluate", args.clone()))["code"],
        "incompatible_versions"
    );
    args["model"] = preview["model"].clone();
    let run = f.call("submit", "workbench.evaluate", args);
    assert_eq!(run["run"]["dataset_revision"], preview["input"]["revision"]);
    assert_eq!(run["run"]["build_digest"], preview["build"]);
}

#[test]
fn plan_reports_cost_before_start() {
    let mut f = fixture("preview-budget");
    f.service.set_parallel_solves(1);
    let a = f.first_demo_dataset("employee-scheduling");
    let mut args = json!({"datasets":[a,a],"profiles":["Standard","employee-scheduling-standard"],"repeats":3,"overrides":{"solve":{"seconds":7}},"budget_cpu_s":21,"budget_wall_s":21});
    let op = "workbench.experiment_plan";
    let response = f.call("preview", op, args.clone());
    let plan = &response["plan"];
    assert_eq!(plan["matrix"].as_array().unwrap().len(), 1);
    assert_eq!(plan["runs"], 3);
    assert_eq!(plan["cpu_s"], 21);
    assert_eq!(plan["estimated_wall_s"], 21);
    let mut changed = args.clone();
    changed["preview_token"] = plan["preview_token"].clone();
    changed["repeats"] = json!(2);
    assert_eq!(
        f.service
            .dispatch(&cmd("changed", "workbench.experiment_create", changed))["code"],
        "stale_preview"
    );
    assert_eq!(plan["fits"], true);
    for key in ["budget_cpu_s", "budget_wall_s"] {
        args[key] = json!(20);
        assert_eq!(f.call("preview", op, args.clone())["plan"]["fits"], false);
        args[key] = json!(21);
    }
    let conn = rusqlite::Connection::open(f.dir.join("service.db")).unwrap();
    for table in ["wb_runs", "wb_experiments"] {
        assert_eq!(
            conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                .get::<_, usize>(0))
                .unwrap(),
            0
        );
    }
}

#[test]
fn incompatible_versions_are_refused() {
    let mut f = fixture("version-pins");
    let dataset = f.first_demo_dataset("employee-scheduling");
    let mut args = json!({"datasets":[dataset],"profiles":["Standard"],"budget_cpu_s":10,"budget_wall_s":10,"overrides":{"solve":{"seconds":2}}});
    let op = "workbench.experiment_plan";
    let preview = f.call("preview", op, args.clone());
    let pin = &preview["plan"]["versions"][0];
    assert_eq!(pin["profile"], "employee-scheduling-standard");
    args["versions"] = json!([pin]);
    assert_eq!(
        f.service.dispatch(&cmd("both", op, args.clone()))["code"],
        "invalid_versions"
    );
    args.as_object_mut().unwrap().remove("profiles");
    assert_eq!(f.call("pinned", op, args.clone()), preview);
    for (field, value) in [
        ("model", json!("task-scheduling")),
        ("build", json!("0".repeat(64))),
    ] {
        args["versions"] = json!([pin, pin]);
        args["versions"][1][field] = value;
        for action in [op, "workbench.experiment_create"] {
            let result =
                f.service
                    .dispatch(&cmd(&format!("{field}-{action}"), action, args.clone()));
            assert_eq!(result["code"], "incompatible_versions", "{result}");
        }
    }
    assert_eq!(
        f.call("list", "workbench.experiments", json!({}))["experiments"],
        json!([])
    );
    assert_eq!(
        f.call("runs", "workbench.runs", json!({}))["runs"],
        json!([])
    );
}

#[test]
fn experiments_admit_atomically_cancel_and_require_confirmation() {
    let mut f = fixture("matrix");
    f.service.set_parallel_solves(1);
    let a = f.first_demo_dataset("employee-scheduling");
    let b = f.first_demo_dataset("task-scheduling");
    let op = "workbench.experiment_create";
    for (error, args) in [
        (
            "mixed_models",
            json!({"datasets":[a,b],"profiles":["Standard"]}),
        ),
        (
            "invalid_repeats",
            json!({"datasets":[a],"profiles":["Standard"],"repeats":21}),
        ),
        (
            "unknown_profile",
            json!({"datasets":[a],"profiles":["Standard","absent"]}),
        ),
        (
            "invalid_datasets",
            json!({"datasets":[],"profiles":["Standard"]}),
        ),
    ] {
        assert_eq!(f.service.dispatch(&cmd(error, op, args))["code"], error);
    }
    let mut ids = vec![a.clone()];
    for i in 0..10 {
        let copied = f.call(
            &format!("copy-{i}"),
            "workbench.dataset_create",
            json!({"model":"employee-scheduling","demo":"","name":format!("Week {i}")}),
        );
        ids.push(copied["dataset"]["id"].as_str().unwrap().to_string());
    }
    assert_eq!(
        f.service.dispatch(&cmd(
            "big",
            op,
            json!({"datasets":ids,"profiles":["Standard"],"repeats":20})
        ))["code"],
        "too_many_runs"
    );
    assert_eq!(
        f.call("list", "workbench.experiments", json!({}))["experiments"],
        json!([])
    );
    assert_eq!(
        f.call("runs", "workbench.runs", json!({}))["runs"],
        json!([])
    );
    let args = json!({"budget_wall_s":300,"budget_cpu_s":300,"datasets":[a],"profiles":["Standard"],"repeats":3,"overrides":{"solve":{"seconds":30}}});
    let receipt = f.call("create", op, args.clone());
    assert_eq!(receipt, f.call("create", op, args));
    let members = receipt["experiment"]["members"].as_array().unwrap();
    assert_eq!(members.len(), 3);
    for (index, member) in members.iter().enumerate() {
        assert_eq!(member["repeat"], index + 1);
        assert_eq!(member["verified"], true);
        assert!(member["revision"].is_string());
    }
    let id = &receipt["experiment"]["id"];
    let delete = "workbench.experiment_delete";
    let confirmed = json!({"experiment":id,"confirmed":true});
    let impact_args = json!({"kind":"experiment","id":id});
    let initial = f.call("impact", "workbench.impact", impact_args.clone());
    assert_eq!(initial["counts"]["run"], 3);
    assert_eq!(
        f.service
            .dispatch(&cmd("no", delete, json!({"experiment":id})))["code"],
        "confirmation_required"
    );
    assert_eq!(
        f.service.dispatch(&cmd("busy", delete, confirmed.clone()))["code"],
        "busy"
    );
    f.call(
        "cancel",
        "workbench.experiment_cancel",
        json!({"experiment":id}),
    );
    let start = Instant::now();
    loop {
        let report = f.call("read", "workbench.experiment", json!({"experiment":id}));
        if report["experiment"]["done"] == true {
            assert!(
                report["experiment"]["statuses"]["incomplete"]
                    .as_u64()
                    .unwrap()
                    >= 2
            );
            break;
        }
        assert!(start.elapsed().as_secs() < 30, "{report}");
        std::thread::sleep(Duration::from_millis(100));
    }
    // A replacement row with identical dimensions must not pass a count-only check.
    let db = rusqlite::Connection::open(f.dir.join("service.db")).unwrap();
    let expected = members[1]["run"].as_str().unwrap();
    db.execute(
        "UPDATE experiment_cell SET actual_run=NULL WHERE expected_run=?",
        [expected],
    )
    .unwrap();
    let damaged = f.call("damage", "workbench.experiment", json!({"experiment":id}));
    assert_eq!(damaged["experiment"]["status"], "missing_evidence");
    assert_eq!(damaged["experiment"]["evidence_gaps"][0]["repeat"], 2);
    assert_eq!(damaged["experiment"]["ranking"], json!([]));
    db.execute(
        "UPDATE experiment_cell SET actual_run=expected_run WHERE expected_run=?",
        [expected],
    )
    .unwrap();
    let mut stale = confirmed.clone();
    stale["impact_token"] = initial["impact_token"].clone();
    assert_eq!(
        code(&f.service.dispatch(&cmd("changed", delete, stale))),
        "stale"
    );
    let fresh = f.call("impact", "workbench.impact", impact_args);
    assert_ne!(fresh["impact_token"], initial["impact_token"]);
    let mut reviewed = confirmed;
    reviewed["impact_token"] = fresh["impact_token"].clone();
    f.call("delete", delete, reviewed);
    assert_eq!(
        f.call("runs", "workbench.runs", json!({}))["runs"],
        json!([])
    );
}

#[test]
fn status_reports_the_engine_and_unknown_models_are_refused() {
    let mut f = fixture("status");
    let status = f.call("s", "workbench.status", json!({}))["status"].clone();
    assert_eq!(status["engine"]["installed"], true, "{status}");
    assert_eq!(status["engine"]["version"], "0.3.0", "{status}");
    assert!(status["parallel_solves"].as_u64().is_some_and(|n| n >= 1));
    let models = f.call("m", "workbench.models", json!({}))["models"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap().to_string())
        .collect::<Vec<_>>();
    assert_eq!(models.len(), 4, "{models:?}");
    for expected in MODELS {
        assert!(models.iter().any(|m| m == expected), "{models:?}");
    }
    let unknown = f
        .service
        .dispatch(&cmd("u", "workbench.model", json!({"model": "nope"})));
    assert_eq!(code(&unknown), "unknown_model");
}

#[test]
fn rail_lists_records_across_models_without_opening_one() {
    let mut f = fixture("rail");
    let dataset = f.first_demo_dataset("employee-scheduling");
    f.call(
        "tag",
        "workbench.dataset_update",
        json!({"dataset":dataset,"tags":["night", "pilot"]}),
    );
    let tagged = f.call("exact", "workbench.datasets", json!({"tag":"night"}));
    assert_eq!(tagged["datasets"][0]["id"], dataset);
    for list in ["datasets", "profiles"] {
        let reply = f.call(list, "workbench.models", json!({"list": list}));
        assert_eq!(reply["list"], list);
        let rows = reply["records"].as_array().unwrap();
        if list == "datasets" {
            let row = rows.iter().find(|row| row["id"] == dataset).unwrap();
            assert_eq!(row["tags"], tagged["datasets"][0]["tags"]);
        }
        for model in MODELS {
            assert!(
                rows.iter().any(|row| row["model_id"] == model
                    && row["model_name"].as_str().is_some_and(|s| !s.is_empty())
                    && row["id"].is_string()
                    && (list != "profiles" || row["name"] == "Standard")),
                "{model}: {rows:?}"
            );
        }
        assert!(
            rows.windows(2)
                .all(|pair| pair[0]["time"].as_str() >= pair[1]["time"].as_str())
        );
    }
}

#[test]
fn roster_links_concurrent_shifts_to_their_rows() {
    let mut f = fixture("concurrent-shifts");
    let literal = "</script><script>alert(1)</script>";
    let plan = json!({
        "schedule":{"start":"2027-03-01T00:00","end":"2027-03-02T00:00"},
        "employees":[{"id":"ann","name":literal},{"id":"bob"},{"id":"cy"}],
        "scheduleRules":{"concurrency":[{"max":1,"withTags":["icu"]}]},
        "shifts":[
            {"id":"a","employee":"ann","tags":["icu"],"start":"2027-03-01T07:00","end":"2027-03-01T15:00"},
            {"id":"b","employee":"bob","tags":["icu"],"start":"2027-03-01T07:00","end":"2027-03-01T15:00"},
            {"id":"c","employee":"cy","tags":["icu"],"start":"2027-03-01T16:00","end":"2027-03-01T18:00"}
        ]
    });
    let dataset = f.call(
        "create",
        "workbench.dataset_create",
        json!({"model":"employee-scheduling","plan":plan}),
    );
    let drawing = f.call(
        "draw",
        "workbench.view",
        json!({"dataset":dataset["dataset"]["id"]}),
    );
    let lanes = drawing["view"]["model"]["lanes"].as_array().unwrap();
    assert_eq!(lanes.len(), 3);
    assert_eq!(lanes[0]["label"], literal);
    for (lane, shift) in lanes.iter().zip(["a", "b", "c"]) {
        let item = &lane["items"][0];
        assert_eq!(item["id"], shift);
        assert_ne!(item["tone"], "red", "{item}");
        if shift == "c" {
            assert!(lane["broken"].is_null());
        } else {
            assert_eq!(
                lane["broken"],
                json!([{"constraint":"Concurrent shifts over limit","level":"hard","shifts":[shift]}])
            );
            assert!(
                item["meta"]
                    .as_str()
                    .unwrap()
                    .contains("Concurrent shifts over limit")
            );
        }
    }
}

#[test]
fn a_real_absence_reopens_future_work_and_keeps_the_committed_roster() {
    let mut f = fixture("roster-freeze");
    let dataset = f.first_demo_dataset("employee-scheduling");
    let solve = |f: &mut Fixture, key: &str, data: &str, until: Option<&str>| {
        let mut settings = json!({"seconds": 3});
        if let Some(time) = until {
            settings["freeze_before"] = json!(time);
        }
        let admitted = f.call(
            key,
            "workbench.solve",
            json!({"dataset":data,"overrides":{"solve":settings}}),
        );
        let id = admitted["run"]["id"].as_str().unwrap();
        let done = f.wait_finished(id, Duration::from_secs(90));
        assert_eq!(done["status"], "completed", "{done}");
        f.call(
            "snapshot",
            "workbench.run",
            json!({"run":id,"include_plan":true}),
        )
    };
    let initial = solve(&mut f, "baseline", &dataset, None);
    let parent = &initial["run"];
    let points = parent["points"].as_array().unwrap();
    let saved: Vec<_> = points.iter().filter(|p| p["saved"] == true).collect();
    assert!(
        saved.len() >= 2,
        "expected historical and final plans: {points:?}"
    );
    let replay = |point: &Value| json!({"run":parent["id"],"snapshot_ms":point["elapsed_ms"]});
    let first = f.call("first", "workbench.view", replay(saved[0]));
    let last = f.call("last", "workbench.view", replay(saved.last().unwrap()));
    let latest = f.call("latest", "workbench.view", json!({"run":parent["id"]}));
    assert_ne!(first["revision"], last["revision"]);
    assert_eq!(last["revision"], latest["revision"]);
    for (drawing, point) in [(&first, saved[0]), (&last, *saved.last().unwrap())] {
        assert_eq!(
            drawing["displayed_point"]["elapsed_ms"],
            point["elapsed_ms"]
        );
        assert_eq!(drawing["displayed_point"]["score"], point["score"]);
    }
    assert_eq!(latest["displayed_point"], last["displayed_point"]);
    let times = json!({"run":parent["id"],"from_ms":saved[0]["elapsed_ms"],"to_ms":saved.last().unwrap()["elapsed_ms"]});
    let diff = f.call("snapshot-diff", "workbench.changes", times.clone());
    assert_eq!(diff["against"]["from_revision"], first["revision"]);
    assert_eq!(diff["against"]["to_revision"], last["revision"]);
    let changed =
        diff["moved"].as_array().unwrap().len() + diff["opened"].as_array().unwrap().len();
    assert!(changed > 0);
    // An unchosen alternative is absent from the roster, not an open shift.
    let assignments = |snapshot: &Value| {
        let mut map = std::collections::BTreeMap::new();
        for lane in snapshot["view"]["model"]["lanes"].as_array().unwrap() {
            for item in lane["items"].as_array().unwrap() {
                assert!(
                    map.insert(item["id"].as_str().unwrap().to_owned(), lane["id"].clone())
                        .is_none()
                );
            }
        }
        map
    };
    let before = assignments(&first);
    let after = assignments(&last);
    let unchanged = before
        .iter()
        .filter(|(id, owner)| after.get(*id) == Some(*owner))
        .count();
    assert_eq!(diff["stayed"], unchanged);
    assert_eq!(
        changed + unchanged + diff["added"].as_array().unwrap().len(),
        after.len()
    );
    assert_eq!(
        changed + unchanged + diff["removed"].as_array().unwrap().len(),
        before.len()
    );
    let mut missing = times;
    missing["from_ms"] = json!(999999999);
    assert_eq!(
        f.service
            .dispatch(&cmd("unsaved-diff", "workbench.changes", missing))["code"],
        "no_snapshot"
    );
    let absent = f.service.dispatch(&cmd(
        "missing",
        "workbench.view",
        json!({"run":parent["id"],"snapshot_ms":-1}),
    ));
    assert_eq!(absent["code"], "no_snapshot");
    let shifts = parent["plan"]["shifts"].as_array().unwrap();
    let future = shifts
        .iter()
        .filter(|s| s["employee"].is_string())
        .max_by_key(|s| s["start"].as_str().unwrap())
        .unwrap();
    let day = &future["start"].as_str().unwrap()[..10];
    let cutoff = format!("{day}T00:00");
    let choices = f.call("choices", "workbench.edits", json!({"run":parent["id"]}));
    assert_eq!(choices["revision"], parent["plan_digest"]);
    let child = f.call(
        "absence",
        "workbench.dataset_patch",
        json!({
            "dataset":dataset,"from_run":parent["id"],"expected_revision":choices["revision"],
            "edits":[{"edit":"employee_off","args":{"employee":future["employee"],"day":day}}]
        }),
    );
    let child = &child["dataset"];
    assert_eq!(child["parent_id"], dataset);
    let open = f.call(
        "open",
        "workbench.dataset",
        json!({"dataset":child["id"],"include_plan":true}),
    );
    let by_id = |plan: &Value, id: &Value| {
        plan["shifts"]
            .as_array()
            .unwrap()
            .iter()
            .position(|s| &s["id"] == id)
            .unwrap()
    };
    let draft = &open["dataset"]["plan"];
    assert!(draft["shifts"][by_id(draft, &future["id"])]["employee"].is_null());
    let view = f.call("drawing", "workbench.view", json!({"dataset":child["id"]}));
    let lanes = view["view"]["model"]["lanes"].as_array().unwrap();
    let open_lane = lanes.iter().find(|lane| lane["id"] == "open").unwrap();
    let released = open_lane["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == future["id"])
        .unwrap();
    let minute = released["startMinute"].as_i64().unwrap();
    let employee = format!("employee:{}", future["employee"].as_str().unwrap());
    let lane = lanes.iter().find(|lane| lane["id"] == employee).unwrap();
    assert!(lane["overlays"].as_array().unwrap().iter().any(|span| {
        span["label"] == "Unavailable"
            && span["startMinute"].as_i64().unwrap() <= minute
            && minute < span["endMinute"].as_i64().unwrap()
    }));
    let result = solve(
        &mut f,
        "replan",
        child["id"].as_str().unwrap(),
        Some(&cutoff),
    );
    let plan = &result["run"]["plan"];
    let mut held = 0;
    for before in shifts {
        let after = &plan["shifts"][by_id(plan, &before["id"])];
        let start = before["start"].as_str().unwrap();
        if start < cutoff.as_str() {
            assert_eq!(after["employee"], before["employee"], "{before}");
            held += usize::from(before["employee"].is_string());
        } else if start.starts_with(day) {
            assert_ne!(after["employee"], future["employee"], "{after}");
        }
    }
    assert!(held > 0);
    let changes = f.call(
        "changes",
        "workbench.changes",
        json!({"run":result["run"]["id"]}),
    );
    assert_eq!(changes["against"]["id"], parent["id"]);
    let original = f.call(
        "original",
        "workbench.run",
        json!({"run":parent["id"],"include_plan":true}),
    );
    assert_eq!(original["run"]["plan"], parent["plan"]);
}

#[test]
fn runs_keep_search_telemetry() {
    let mut f = fixture("search-telemetry");
    let dataset = f.first_demo_dataset("employee-scheduling");
    let run = f.call(
        "solve",
        "workbench.solve",
        json!({"dataset": dataset, "overrides": {"solve": {"seconds": 3}}}),
    )["run"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let finished = f.wait_finished(&run, Duration::from_secs(120));
    assert_eq!(finished["status"], "completed", "{finished}");
    let report = &finished["telemetry"];
    for key in ["phases", "selectors"] {
        assert!(
            report[key].as_array().is_some_and(|a| !a.is_empty()),
            "{report}"
        );
    }
    f.service = Service::open(&f.dir).unwrap();
    let saved = f.call("read", "workbench.run", json!({"run": run}));
    assert_eq!(&saved["run"]["telemetry"], report);

    // Earlier runs can have no report. A missing measurement is not a zero.
    let db = rusqlite::Connection::open(f.dir.join("service.db")).unwrap();
    assert_eq!(
        db.execute("UPDATE wb_runs SET telemetry=NULL WHERE id=?1", [&run])
            .unwrap(),
        1
    );
    f.service = Service::open(&f.dir).unwrap();
    let older = f.call("read", "workbench.run", json!({"run": run}));
    assert_eq!(older["run"].get("telemetry"), Some(&Value::Null));
    assert_eq!(older["run"]["score"], finished["score"]);
    assert_eq!(older["run"]["plan_digest"], finished["plan_digest"]);
}

// Keep the real Maps networks between test profiles. Each fixture still owns
// its copy: clearing a cache or rejecting a stale graph cannot affect another.
fn copy_networks(from: &std::path::Path, to: &std::path::Path) {
    // Both routing tests publish to the same cache from the same process.
    static COPIES: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = COPIES.lock().unwrap();
    if !from.exists() {
        return;
    }
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_file()
            && entry.path().extension().is_some_and(|ext| ext == "json")
        {
            let dest = to.join(entry.file_name());
            let temp = dest.with_extension(format!("part-{}", std::process::id()));
            std::fs::copy(entry.path(), &temp).unwrap();
            std::fs::rename(temp, dest).unwrap();
        }
    }
}

fn map_cache() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("solverforge-maps")
}

#[test]
fn every_stock_model_runs_the_full_matrix() {
    for model in MODELS {
        let name = format!("matrix-{model}");
        let mut f = fixture(&name);

        // describe: the model card names its constraints and demos.
        let card = f.call("c", "workbench.model", json!({"model": model}))["model"].clone();
        assert!(
            card["constraints"]
                .as_array()
                .is_some_and(|c| !c.is_empty())
        );
        assert!(card["profiles"].as_array().is_some_and(|p| {
            p.iter()
                .any(|p| p["name"] == "Standard" && p["read_only"] == true)
        }));

        // demo: seeded as a dataset with a stored plan.
        let dataset = f.first_demo_dataset(model);

        // Show the actual network source before downloading: a stock demo's
        // roads are SolverForge's pinned copy, never an Overpass query.
        let roads = f.call("rd", "workbench.roads", json!({"dataset": dataset}))["roads"].clone();
        assert_eq!(roads["travels"], card["roads"], "{roads}");
        if card["roads"] == true {
            assert!(roads["blocked"].is_null(), "{roads}");
            assert_eq!(roads["source"]["kind"], "solverforge", "{roads}");
            assert!(
                roads["source"]["url"].as_str().is_some_and(|url| url.starts_with(
                    "https://github.com/SolverForge/solverforge-studio/releases/download/demo-roads/"
                )),
                "{roads}"
            );
            assert_eq!(roads["source"]["sha256"].as_str().map(str::len), Some(64));
            copy_networks(&map_cache(), &f.dir.join("roads"));
            assert!(
                roads["attribution"]
                    .as_str()
                    .is_some_and(|a| a.contains("OpenStreetMap"))
            );
        }

        let original = f.call("original", "workbench.dataset", json!({"dataset": dataset}))["dataset"]["revision"].clone();
        // evaluate: the untouched plan scores without solving.
        let run = f.call("e", "workbench.evaluate", json!({"dataset": dataset}))["run"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        // A model that travels measures the dataset's roads first: the
        // Maps loads a covering network or fetches one on a cache miss.
        let finished = f.wait_finished(&run, Duration::from_secs(900));
        assert_eq!(finished["status"], "completed", "{finished}");
        assert!(finished["score"].as_str().is_some());
        assert!(finished["plan_digest"].as_str().is_some(), "{finished}");
        if card["roads"] == true {
            let after = f.call("after", "workbench.dataset", json!({"dataset": dataset}));
            assert_eq!(after["dataset"]["revision"], original);
            let measurement = &after["dataset"]["revisions"][0];
            assert_eq!(measurement["measured"], finished["prepared_digest"]);
            assert!(measurement["travel"]["matrix"].is_string());
            assert_eq!(after["dataset"]["revisions"].as_array().unwrap().len(), 1);
            assert_eq!(finished["source_digest"], original);
            assert_eq!(finished["prepared_digest"], finished["input_digest"]);
            assert_ne!(finished["prepared_digest"], original);
            copy_networks(&f.dir.join("roads"), &map_cache());
            let problem = f.exports().join("problem.json");
            std::fs::create_dir_all(problem.parent().unwrap()).unwrap();
            f.call(
                "xd",
                "workbench.export",
                json!({"dataset": dataset, "path": problem.to_str().unwrap()}),
            );
            let stored: Value =
                serde_json::from_str(&std::fs::read_to_string(&problem).unwrap()).unwrap();
            assert_eq!(stored["travelMatrix"]["source"], "roads", "travel not kept");
            let measured =
                f.call("rm", "workbench.roads", json!({"dataset": dataset}))["roads"]["due"]
                    .clone();
            assert_eq!(measured, false, "measured roads still due");

            // An edit that adds a slowed period makes the stored travel
            // stale: the change is measured again on the cached network
            // before it is checked and saved, then scores as it stands.
            let mut traffic = stored["traffic"].as_array().cloned().unwrap_or_default();
            traffic.push(json!({
                "id": "studio-rush",
                "from": "07:30",
                "to": "09:00",
                "slowdowns": [{"factor": 1.5}],
            }));
            let child = f.call(
                "rp",
                "workbench.dataset_patch",
                json!({
                    "dataset": dataset,
                    "name": "rush hour",
                    "operations": [{"op": "add", "path": "/traffic", "value": traffic}],
                }),
            )["dataset"]["id"]
                .as_str()
                .unwrap()
                .to_string();
            let run = f.call("ec", "workbench.evaluate", json!({"dataset": child}))["run"]["id"]
                .as_str()
                .unwrap()
                .to_string();
            let finished = f.wait_finished(&run, Duration::from_secs(900));
            assert_eq!(finished["status"], "completed", "{finished}");
            let edited = f.call(
                "traffic-source",
                "workbench.dataset",
                json!({"dataset":child,"include_plan":true}),
            );
            assert_ne!(edited["dataset"]["revision"], finished["prepared_digest"]);
            assert_eq!(
                edited["dataset"]["revisions"][0]["measured"],
                finished["prepared_digest"]
            );
            assert_eq!(edited["dataset"]["plan"]["traffic"], json!(traffic));
            let remeasured = f.exports().join("remeasured.json");
            f.call(
                "xr",
                "workbench.export",
                json!({"dataset": child, "path": remeasured.to_str().unwrap()}),
            );
            let stored: Value =
                serde_json::from_str(&std::fs::read_to_string(&remeasured).unwrap()).unwrap();
            let matrix = &stored["travelMatrix"];
            assert_eq!(matrix["source"], "roads", "{matrix}");
            assert!(
                matrix["periods"]
                    .as_array()
                    .is_some_and(|p| p.iter().any(|p| p["id"] == "studio-rush")),
                "rush hour not measured"
            );
            let after =
                f.call("ra2", "workbench.roads", json!({"dataset": child}))["roads"].clone();
            assert_eq!(after["due"], false, "{after}");
            assert_eq!(after["source"]["kind"], "openstreetmap", "{after}");
            assert_eq!(after["cached"], true, "{after}");

            // Bicycle travel reads its own roads from OpenStreetMap: the
            // change is saved unmeasured and discloses that download.
            f.call(
                "disable-osm",
                "settings.set",
                json!({"key":"network.openstreetmap","value":false}),
            );
            let travellers = if stored["vehicles"].is_array() {
                "vehicles"
            } else {
                "drivers"
            };
            let bikes = f.call(
                "rb",
                "workbench.dataset_patch",
                json!({
                    "dataset": child,
                    "name": "by bike",
                    "operations": [{"op": "add", "path": format!("/{travellers}/0/travelMode"), "value": "bicycle"}],
                }),
            )["dataset"]["id"]
                .as_str()
                .unwrap()
                .to_string();
            let bike = f.call("rbs", "workbench.roads", json!({"dataset": bikes}))["roads"].clone();
            assert_eq!(bike["due"], true, "{bike}");
            assert_eq!(bike["cached"], true, "{bike}");
            assert_eq!(bike["blocked"], "openstreetmap_off", "{bike}");
            assert_eq!(
                bike["source"]["modes"]["travel"],
                json!(["bicycle"]),
                "{bike}"
            );
            let refused =
                f.service
                    .dispatch(&cmd("rbe", "workbench.evaluate", json!({"dataset": bikes})));
            assert_eq!(code(&refused), "openstreetmap_off", "{refused}");
            f.call(
                "enable-osm",
                "settings.set",
                json!({"key":"network.openstreetmap","value":true}),
            );
        }

        // solve: background, history kept, final plan stored.
        let run = f.call(
            "s",
            "workbench.solve",
            json!({"dataset": dataset, "overrides": {"solve": {"seconds": MATRIX_SECONDS}}}),
        )["run"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let finished = f.wait_finished(&run, Duration::from_secs(120));
        // "completed" means the engine finished its run; a short time limit
        // can end on an infeasible best plan, so feasibility is not asserted.
        assert_eq!(finished["status"], "completed", "{finished}");
        assert!(finished["score"].as_str().is_some());
        assert!(
            finished["analysis"]
                .as_array()
                .is_some_and(|a| !a.is_empty())
        );
        assert_eq!(finished["kind"], "solve");
        // The done telemetry explains the search, not just the score.
        assert!(
            finished["telemetry"]["phases"]
                .as_array()
                .is_some_and(|p| !p.is_empty()),
            "{model}: no phases"
        );
        assert!(
            finished["telemetry"]["selectors"]
                .as_array()
                .is_some_and(|s| !s.is_empty()),
            "{model}: no selectors"
        );
        assert!(finished["telemetry"]["telemetry_ms"].is_u64(), "{model}");
        let kit = f.exports().join("optimizer");
        f.call(
            "handoff",
            "workbench.export_optimizer",
            json!({"run":run,"path":kit,"include_data":true,"expected_plan":finished["plan_digest"]}),
        );
        let request: Value =
            serde_json::from_slice(&std::fs::read(kit.join("solve.json")).unwrap()).unwrap();
        assert_eq!(request["model"], model);
        assert_eq!(request["termination"]["seconds"], MATRIX_SECONDS);
        assert!(request.get("roads").is_none());
        let replay = std::process::Command::new(ENGINE)
            .stdin(std::fs::File::open(kit.join("evaluate.json")).unwrap())
            .output()
            .unwrap();
        let checked: Value = serde_json::from_slice(&replay.stdout).unwrap();
        assert!(replay.status.success(), "{model}: {}", checked["error"]);
        assert_eq!(checked["score"], finished["score"], "{model}");
        assert_eq!(checked["feasible"], finished["feasible"], "{model}");
        std::fs::remove_dir_all(kit).unwrap();
        let drawing = f.call("drawing", "workbench.view", json!({"run":run}));
        let view = &drawing["view"];
        assert_eq!(view["kind"], card["view"], "{model}");
        let timeline = if card["roads"] == true {
            let routes = view["vehicles"].as_array().unwrap();
            assert!(
                routes
                    .iter()
                    .any(|r| !r["stops"].as_array().unwrap().is_empty())
            );
            for route in routes
                .iter()
                .filter(|r| !r["stops"].as_array().unwrap().is_empty())
            {
                assert_eq!(
                    route["gaps"],
                    json!([]),
                    "{model}: unverified route {}",
                    route["id"]
                );
                assert_eq!(
                    route["spans"],
                    json!([route["path"]]),
                    "{model}: complete route changed"
                );
                assert!(
                    route["path"].as_str().is_some_and(|p| p.len() > 20),
                    "{model}"
                );
            }
            // Drawing the roads must not change the run: the same view twice
            // draws the same vehicles, and the run keeps its digests and score.
            let replayed = f.call("drawing_again", "workbench.view", json!({"run":run}));
            assert_eq!(replayed["view"]["vehicles"], view["vehicles"], "{model}");
            let record = f.call("record", "workbench.run", json!({"run":run}))["run"].clone();
            assert_eq!(record["plan_digest"], finished["plan_digest"], "{model}");
            assert_eq!(record["score"], finished["score"], "{model}");
            assert_eq!(record["feasible"], finished["feasible"], "{model}");
            assert!(view["unassigned"].is_array());
            // Every stop is on one vehicle or left unplanned, never both
            // or twice, and every point is a place on Earth.
            let mut stops: Vec<&Value> = Vec::new();
            for route in routes {
                assert!(
                    route["color"].as_str().is_some_and(|c| c.starts_with('#')),
                    "{route}"
                );
                stops.extend(route["stops"].as_array().unwrap());
                for point in [&route["start"], &route["end"]]
                    .into_iter()
                    .chain(route["stops"].as_array().unwrap())
                    .filter(|p| !p.is_null())
                {
                    let (lat, lon) = (
                        point["lat"].as_f64().unwrap(),
                        point["lon"].as_f64().unwrap(),
                    );
                    assert!((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon));
                }
            }
            stops.extend(view["unassigned"].as_array().unwrap());
            let mut ids: Vec<&str> = stops.iter().map(|s| s["id"].as_str().unwrap()).collect();
            let all = ids.len();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), all, "{model}: a stop is drawn twice");
            &view["timeline"]
        } else {
            view
        };
        if model == "employee-scheduling" {
            // The roster: open shifts on top, then one row per employee;
            // a broken rule is a badge on its row, never a red shift.
            let lanes = view["model"]["lanes"].as_array().unwrap();
            assert_eq!(lanes[0]["id"], "open", "{}", lanes[0]);
            let plan = f.call(
                "rp",
                "workbench.run",
                json!({"run": run, "include_plan": true}),
            )["run"]["plan"]["employees"]
                .as_array()
                .map(Vec::len);
            assert_eq!(Some(lanes.len() - 1), plan);
            assert!(
                lanes
                    .iter()
                    .flat_map(|l| l["items"].as_array().into_iter().flatten())
                    .all(|i| i["tone"] != "red")
            );
        }
        assert!(
            timeline["model"]["lanes"]
                .as_array()
                .is_some_and(|lanes| !lanes.is_empty()),
            "{model}"
        );
        assert!(finished["initial_score"].as_str().is_some(), "{finished}");
        assert!(finished["started_at"].as_str().is_some(), "{finished}");
        assert!(
            finished["points"]
                .as_array()
                .is_some_and(|p| !p.is_empty() && p.iter().all(|p| p["elapsed_ms"].is_i64())),
            "{finished}"
        );
        // run: each constraint's matches cut to max_matches (0..=50).
        let trimmed =
            f.call("rm", "workbench.run", json!({"run": run, "max_matches": 1}))["run"]["analysis"]
                .clone();
        assert!(
            trimmed
                .as_array()
                .unwrap()
                .iter()
                .all(|c| c["matches"].as_array().is_none_or(|m| m.len() <= 1))
        );
        let refused = f.service.dispatch(&cmd(
            "rx",
            "workbench.run",
            json!({"run": run, "max_matches": 51}),
        ));
        assert_eq!(code(&refused), "invalid_max_matches");

        // explain: the engine's analysis, per constraint.
        let constraint = finished["analysis"][0]["name"]
            .as_str()
            .unwrap()
            .to_string();
        let explained = f.call(
            "x",
            "workbench.explain",
            json!({"run": run, "constraint": constraint, "limit": 5}),
        );
        assert_eq!(explained["constraints"].as_array().unwrap().len(), 1);
        let unknown = f.service.dispatch(&cmd(
            "xu",
            "workbench.explain",
            json!({"run": run, "constraint": "zzz"}),
        ));
        assert_eq!(code(&unknown), "unknown_constraint");
        // No filter: every constraint that costs the plan, matches left out.
        let costly = f.call("xa", "workbench.explain", json!({"run": run}))["constraints"].clone();
        assert!(costly.as_array().unwrap().iter().all(|c| {
            c["matches"].as_array().is_none_or(Vec::is_empty) && c["score"].as_str().is_some()
        }));
        // An entity: only the matches that name it.
        let named = finished["analysis"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|c| c["matches"].as_array().into_iter().flatten())
            .flat_map(|m| m["entities"].as_array().into_iter().flatten())
            .find_map(|e| e["id"].as_str().map(str::to_string));
        if let Some(entity) = named {
            let hits = f.call(
                "xn",
                "workbench.explain",
                json!({"run": run, "entity": entity, "limit": 2}),
            )["constraints"]
                .clone();
            let hits = hits.as_array().unwrap();
            assert!(!hits.is_empty(), "{entity} named by no match");
            assert!(hits.iter().all(|c| {
                let matches = c["matches"].as_array().unwrap();
                matches.len() <= 2
                    && matches.iter().all(|m| {
                        m["entities"].as_array().unwrap().iter().any(|e| {
                            e["id"].as_str() == Some(&entity)
                                || e["label"].as_str().is_some_and(|l| {
                                    l.to_lowercase().contains(&entity.to_lowercase())
                                })
                        })
                    })
            }));
        }
        let limited = f.service.dispatch(&cmd(
            "xl",
            "workbench.explain",
            json!({"run": run, "limit": 0}),
        ));
        assert_eq!(code(&limited), "invalid_limit");

        // export: the solved plan lands on disk as JSON.
        let path = f.exports().join("plan.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let exported = f.call(
            "xe",
            "workbench.export",
            json!({"run": run, "path": path.to_str().unwrap()}),
        );
        assert_eq!(exported["ok"], true);
        let written: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(written.is_object());

        // rename survives.
        f.call(
            "ru",
            "workbench.run_update",
            json!({"run": run, "label": "matrix run"}),
        );
        let renamed = f
            .service
            .dispatch(&cmd("r", "workbench.run", json!({"run": run})))["run"]["label"]
            .clone();
        assert_eq!(renamed, "matrix run");
    }
}

#[test]
fn compare_reads_two_runs_and_runs_filter() {
    let mut f = fixture("compare");
    let dataset = f.first_demo_dataset("employee-scheduling");
    let mut ids = Vec::new();
    for (key, weights) in [
        ("e1", json!({})),
        ("e2", json!({"Preferred skill lacking": 0})),
    ] {
        let run = f.call(
            key,
            "workbench.evaluate",
            json!({"dataset": dataset, "overrides": {"weights": weights}}),
        )["run"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let finished = f.wait_finished(&run, Duration::from_secs(60));
        assert_eq!(finished["status"], "completed", "{finished}");
        ids.push(run);
    }
    // Settings are checked before any engine runs.
    for (id, overrides, expected) in [
        (
            "w1",
            json!({"weights": {"No such rule": 1}}),
            "unknown_constraint",
        ),
        (
            "w2",
            json!({"weights": {"Preferred skill lacking": 1_000_001}}),
            "invalid_weights",
        ),
        ("w3", json!({"solve": {"seconds": 0}}), "invalid_settings"),
        (
            "w4",
            json!({"termination": {"seconds": 5}}),
            "invalid_settings",
        ),
        ("w5", json!({"params": {"nope": 1}}), "unknown_parameter"),
    ] {
        let refused = f.service.dispatch(&cmd(
            id,
            "workbench.solve",
            json!({"dataset": dataset, "overrides": overrides}),
        ));
        assert_eq!(code(&refused), expected, "{overrides}");
    }
    let links = f.call(
        "related",
        "workbench.related",
        json!({"kind":"dataset","id":dataset}),
    );
    let edge = links["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == ids[0])
        .unwrap();
    assert!(edge["revision"].is_string());
    // A use shows how it ended, not only that it ran.
    let run = f.call("ended", "workbench.run", json!({"run":ids[0]}))["run"].clone();
    assert!(run["score"].is_string());
    assert_eq!(edge["score"], run["score"]);
    assert_eq!(edge["feasible"], run["feasible"]);
    assert!(edge["profile_name"].is_string(), "{edge}");
    let back = f.call(
        "related",
        "workbench.related",
        json!({"kind":"run","id":ids[0]}),
    );
    assert_eq!(back["items"][0]["id"], dataset);
    assert_eq!(back["items"][0]["revision"], edge["revision"]);
    let compared = f.call("c", "workbench.compare", json!({"runs": ids}));
    assert_eq!(compared["runs"].as_array().unwrap().len(), 2);
    // Different weights do not compare raw: both plans were judged again
    // under the first run's weights.
    assert_eq!(compared["judged_by"], ids[0], "{compared}");
    assert_eq!(
        compared["score_deltas"],
        json!([null, "0hard/0medium/0soft"])
    );
    assert_eq!(compared["kpis"][0]["deltas"], json!([null, 0.0]));
    assert_eq!(
        compared["constraints"][0]["deltas"],
        json!([null, "0hard/0medium/0soft"])
    );
    let constraints = compared["constraints"].as_array().unwrap();
    assert!(!constraints.is_empty());
    assert!(
        constraints
            .iter()
            .all(|c| c["scores"].as_array().unwrap().len() == 2)
    );
    assert!(
        compared["kpis"]
            .as_array()
            .unwrap()
            .iter()
            .all(|k| k["values"].as_array().unwrap().len() == 2)
    );
    let too_few = f
        .service
        .dispatch(&cmd("c1", "workbench.compare", json!({"runs": [ids[0]]})));
    assert_eq!(code(&too_few), "too_few");
    // Both models use Standard with an empty weight map, but the rules differ.
    let factory = f.first_demo_dataset("task-scheduling");
    let other = f.call("factory", "workbench.evaluate", json!({"dataset":factory}));
    let other_id = other["run"]["id"].as_str().unwrap();
    assert_eq!(
        f.wait_finished(other_id, Duration::from_secs(60))["status"],
        "completed"
    );
    for id in &ids {
        let mixed = f.service.dispatch(&cmd(
            "mixed",
            "workbench.compare",
            json!({"runs":[id,other_id]}),
        ));
        assert_eq!(code(&mixed), "mixed_models");
    }
    // A legacy run without retained input is still readable, never a baseline.
    let db = rusqlite::Connection::open(f.dir.join("service.db")).unwrap();
    db.execute(
        "UPDATE execution_input SET prepared=NULL WHERE run=?1",
        [&ids[1]],
    )
    .unwrap();
    let side = f.call("legacy-compare", "workbench.compare", json!({"runs":ids}));
    assert_eq!(side["side_by_side"], true);
    assert!(side["baseline_run"].is_null() && side["judged_by"].is_null());
    assert_eq!(side["score_deltas"], json!([]));
    assert_eq!(side["constraints"][0]["deltas"], json!([]));
    assert_eq!(side["kpis"][0]["deltas"], json!([]));
    // runs filters by dataset and status.
    let runs = f.call(
        "r",
        "workbench.runs",
        json!({"dataset": dataset, "status": "completed"}),
    )["runs"]
        .as_array()
        .unwrap()
        .len();
    assert!(runs >= 2);
}

#[test]
fn cancel_keeps_the_best_plan_as_incomplete() {
    let mut f = fixture("cancel");
    let dataset = f.first_demo_dataset("employee-scheduling");
    // A time limit long enough that the solve is still running when we
    // cancel it at the first score point.
    let run = f.call(
        "s",
        "workbench.solve",
        json!({"dataset": dataset, "overrides": {"solve": {"seconds": 30}}}),
    )["run"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let start = Instant::now();
    while f.points(&run) == 0 {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "no score history"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    f.call("c", "workbench.cancel", json!({"run": &run}));
    let finished = f.wait_finished(&run, Duration::from_secs(30));
    assert_eq!(finished["status"], "incomplete", "{finished}");
    assert!(finished["plan_digest"].as_str().is_some(), "{finished}");
    // cancelling a finished run is refused
    let again = f
        .service
        .dispatch(&cmd("c2", "workbench.cancel", json!({"run": &run})));
    assert_eq!(code(&again), "finished");
    // The next solve of the dataset is measured against this one.
    let next = f.call(
        "s2",
        "workbench.solve",
        json!({"dataset": dataset, "overrides": {"solve": {"seconds": 3}}}),
    )["run"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let next = f.wait_finished(&next, Duration::from_secs(60));
    assert_eq!(next["previous"]["id"], *run, "{next}");
}

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
#[test]
#[cfg_attr(
    target_os = "linux",
    ignore = "make acceptance: requires a user systemd manager"
)]
fn a_run_that_exceeds_its_memory_is_stopped_and_marked_failed() {
    let mut f = fixture("memory-cap");
    // Windows charges private committed pages, not the mapped executable.
    // Make the input alone exceed the cap, independent of the worker build.
    let plan = json!({
        "schedule":{"start":"2027-03-01T00:00","end":"2027-03-02T00:00"},
        "employees":[{"id":"ann","name":"a".repeat(33 * 1024 * 1024)},{"id":"bob"}],
        "shifts":[{"id":"a","start":"2027-03-01T07:00","end":"2027-03-01T15:00"}]
    });
    let dataset = f.call(
        "create",
        "workbench.dataset_create",
        json!({"model":"employee-scheduling","plan":plan}),
    )["dataset"]["id"]
        .clone();
    for (name, mb, expected) in [("small", 32, "failed"), ("normal", 4096, "completed")] {
        let result = f.call(
            name,
            "workbench.solve",
            json!({"dataset":dataset,"overrides":{"solve":{"seconds":1,"memory_mb":mb}}}),
        );
        let run = f.wait_finished(
            result["run"]["id"].as_str().unwrap(),
            Duration::from_secs(30),
        );
        assert_eq!(run["status"], expected, "{}", run["error"]);
        if expected == "failed" {
            assert_eq!(run["error"]["code"], "engine_failed");
        }
    }
}

#[cfg(target_os = "linux")]
fn engine_masks() -> Vec<usize> {
    use std::{fs, path::Path};
    let engine = Path::new(ENGINE).canonicalize().unwrap();
    let mut masks = Vec::new();
    for task in fs::read_dir("/proc/self/task").unwrap().flatten() {
        for pid in fs::read_to_string(task.path().join("children"))
            .unwrap_or_default()
            .split_whitespace()
        {
            let root = Path::new("/proc").join(pid);
            if fs::read_link(root.join("exe")).ok().as_ref() != Some(&engine) {
                continue;
            }
            let Ok(status) = fs::read_to_string(root.join("status")) else {
                continue;
            };
            let mask = status
                .lines()
                .find_map(|s| s.strip_prefix("Cpus_allowed_list:"))
                .unwrap()
                .trim()
                .parse::<usize>()
                .unwrap();
            masks.push(mask);
        }
    }
    masks
}

#[cfg(windows)]
fn engine_masks() -> Vec<usize> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::{
        Foundation::INVALID_HANDLE_VALUE,
        System::{Diagnostics::ToolHelp::*, Threading::*},
    };
    let mut masks = Vec::new();
    let engine = std::path::Path::new(ENGINE)
        .file_name()
        .unwrap()
        .to_str()
        .unwrap();
    // SAFETY: the snapshot and process handles are owned during each query;
    // entries and masks are writable for the duration of the API calls.
    unsafe {
        let raw = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        assert_ne!(raw, INVALID_HANDLE_VALUE);
        let snapshot = OwnedHandle::from_raw_handle(raw);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = Process32FirstW(snapshot.as_raw_handle(), &mut entry);
        while found != 0 {
            if entry.th32ParentProcessID == std::process::id() {
                let len = entry.szExeFile.iter().position(|c| *c == 0).unwrap();
                if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case(engine) {
                    let raw = OpenProcess(PROCESS_QUERY_INFORMATION, 0, entry.th32ProcessID);
                    if !raw.is_null() {
                        let child = OwnedHandle::from_raw_handle(raw);
                        let (mut mask, mut system) = (0, 0);
                        if GetProcessAffinityMask(child.as_raw_handle(), &mut mask, &mut system)
                            != 0
                        {
                            assert_eq!(mask.count_ones(), 1);
                            masks.push(mask.trailing_zeros() as usize);
                        }
                    }
                }
            }
            found = Process32NextW(snapshot.as_raw_handle(), &mut entry);
        }
    }
    masks
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
#[cfg_attr(
    target_os = "linux",
    ignore = "make acceptance: requires a user systemd manager and two CPUs"
)]
fn runs_are_pinned_to_distinct_cores() {
    let mut f = fixture("core-mask");
    f.service.set_parallel_solves(2);
    let dataset = f.first_demo_dataset("employee-scheduling");
    let ids = ["first", "second"].map(|key| {
        f.call(
            key,
            "workbench.solve",
            json!({"dataset":dataset,"overrides":{"solve":{"seconds":12}}}),
        )["run"]["id"]
            .as_str()
            .unwrap()
            .to_owned()
    });
    let start = Instant::now();
    loop {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "did not observe concurrent engines"
        );
        std::thread::sleep(Duration::from_millis(40));
        if !ids.iter().all(|id| f.points(id) > 0) {
            continue;
        }
        let masks = engine_masks();
        if masks.len() == 2 {
            assert_ne!(masks[0], masks[1]);
            break;
        }
    }
    for id in ids {
        f.call(&format!("stop-{id}"), "workbench.cancel", json!({"run":id}));
        assert_eq!(
            f.wait_finished(&id, Duration::from_secs(15))["status"],
            "incomplete"
        );
    }
}

#[test]
fn a_dead_worker_is_reported_instead_of_solving_forever() {
    let mut f = fixture("dead-worker");
    // Seed the dataset with the real engine, then point the solve at a
    // process that emits no events and exits at once. The fixture holds
    // ENV_LOCK, so the swap stays private to this test.
    let dataset = f.first_demo_dataset("employee-scheduling");
    let dead = if cfg!(windows) {
        r"C:\Windows\System32\whoami.exe"
    } else {
        // macOS has no /bin/false; /usr/bin/false is on every Unix.
        "/usr/bin/false"
    };
    // SAFETY: ENV_LOCK is held by the fixture.
    unsafe { std::env::set_var("STUDIO_WORKBENCH_ENGINE", dead) };
    let run = f.call("s", "workbench.solve", json!({"dataset": dataset}))["run"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let finished = f.wait_finished(&run, Duration::from_secs(30));
    assert_eq!(finished["status"], "failed", "{finished}");
    assert_eq!(finished["error"]["code"], "engine_failed", "{finished}");
}

#[test]
fn stock_optimizer_requires_opt_in_and_the_reviewed_plan() {
    let mut f = fixture("stock-source");
    let root = f.exports();
    let dataset = f.first_demo_dataset("employee-scheduling");
    let run = f.call("start", "workbench.evaluate", json!({"dataset":dataset}));
    let id = run["run"]["id"].as_str().unwrap();
    let saved = f.wait_finished(id, Duration::from_secs(30));
    let op = "workbench.export_optimizer";
    let mut args = json!({"run":id,"path":root.join("public")});
    let public = f.call("public", op, args.clone());
    assert_eq!(public["include_data"], false);
    assert!(!root.join("public/evaluate.json").exists());
    assert!(!root.join("public/solve.json").exists());
    assert_eq!(
        std::fs::read(root.join("public/Cargo.lock")).unwrap(),
        include_bytes!("../../../engine/Cargo.lock")
    );
    args["include_data"] = json!(true);
    args["path"] = json!(root.join("private"));
    assert_eq!(
        code(&f.service.dispatch(&cmd("stale", op, args.clone()))),
        "stale"
    );
    assert!(!root.join("private").exists());
    args["expected_plan"] = saved["plan_digest"].clone();
    let exported = f.call("private", op, args.clone());
    assert_eq!(f.call("private", op, args), exported);
    let metadata = std::fs::read_to_string(root.join("private/model.json")).unwrap();
    assert!(!metadata.contains(ENGINE));
    assert_eq!(
        serde_json::from_str::<Value>(&metadata).unwrap()["run"]["score"],
        saved["score"]
    );
    assert!(root.join("private/solve.json").is_file());
    for folder in ["public", "private"] {
        let dir = root.join(folder);
        let manifest = std::fs::read_to_string(dir.join("SHA256SUMS")).unwrap();
        for name in [
            "README.md",
            "check-plan.sh",
            "mapping.json",
            "input.v1.schema.json",
            "output.v1.schema.json",
        ] {
            assert!(dir.join(name).is_file());
            assert!(manifest.lines().any(|line| line.ends_with(name)));
        }
        let read = |name: &str| {
            serde_json::from_slice::<Value>(&std::fs::read(dir.join(name)).unwrap()).unwrap()
        };
        let mapping = read("mapping.json");
        assert_eq!(mapping["model"], "employee-scheduling");
        assert!(
            mapping["tables"]
                .as_array()
                .unwrap()
                .iter()
                .any(|table| table["path"] == "shifts")
        );
        assert!(!mapping["constraints"].as_array().unwrap().is_empty());
        assert!(mapping.get("demo_info").is_none());
        assert_eq!(
            read("input.v1.schema.json")["properties"]["plan"]["type"],
            "object"
        );
        assert_eq!(
            read("output.v1.schema.json")["properties"]["feasible"]["type"],
            "boolean"
        );
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn dispatch_source_export_is_guarded_and_retries_do_not_overwrite() {
    let mut f = fixture("dispatch-source");
    let root = f.exports();
    let op = "workbench.export_dispatch";
    let relative = f
        .service
        .dispatch(&cmd("relative", op, json!({"path":"dispatch-kit"})));
    assert_eq!(relative["code"], "invalid_path");
    let path = root.join("dispatch-kit");
    let args = json!({"path":path});
    let reply = f.call("kit", op, args.clone());
    assert_eq!(
        reply["path"],
        path.canonicalize().unwrap().to_string_lossy().as_ref()
    );
    assert!(path.join("SHA256SUMS").is_file());
    let source = path.join("dispatch/src/main.rs");
    std::fs::write(&source, "local changes").unwrap();
    assert_eq!(f.call("kit", op, args.clone()), reply);
    assert_eq!(
        f.service.dispatch(&cmd("again", op, args))["code"],
        "already_exists"
    );
    assert_eq!(std::fs::read_to_string(source).unwrap(), "local changes");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&f.dir, root.join("alias")).unwrap();
    let protected = [
        f.dir.join("kit"),
        root.join(".hidden"),
        #[cfg(unix)]
        root.join("alias/kit"),
    ];
    for (index, target) in protected.iter().enumerate() {
        let denied = f
            .service
            .dispatch(&cmd(&format!("deny-{index}"), op, json!({"path":target})));
        assert_eq!(denied["code"], "protected_path", "{denied}");
        assert!(!target.exists());
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn runs_survive_a_service_reopen_and_exports_are_guarded() {
    let mut f = fixture("reopen");
    let dataset = f.first_demo_dataset("employee-scheduling");
    let run = f.call("e", "workbench.evaluate", json!({"dataset": dataset}))["run"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    f.wait_finished(&run, Duration::from_secs(60));
    let exported = f.service.dispatch(&cmd(
        "x1",
        "workbench.export",
        json!({"run": run, "path": "plan"}),
    ));
    assert_eq!(code(&exported), "invalid_path");
    let sep = std::path::MAIN_SEPARATOR;
    let escaped = f.service.dispatch(&cmd(
        "x2",
        "workbench.export",
        json!({"dataset": dataset, "path": format!("{}{sep}..{sep}escape.json", f.dir.to_str().unwrap())}),
    ));
    assert_eq!(code(&escaped), "protected_path");
    f.call(
        "x3",
        "workbench.export",
        json!({"dataset": dataset, "path": f.exports().join("problem.json").to_str().unwrap()}),
    );
    // A fresh service on the same data dir: datasets, runs and history read
    // back from the store.
    f.service = Service::open(&f.dir).unwrap();
    let runs = f.call("r", "workbench.runs", json!({"status": "completed"}))["runs"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["id"] == *run)
        .count();
    assert_eq!(runs, 1, "run lost across reopen");
    let models = f.call("m", "workbench.models", json!({}))["models"]
        .as_array()
        .unwrap()
        .len();
    assert_eq!(models, 4);
}

#[test]
fn queued_solves_start_by_priority_within_the_parallel_limit() {
    let mut f = fixture("queue");
    f.service.set_parallel_solves(1);
    let dataset = f.first_demo_dataset("employee-scheduling");
    for (id, priority) in [("p-", json!(-1)), ("p11", json!(11)), ("pf", json!(5.5))] {
        let refused = f.service.dispatch(&cmd(
            id,
            "workbench.solve",
            json!({"dataset": dataset, "priority": priority}),
        ));
        assert_eq!(code(&refused), "invalid_priority", "{priority}");
    }
    let long = json!({"solve": {"seconds": 60}});
    let solve = |f: &mut Fixture, id: &str, priority: i64| -> String {
        f.call(
            id,
            "workbench.solve",
            json!({"dataset": dataset, "priority": priority, "overrides": long}),
        )["run"]["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let status = |f: &mut Fixture, run: &str| -> String {
        f.service
            .dispatch(&cmd("st", "workbench.run", json!({"run": run})))["run"]["status"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let first = solve(&mut f, "q1", 1);
    assert_eq!(status(&mut f, &first), "solving");
    let low = solve(&mut f, "q2", 1);
    let high = solve(&mut f, "q3", 9);
    assert_eq!(status(&mut f, &low), "queued");
    assert_eq!(status(&mut f, &high), "queued");
    // The only slot frees: the higher priority starts, though queued later.
    f.call("c1", "workbench.cancel", json!({"run": &first}));
    let start = Instant::now();
    while status(&mut f, &high) != "solving" {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "high never started"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(status(&mut f, &low), "queued");
    // A queued solve cancels at once, with nothing to keep.
    let cancelled = f.call("c2", "workbench.cancel", json!({"run": &low}))["run"].clone();
    assert_eq!(cancelled["status"], "incomplete", "{cancelled}");
    assert_eq!(cancelled["error"]["code"], "cancelled", "{cancelled}");
    f.call("c3", "workbench.cancel", json!({"run": &high}));
    let finished = f.wait_finished(&high, Duration::from_secs(60));
    assert_eq!(finished["status"], "incomplete", "{finished}");
}

// Upstream test_a_model_card_carries_its_summary_demos_and_latest_solve and
// test_the_engines_models_join_the_catalog_with_a_read_only_standard_profile.
#[test]
fn a_model_card_carries_its_levels_demos_and_latest_solve() {
    let mut f = fixture("card");
    let card = |f: &mut Fixture| -> Value {
        f.call("m", "workbench.models", json!({}))["models"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["id"] == "employee-scheduling")
            .unwrap()
            .clone()
    };
    let before = card(&mut f);
    assert!(before["latest_run"].is_null(), "{before}");
    let demo_ids: Vec<&Value> = before["demo_info"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| &d["id"])
        .collect();
    assert_eq!(
        demo_ids,
        before["demos"]
            .as_array()
            .unwrap()
            .iter()
            .collect::<Vec<_>>()
    );
    let model = f.call(
        "d",
        "workbench.model",
        json!({"model": "employee-scheduling"}),
    )["model"]
        .clone();
    let constraints = model["constraints"].as_array().unwrap();
    for level in ["hard", "medium", "soft"] {
        let counted = constraints.iter().filter(|c| c["level"] == level).count();
        assert_eq!(before["levels"][level], counted, "{level}");
    }
    assert!(
        constraints
            .iter()
            .all(|c| c["group"].as_str().is_some_and(|g| !g.is_empty()))
    );
    let profiles: Vec<(&Value, &Value)> = model["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (&p["name"], &p["read_only"]))
        .collect();
    assert_eq!(profiles, [(&json!("Standard"), &json!(true))]);

    let dataset = f.first_demo_dataset("employee-scheduling");
    let run = f.call(
        "s",
        "workbench.solve",
        json!({"dataset": dataset, "overrides": {"solve": {"seconds": 2}}}),
    )["run"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    f.wait_finished(&run, Duration::from_secs(60));
    assert_eq!(card(&mut f)["latest_run"]["id"], *run);
}

// Upstream test_a_run_is_named_with_its_dataset_and_profile_and_can_be_renamed
// and test_evaluate_scores_the_plan_as_it_stands.
#[test]
fn a_run_is_named_with_its_dataset_and_profile_and_can_be_renamed() {
    let mut f = fixture("naming");
    let dataset = f.first_demo_dataset("employee-scheduling");
    let evaluated = f.call("e", "workbench.evaluate", json!({"dataset": dataset}))["run"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let evaluated = f.wait_finished(&evaluated, Duration::from_secs(60));
    assert_eq!(evaluated["status"], "completed", "{evaluated}");
    let first = &evaluated["analysis"][0];
    assert!(first["match_count"].as_u64().is_some(), "{first}");
    assert!(first["matches"].as_array().unwrap().len() <= 3, "{first}");

    let run = f.call(
        "s",
        "workbench.solve",
        json!({"dataset": dataset, "overrides": {"solve": {"seconds": 2}}}),
    )["run"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    f.wait_finished(&run, Duration::from_secs(60));
    let name = f.call("d", "workbench.runs", json!({"dataset": dataset}))["runs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == *run)
        .unwrap()
        .clone();
    assert!(
        name["dataset_name"].as_str().is_some_and(|n| !n.is_empty()),
        "{name}"
    );
    assert_eq!(name["profile_name"], "Standard", "{name}");
    assert!(name["label"].is_null(), "{name}");
    assert!(name["elapsed_ms"].is_u64(), "{name}");
    assert_eq!(name["seconds"], 2, "{name}");

    let renamed = f.call(
        "r1",
        "workbench.run_update",
        json!({"run": run, "label": "  First try "}),
    );
    assert_eq!(renamed["run"]["label"], "First try");
    let read = f.call("r", "workbench.run", json!({"run": run}));
    assert_eq!(read["run"]["label"], "First try");
    let cleared = f.call(
        "r2",
        "workbench.run_update",
        json!({"run": run, "label": ""}),
    );
    assert!(cleared["run"]["label"].is_null(), "{cleared}");
    let long = f.service.dispatch(&cmd(
        "r3",
        "workbench.run_update",
        json!({"run": run, "label": "x".repeat(121)}),
    ));
    assert_eq!(code(&long), "invalid_label");
}

// Upstream test_a_dead_worker_is_reported_instead_of_solving_forever: a
// run whose worker died with the service before it fails as interrupted
// when the service opens again, and frees its queue slot.
#[test]
fn a_solve_orphaned_by_a_dead_service_fails_as_interrupted() {
    let mut f = fixture("orphan");
    f.service.set_parallel_solves(1);
    let dataset = f.first_demo_dataset("employee-scheduling");
    let run = f.call("e", "workbench.evaluate", json!({"dataset": dataset}))["run"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    f.wait_finished(&run, Duration::from_secs(60));
    // The service died mid-solve: the store still says solving.
    rusqlite::Connection::open(f.dir.join("service.db"))
        .unwrap()
        .execute(
            "UPDATE wb_runs SET status='solving', kind='solve', finished_at=NULL WHERE id=?1",
            [&run],
        )
        .unwrap();
    f.service = Service::open(&f.dir).unwrap();
    f.service.set_parallel_solves(1);
    let orphan = f.call("r", "workbench.run", json!({"run": run}))["run"].clone();
    assert_eq!(orphan["status"], "failed", "{}", orphan["error"]);
    assert_eq!(orphan["error"]["code"], "solve_interrupted", "{orphan}");
    let next = f.call(
        "s",
        "workbench.solve",
        json!({"dataset": dataset, "overrides": {"solve": {"seconds": 1}}}),
    )["run"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let status = f.call("n", "workbench.run", json!({"run": next}))["run"]["status"].clone();
    assert_eq!(status, "solving", "the orphan still holds the only slot");
    f.wait_finished(&next, Duration::from_secs(60));
}

#[test]
fn roads_follow_the_network_setting() {
    let mut f = fixture("road-network");
    let args = json!({"dataset": f.first_demo_dataset("field-service-routing")});
    // A copy changes nothing to measure, so it waits for no road map.
    let copy = f.call(
        "copy",
        "workbench.dataset_patch",
        json!({"dataset": args["dataset"], "operations": []}),
    );
    assert_eq!(copy["dataset"]["parent_id"], args["dataset"]);
    assert!(!f.dir.join("roads").exists(), "a copy fetched roads");
    // Downloads are allowed here, and a list preview still starts none.
    let preview = json!({"dataset": args["dataset"], "local_only": true});
    let refused = f
        .service
        .dispatch(&cmd("preview", "workbench.view", preview.clone()));
    assert_eq!(code(&refused), "roads_required", "{refused}");
    assert!(!f.dir.join("roads").exists(), "a preview fetched roads");
    for (key, disabled, reason) in [
        ("network.offline", true, "offline"),
        ("network.openstreetmap", false, "openstreetmap_off"),
    ] {
        f.call(key, "settings.set", json!({"key":key,"value":disabled}));
        let status = f.call("status", "workbench.roads", args.clone());
        assert_eq!(status["roads"]["cached"], false);
        assert_eq!(status["roads"]["blocked"], reason);
        for op in ["workbench.evaluate", "workbench.solve", "workbench.view"] {
            let response = f
                .service
                .dispatch(&cmd(&format!("{reason}-{op}"), op, args.clone()));
            assert_eq!(code(&response), reason, "{response}");
            assert_eq!(
                response["error"],
                "Road downloads are off in Settings → Network"
            );
        }
        f.call(
            &format!("restore-{key}"),
            "settings.reset",
            json!({"key":key}),
        );
    }
    copy_networks(&map_cache(), &f.dir.join("roads"));
    let accepted = f.call("online", "workbench.evaluate", args.clone());
    let finished = f.wait_finished(
        accepted["run"]["id"].as_str().unwrap(),
        Duration::from_secs(900),
    );
    assert_eq!(finished["status"], "completed", "{finished}");
    copy_networks(&f.dir.join("roads"), &map_cache());
    f.call(
        "offline-again",
        "settings.set",
        json!({"key":"network.offline","value":true}),
    );
    let cached = f.call("cached", "workbench.roads", args.clone());
    assert_eq!(cached["roads"]["cached"], true);
    assert!(cached["roads"]["blocked"].is_null());
    f.call("local-view", "workbench.view", args);
    f.call("local-preview", "workbench.view", preview);
}
#[test]
fn solve_limits_are_one_off_and_network_preferences_persist() {
    let mut f = fixture("settings");
    let start = f.call("g", "settings.get", json!({}));
    let value = |view: &Value, key: &str| -> Value {
        view["values"]
            .as_array()
            .and_then(|v| v.iter().find(|p| p["key"] == key))
            .cloned()
            .unwrap_or_else(|| panic!("no {key} in {view}"))
    };
    assert_eq!(value(&start, "network.offline")["source"], "default");
    for key in [
        "solving.seconds",
        "solving.unimproved_seconds",
        "solving.parallel_solves",
    ] {
        let refused = f
            .service
            .dispatch(&cmd(key, "settings.set", json!({"key":key,"value":5})));
        assert_eq!(code(&refused), "unknown_setting");
    }
    let dataset = f.first_demo_dataset("employee-scheduling");
    let run = f.call(
        "one",
        "workbench.solve",
        json!({"dataset": dataset,
        "overrides":{"solve":{"seconds":2,"unimproved_seconds":1}}, "priority":7}),
    );
    assert_eq!(run["run"]["priority"], 7);
    let finished = f.wait_finished(run["run"]["id"].as_str().unwrap(), Duration::from_secs(60));
    assert_eq!(finished["status"], "completed", "{finished}");
    assert_eq!(finished["config"]["solve"]["seconds"], 2);
    assert_eq!(finished["config"]["solve"]["unimproved_seconds"], 1);
    let next = f.call("next", "workbench.settings", json!({"dataset":dataset}));
    assert_eq!(next["settings"]["solve"]["seconds"], 60);
    assert_eq!(next["settings"]["solve"]["unimproved_seconds"], 20);

    f.call(
        "off",
        "settings.set",
        json!({"key":"network.offline","value":true}),
    );
    f.service = Service::open(&f.dir).unwrap();
    let view = f.call("g2", "settings.get", json!({}));
    assert_eq!(value(&view, "network.offline")["value"], true);

    // Reset a section, then everything.
    let network = f.call("rs", "settings.reset", json!({"section":"network"}));
    assert_eq!(value(&network, "network.offline")["source"], "default");
    let all = f.call("ra2", "settings.reset", json!({}));
    assert!(
        all["values"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["source"] == "default"),
        "{all}"
    );
}

#[test]
fn map_style_round_trips_and_rejects_other_values() {
    let mut f = fixture("style");
    let mut create = |name: &str| {
        let result = f.service.dispatch(&cmd(
            name,
            "project.create",
            json!({"name":name,"data_dir":f.dir.join(name)}),
        ));
        result["project"]["id"].as_str().unwrap().to_owned()
    };
    let project = create("first");
    let other = create("second");
    let read = cmd("get", "settings.map_style", json!({"project":project}));
    let set = |id: &str, style: &str| {
        cmd(
            id,
            "settings.set_map_style",
            json!({"project":project,"style":style}),
        )
    };
    let refused = f.service.dispatch(&set("bad", "neon"));
    assert_eq!(code(&refused), "invalid_setting", "{refused}");
    let hacker = set("hacker", "hacker");
    let receipt = f.service.dispatch(&hacker);
    assert_eq!(receipt["ok"], true, "{receipt}");
    assert_eq!(f.service.dispatch(&read)["style"], "hacker");
    f.service = Service::open(&f.dir).unwrap();
    assert_eq!(f.service.dispatch(&read)["style"], "hacker");
    for style in ["grid", "schematic", "original"] {
        let changed = f.service.dispatch(&set(style, style));
        assert_eq!(changed["ok"], true, "{changed}");
        assert_eq!(f.service.dispatch(&hacker), receipt);
        assert_eq!(f.service.dispatch(&read)["style"], style);
        let untouched = f.service.dispatch(&cmd(
            "other",
            "settings.map_style",
            json!({"project":other}),
        ));
        assert_eq!(untouched["style"], "original", "{untouched}");
    }
    let unknown = f.service.dispatch(&cmd(
        "unknown",
        "settings.set_map_style",
        json!({"project":"missing", "style":"grid"}),
    ));
    assert_eq!(code(&unknown), "unknown_project", "{unknown}");
}

#[test]
fn problems_share_stock_models_without_owning_them() {
    let mut f = fixture("problem-sharing");
    let a = f.call("a", "problem.create", json!({"name":"North"}))["problem"]["id"].clone();
    let b = f.call("b", "problem.create", json!({"name":"South"}))["problem"]["id"].clone();
    for (id, problem, model) in [
        ("a1", &a, MODELS[0]),
        ("a2", &a, MODELS[1]),
        ("b1", &b, MODELS[0]),
    ] {
        f.call(
            id,
            "problem.link",
            json!({"problem":problem,"kind":"model","target":model}),
        );
    }
    let count = |f: &mut Fixture, p: &Value| {
        f.call(
            "read",
            "problem.targets",
            json!({"problem":p,"kind":"model"}),
        )["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|x| x["linked"] == true)
            .count()
    };
    assert_eq!(count(&mut f, &a), 2);
    f.call(
        "detach",
        "problem.unlink",
        json!({"problem":a,"kind":"model","target":MODELS[0]}),
    );
    assert_eq!(count(&mut f, &a), 1);
    f.call(
        "delete",
        "problem.delete",
        json!({"problem":a,"problem_revision":1}),
    );
    f.service = Service::open(&f.dir).unwrap();
    assert_eq!(count(&mut f, &b), 1);
    assert_eq!(
        f.call("list", "problem.list", json!({}))["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}
#[test]
fn a_run_keeps_its_submitted_definition_after_detach_and_archive() {
    let mut f = fixture("problem-origin");
    let dataset = f.first_demo_dataset(MODELS[0]);
    let p = f.call("p", "problem.create", json!({"name":"Night"}))["problem"]["id"].clone();
    let args = json!({"dataset":dataset,"problem":p,"problem_revision":1});
    let run = f.call("e", "workbench.evaluate", args.clone())["run"]["id"].clone();
    f.call(
        "edit",
        "problem.update",
        json!({"problem":p,"problem_revision":1,"name":"Winter","definition":"Cover every shift"}),
    );
    assert_eq!(
        f.service.dispatch(&cmd("late", "workbench.evaluate", args))["code"],
        "conflict"
    );
    let r = f.call("get", "workbench.run", json!({"run":run}));
    assert_eq!(r["run"]["problem_name"], "Night");
    assert_eq!(r["run"]["problem_revision"], 1);
    for op in ["problem.unlink", "problem.link"] {
        let moved =
            f.service
                .dispatch(&cmd(op, op, json!({"problem":p,"kind":"run","target":run})));
        assert_eq!(moved["code"], "owned", "{moved}");
    }
    f.call(
        "archive",
        "problem.delete",
        json!({"problem":p,"problem_revision":2}),
    );
    let r = f.call("again", "workbench.run", json!({"run":run}));
    assert_eq!(r["run"]["problem_name"], "Night");
    assert_eq!(
        f.call(
            "old",
            "problem.get",
            json!({"problem":p,"problem_revision":1})
        )["problem"]["name"],
        "Night"
    );
}
#[test]
fn unfiled_work_is_filed_once_and_scoped_lists_show_only_their_own() {
    let mut f = fixture("problem-file");
    let dataset = f.first_demo_dataset(MODELS[0]);
    let a = f.call("a", "problem.create", json!({"name":"Bakery"}))["problem"]["id"].clone();
    let b = f.call("b", "problem.create", json!({"name":"Pharmacy"}))["problem"]["id"].clone();
    let owned = f.call(
        "owned",
        "workbench.evaluate",
        json!({"dataset":dataset,"problem":a,"problem_revision":1}),
    )["run"]["id"]
        .clone();
    let loose =
        f.call("loose", "workbench.evaluate", json!({"dataset":dataset}))["run"]["id"].clone();
    let file = |f: &mut Fixture, key: &str, p: &Value, run: &Value| {
        f.service.dispatch(&cmd(
            key,
            "problem.file",
            json!({"problem":p,"kind":"run","target":run}),
        ))
    };
    assert_eq!(file(&mut f, "steal", &b, &owned)["code"], "owned");
    assert_eq!(file(&mut f, "file", &b, &loose)["ok"], true);
    assert_eq!(file(&mut f, "again", &a, &loose)["code"], "owned");
    f.call(
        "unlink-input",
        "problem.unlink",
        json!({"problem":a,"kind":"dataset","target":dataset}),
    );
    let targets = f.call(
        "used",
        "problem.targets",
        json!({"problem":a,"kind":"dataset"}),
    );
    assert!(
        targets["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["id"] == dataset && d["linked"] == false && d["used"] == true)
    );
    let runs = |f: &mut Fixture, p: &Value| {
        f.call("list", "problem.targets", json!({"problem":p,"kind":"run"}))["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["id"].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(runs(&mut f, &a), std::slice::from_ref(&owned));
    assert_eq!(runs(&mut f, &b), std::slice::from_ref(&loose));
    let listed = |f: &mut Fixture, args: Value| {
        f.call("runs", "workbench.runs", args)["runs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["id"].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        listed(&mut f, json!({"problem":b})),
        std::slice::from_ref(&loose)
    );
    assert_eq!(listed(&mut f, json!({"unfiled":true})), Vec::<Value>::new());
    let first = f.call("t1", "workbench.runs", json!({"known":""}));
    assert!(first["runs"].is_array(), "{first}");
    let again = f.call("t2", "workbench.runs", json!({"known":first["token"]}));
    assert_eq!(again["unchanged"], true, "{again}");
    f.call(
        "name",
        "workbench.run_update",
        json!({"run":owned,"label":"Second try"}),
    );
    let renamed = f.call("t3", "workbench.runs", json!({"known":first["token"]}));
    assert!(renamed["runs"].is_array(), "{renamed}");
    let activity = f.call("act", "problem.activity", json!({"problem":a}));
    assert_eq!(activity["items"][0]["id"], owned, "{activity}");
    assert_eq!(activity["items"][0]["kind"], "run");
    let ended = f.call("end", "workbench.run", json!({"run":owned}))["run"].clone();
    assert!(ended["score"].is_string(), "{ended}");
    for key in ["score", "feasible", "profile_name"] {
        assert_eq!(activity["items"][0][key], ended[key], "{key}");
    }
    f.call(
        "share",
        "problem.link",
        json!({"problem":b,"kind":"dataset","target":dataset}),
    );
    let shared = |f: &mut Fixture, p: &Value| {
        f.call(
            "s",
            "problem.targets",
            json!({"problem":p,"kind":"dataset"}),
        )["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["id"] == dataset)
            .unwrap()["also"]
            .clone()
    };
    assert_eq!(shared(&mut f, &a), json!([{"id":b,"name":"Pharmacy"}]));
    assert_eq!(shared(&mut f, &b), json!([]), "unlinked from the first");
    assert_eq!(activity["counts"]["model"], 1, "its model is used here");
    assert_eq!(activity["counts"]["dataset"], 1);
    assert!(activity["items"][0]["model_name"].is_string(), "{activity}");
    let filed = f.call("get", "workbench.run", json!({"run":loose}));
    assert_eq!(filed["run"]["problem_name"], "Pharmacy");
    assert!(filed["run"]["problem_revision"].is_null(), "{filed}");
}
#[test]
fn a_problem_prefers_its_own_profile_without_changing_the_model_default() {
    let mut f = fixture("problem-profile");
    let dataset = f.first_demo_dataset(MODELS[0]);
    let bakery = f.call("a", "problem.create", json!({"name":"Bakery"}))["problem"]["id"].clone();
    let pharmacy =
        f.call("b", "problem.create", json!({"name":"Pharmacy"}))["problem"]["id"].clone();
    let profile = f.call(
        "p",
        "workbench.profile_save",
        json!({"model":MODELS[0],"name":"Distance first","copy_from":"Standard"}),
    )["profile"]["id"]
        .clone();
    f.call(
        "prefer",
        "problem.prefer",
        json!({"problem":bakery,"model":MODELS[0],"profile":profile}),
    );
    let used = |f: &mut Fixture, key: &str, problem: &Value, extra: Value| {
        let mut args = json!({"dataset":dataset,"problem":problem,"problem_revision":1});
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        f.call(key, "workbench.evaluate", args)["run"]["profile"].clone()
    };
    assert_eq!(used(&mut f, "bakery", &bakery, json!({})), profile);
    assert_ne!(used(&mut f, "pharmacy", &pharmacy, json!({})), profile);
    assert_ne!(
        used(&mut f, "explicit", &bakery, json!({"profile":"Standard"})),
        profile
    );
    let models = f.call(
        "models",
        "problem.targets",
        json!({"problem":bakery,"kind":"model"}),
    );
    let row = models["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == MODELS[0])
        .unwrap();
    assert_eq!(row["profile_name"], "Distance first");
    // Editing the shared profile leaves the Problem on the version it chose.
    f.call(
        "edit",
        "workbench.profile_save",
        json!({"model":MODELS[0],"profile":profile,"name":"Distance first","expected_revision":1,
               "settings":{"solve":{"seconds":7}}}),
    );
    let seconds = |f: &mut Fixture, extra: Value| {
        let mut args = json!({"dataset":dataset,"problem":bakery});
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let s = f.call("settings", "workbench.settings", args);
        (
            s["profile_revision"].clone(),
            s["settings"]["solve"]["seconds"].clone(),
        )
    };
    assert_eq!(seconds(&mut f, json!({})).0, 1);
    assert_ne!(seconds(&mut f, json!({})).1, 7);
    assert_eq!(
        seconds(&mut f, json!({"profile":profile})),
        (json!(2), json!(7))
    );
    let prefer = |f: &mut Fixture, key: &str| {
        f.call(
            key,
            "problem.prefer",
            json!({"problem":bakery,"model":MODELS[0],"profile":profile}),
        )
    };
    prefer(&mut f, "adopt");
    assert_eq!(seconds(&mut f, json!({})), (json!(2), json!(7)));
    let kept = f.service.dispatch(&cmd(
        "delete-used",
        "workbench.profile_delete",
        json!({"model":MODELS[0],"profile":profile,"confirmed":true}),
    ));
    assert_eq!(kept["code"], "in_use", "{kept}");
    f.call(
        "clear",
        "problem.prefer",
        json!({"problem":bakery,"model":MODELS[0]}),
    );
    assert_ne!(used(&mut f, "cleared", &bakery, json!({})), profile);
}
#[test]
fn a_directory_is_not_a_problem_and_two_sources_have_distinct_histories() {
    let mut f = fixture("problem-sources");
    let path = f.dir.with_extension("sources");
    std::fs::create_dir_all(&path).unwrap();
    std::fs::write(path.join("one.lp"), [0xff]).unwrap();
    let dir = f.call("dir", "directory.select", json!({"path":path}));
    assert_eq!(
        f.call("read", "problem.list", json!({}))["items"],
        json!([])
    );
    assert_eq!(
        f.call("files", "formulation.list", json!({}))["items"],
        json!([])
    );
    let snapshot = |f: &mut Fixture, key: &str, v: &str| {
        f.call(
            key,
            "project.open",
            json!({"path":dir["path"],"files":{"one.lp":v,"two.mps":"B"}}),
        )
    };
    snapshot(&mut f, "first", "A");
    let list = |f: &mut Fixture| {
        f.call("files", "formulation.list", json!({}))["items"]
            .as_array()
            .unwrap()
            .clone()
    };
    let files = list(&mut f);
    assert_eq!(files.len(), 2);
    let p = f.call("p", "problem.create", json!({"name":"Assignment"}))["problem"]["id"].clone();
    let link = f.call(
        "link",
        "formulation.link",
        json!({"directory":dir["id"],"file":"one.lp","problem":p}),
    );
    let old = files
        .iter()
        .find(|r| r["id"] == link["formulation"])
        .unwrap();
    snapshot(&mut f, "second", "C");
    let reply = f.call(
        "members",
        "problem.targets",
        json!({"kind":"formulation","problem":p}),
    );
    let linked: Vec<_> = reply["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["linked"] == true)
        .collect();
    assert_eq!(linked.len(), 1);
    assert_eq!(linked[0]["id"], old["id"]);
    assert_ne!(linked[0]["digest"], old["digest"]);
    assert_eq!(linked[0]["version"], 2);
    let other = f.call("q", "problem.create", json!({"name":"Other"}))["problem"]["id"].clone();
    let taken = f.service.dispatch(&cmd(
        "take",
        "formulation.link",
        json!({"directory":dir["id"],"file":"one.lp","problem":other}),
    ));
    assert_eq!(taken["code"], "owned", "{taken}");
    let activity = f.call("act", "problem.activity", json!({"problem":p}));
    assert_eq!(activity["items"][0]["name"], "one.lp", "{activity}");
    assert_eq!(activity["items"][0]["detail"], "v2");
    assert_eq!(activity["counts"]["formulation"], 1);
    // Restoring the first content is version 1 again, and both stay readable.
    snapshot(&mut f, "third", "A");
    let now = list(&mut f);
    let now = now.iter().find(|r| r["id"] == old["id"]).unwrap();
    assert_eq!(now["version"], 1);
    assert_eq!(now["digest"], old["digest"]);
    let history = f.call(
        "v",
        "formulation.versions",
        json!({"formulation":old["id"]}),
    );
    let history = history["versions"].as_array().unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0]["version"], 2);
    let first = f.call(
        "bytes",
        "artifact.get",
        json!({"sha256":history[1]["digest"],"preview":true}),
    );
    assert_eq!(first["preview"], "A");
    std::fs::remove_file(path.join("one.lp")).unwrap();
    std::fs::remove_dir(path).unwrap();
}
