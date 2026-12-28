//! S06 acceptance for the plan view, the changes of a replan and Fill:
//! upstream's own cases on the toy roster — a plan drawn as
//! boards, a model without a view saying so, fill ranking each open shift
//! and applying one as a child dataset, fill reading a run's plan, freezes
//! refused by a model without time — plus the changes of a replan.

use serde_json::{Value, json};
use std::time::{Duration, Instant};
use studio_service::dispatch::{Command, Service};

const TESTKIT: &str = if cfg!(windows) {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../target/workbench/workbench-testkit.exe"
    )
} else {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../target/workbench/workbench-testkit"
    )
};

static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Bench {
    _guard: std::sync::MutexGuard<'static, ()>,
    dir: std::path::PathBuf,
    service: Service,
    n: u64,
}

impl Drop for Bench {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

fn bench(name: &str) -> Bench {
    let guard = ENV_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    // SAFETY: the lock keeps tests from racing on the variable.
    unsafe { std::env::set_var("STUDIO_WORKBENCH_ENGINE", TESTKIT) };
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("studio-insight-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let service = Service::open(&dir).unwrap();
    Bench {
        _guard: guard,
        dir,
        service,
        n: 0,
    }
}

impl Bench {
    fn send(&mut self, op: &str, args: Value) -> Value {
        self.n += 1;
        self.service.dispatch(&Command {
            v: 1,
            id: format!("c{}", self.n),
            project: None,
            expected_revision: None,
            op: op.into(),
            args,
            actor: "ui".into(),
        })
    }

    fn call(&mut self, op: &str, args: Value) -> Value {
        let out = self.send(op, args);
        assert_eq!(out["ok"], true, "{op} -> {out}");
        out
    }

    fn refused(&mut self, op: &str, args: Value) -> String {
        let out = self.send(op, args);
        assert_eq!(out["ok"], false, "{op} was not refused: {out}");
        out["code"].as_str().unwrap_or_default().to_string()
    }

    fn demo(&mut self) -> Value {
        self.call(
            "workbench.dataset_create",
            json!({"model": "toy", "demo": ""}),
        )["dataset"]
            .clone()
    }

    fn solve(&mut self, dataset: &Value, seconds: u64) -> Value {
        let id = self.call(
            "workbench.solve",
            json!({"dataset": dataset["id"], "overrides": {"solve": {"seconds": seconds}}}),
        )["run"]["id"]
            .clone();
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let run = self.call("workbench.run", json!({"run": id}))["run"].clone();
            if run["status"] != "queued" && run["status"] != "solving" {
                return run;
            }
            assert!(Instant::now() < deadline, "run did not finish: {run}");
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

#[test]
fn a_plan_is_drawn_as_boards_and_a_model_without_a_view_says_so() {
    let mut wb = bench("boards");
    let dataset = wb.demo();
    assert_eq!(
        wb.call("workbench.model", json!({"model": "toy"}))["model"]["view"],
        "assignments"
    );
    let view = wb.call("workbench.view", json!({"dataset": dataset["id"]}))["view"].clone();
    assert_eq!(view["kind"], "assignments");
    let [ref board] = view["boards"].as_array().unwrap()[..] else {
        panic!("one board: {view}")
    };
    assert_eq!(board["unassigned"].as_array().unwrap().len(), 6);
    let lanes: Vec<String> = board["lanes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["label"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(lanes, ["nurse-0", "nurse-1", "nurse-2"]);
    // A run's plan is drawn under the settings it was solved with.
    let run = wb.solve(&dataset, 1);
    let drawn = wb.call("workbench.view", json!({"run": run["id"]}))["view"].clone();
    assert_eq!(drawn["kind"], "assignments");
    let db = rusqlite::Connection::open(wb.dir.join("service.db")).unwrap();
    db.execute("INSERT INTO wb_models(id,name,source,engine,version,manifest,registered_at) VALUES ('plain','Plain','','','','{\"model\":\"plain\"}','0')",[]).unwrap();
    db.execute(
        "UPDATE wb_datasets SET model='plain' WHERE id=?1",
        [dataset["id"].as_str().unwrap()],
    )
    .unwrap();
    assert_eq!(
        wb.refused("workbench.view", json!({"dataset":dataset["id"]})),
        "no_view"
    );
}

#[test]
fn fill_ranks_each_open_shift_and_applying_one_makes_a_child_dataset() {
    let mut wb = bench("fill");
    let dataset = wb.demo();
    let options = wb.call(
        "workbench.fill",
        json!({"dataset": dataset["id"], "top": 2}),
    );
    assert_eq!(
        options["source"],
        format!("dataset {}", dataset["id"].as_str().unwrap())
    );
    let items: Vec<String> = options["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        items,
        [
            "Shift#0", "Shift#1", "Shift#2", "Shift#3", "Shift#4", "Shift#5"
        ]
        .map(str::to_string)
    );
    let best = options["items"][0]["options"][0].clone();
    // Any nurse but the avoided first one: the shift is covered and no soft point is lost.
    assert!(best["id"] == "Nurse#1" || best["id"] == "Nurse#2", "{best}");
    assert_eq!(best["delta"], "1hard/0soft");
    assert_eq!(
        best["changes"],
        json!([{"constraint": "Unassigned shift", "level": "hard", "delta": "1hard/0soft"}])
    );
    assert!(options["revision"].is_string());
    assert_eq!(
        wb.refused(
            "workbench.fill_apply",
            json!({"dataset": dataset["id"], "item": "Shift#0", "value": best["id"]})
        ),
        "invalid_argument"
    );
    let applied = wb.call(
        "workbench.fill_apply",
        json!({"dataset": dataset["id"], "item": "Shift#0", "value": best["id"], "expected_revision":options["revision"]}),
    );
    wb.n -= 1;
    assert_eq!(wb.call("workbench.fill_apply",json!({"dataset": dataset["id"], "item": "Shift#0", "value": best["id"], "expected_revision":options["revision"]})),applied);
    let child = &applied["dataset"];
    assert_eq!(
        (child["parent_id"].clone(), child["origin"].clone()),
        (dataset["id"].clone(), json!("fill"))
    );
    assert_eq!(
        child["patch"],
        json!([{
            "op": "fill",
            "item": "Shift#0",
            "item_label": options["items"][0]["label"],
            "value": best["id"],
            "value_label": best["label"],
        }])
    );
    assert!(best["label"].is_string(), "{best}");
    let plan = wb.call(
        "workbench.dataset",
        json!({"dataset": child["id"], "include_plan": true}),
    )["dataset"]["plan"]
        .clone();
    let nurse: i64 = best["id"]
        .as_str()
        .unwrap()
        .split('#')
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(plan["shifts"][0]["nurse_idx"], json!(nurse));
    let left: Vec<String> = wb.call("workbench.fill", json!({"dataset": child["id"]}))["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        left,
        ["Shift#1", "Shift#2", "Shift#3", "Shift#4", "Shift#5"].map(str::to_string)
    );
    assert_eq!(
        wb.refused(
            "workbench.fill_apply",
            json!({"dataset": dataset["id"], "item": "Shift#1", "value": "Nurse#7", "expected_revision":options["revision"]})
        ),
        "unknown_value"
    );
    assert_eq!(
        wb.refused(
            "workbench.fill",
            json!({"dataset": dataset["id"], "top": 51})
        ),
        "invalid_top"
    );
}

#[test]
fn placements_require_one_source_and_reject_changed_data() {
    let mut wb = bench("stale");
    let dataset = wb.demo();
    let id = &dataset["id"];
    for op in ["workbench.fill", "workbench.view", "workbench.edits"] {
        assert_eq!(wb.refused(op, json!({})), "one_source");
        assert_eq!(
            wb.refused(op, json!({"dataset":id,"run":"other"})),
            "one_source"
        );
    }
    let edits = wb.call("workbench.edits", json!({"dataset":id}));
    assert_eq!(edits["revision"], dataset["revision"]);
    assert!(
        edits["edits"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["id"] == "shift_cancelled"),
        "{edits}"
    );
    let ranked = wb.call(
        "workbench.fill",
        json!({"dataset":id,"items":["Shift#0"],"top":50}),
    );
    assert_eq!(
        wb.refused(
            "workbench.fill_apply",
            json!({"dataset":id,"item":"Shift#0"})
        ),
        "invalid_choice"
    );
    wb.call("workbench.dataset_patch",json!({"dataset":id,"in_place":true,"expected_revision":dataset["revision"],"operations":[{"op":"replace","path":"/shifts/[id=0]/pinned","value":true}]}));
    let cancel = |revision: &Value| {
        json!({"dataset":id,"expected_revision":revision,
        "edits":[{"edit":"shift_cancelled","args":{"shift":"1"}}]})
    };
    assert_eq!(
        wb.refused("workbench.dataset_patch", cancel(&edits["revision"])),
        "stale"
    );
    let refreshed = wb.call("workbench.edits", json!({"dataset":id}));
    let child = wb.call("workbench.dataset_patch", cancel(&refreshed["revision"]));
    assert_eq!(child["dataset"]["parent_id"], *id);
    assert_eq!(wb.refused("workbench.fill_apply",json!({"dataset":id,"item":"Shift#0","value":ranked["items"][0]["options"][0]["id"],"expected_revision":ranked["revision"]})),"stale");
}

#[test]
fn fill_reads_a_runs_plan() {
    let mut wb = bench("fill-run");
    let dataset = wb.demo();
    let run = wb.solve(&dataset, 1);
    // A solved plan has no open shift; naming one ranks its alternatives.
    let open = wb.call("workbench.fill", json!({"run": run["id"]}))["items"].clone();
    assert_eq!(open, json!([]));
    let moved = wb.call(
        "workbench.fill",
        json!({"run": run["id"], "items": ["Shift#2"], "top": 3}),
    )["items"][0]["options"]
        .clone();
    assert_eq!(moved.as_array().unwrap().len(), 3);
    assert_eq!(moved[0]["feasible"], true);
}

#[test]
fn a_replan_reports_what_stayed_moved_opened_or_was_added() {
    let mut wb = bench("changes");
    let dataset = wb.demo();
    let first = wb.solve(&dataset, 1);
    let child = wb.patch_replan(&dataset, &first);
    let second = wb.solve(&child, 1);
    let changes = wb.call("workbench.changes", json!({"run": second["id"]}));
    assert_eq!(changes["against"]["id"], first["id"]);
    let after = wb.call("workbench.view", json!({"run": second["id"]}))["view"].clone();
    let total: usize = ["moved", "added", "opened"]
        .iter()
        .map(|k| changes[*k].as_array().unwrap().len())
        .sum();
    let items: usize = after["boards"].as_array().unwrap()[0]["lanes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["items"].as_array().unwrap().len())
        .sum::<usize>()
        + after["boards"][0]["unassigned"].as_array().unwrap().len();
    assert_eq!(total + changes["stayed"].as_u64().unwrap() as usize, items);
    assert_eq!(changes["removed"].as_array().unwrap().len(), 1, "{changes}");
}

impl Bench {
    fn patch_replan(&mut self, dataset: &Value, run: &Value) -> Value {
        self.call(
            "workbench.dataset_patch",
            json!({"dataset": dataset["id"], "from_run": run["id"],
                   "edits": [{"edit": "shift_cancelled", "args": {"shift": "0"}}]}),
        )["dataset"]
            .clone()
    }
}
