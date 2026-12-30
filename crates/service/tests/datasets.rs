//! S05 acceptance for datasets and profiles: upstream's own
//! tests/test_workbench.py cases, translated, on upstream's own test model
//! (`workbench-testkit`, the toy roster: three nurses, six shifts on three
//! days; every shift needs a nurse (hard), a nurse works once a day (hard),
//! the first nurse is avoided (soft)). Plus the plan's boundaries: exactly
//! one source, the 200 MiB file limit, 50 profiles, integer weights up to a
//! million, revision-checked saves and settings precedence.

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
        std::fs::remove_dir_all(self.dir.with_extension("files")).ok();
    }
}

fn bench(name: &str) -> Bench {
    let guard = ENV_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    // SAFETY: the lock keeps tests from racing on the variable.
    unsafe { std::env::set_var("STUDIO_WORKBENCH_ENGINE", TESTKIT) };
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("studio-datasets-{name}-{}", std::process::id()));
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

    /// Upstream's `demo(wb, ...)`: the model's first demo as a new dataset.
    fn demo(&mut self, extra: Value) -> Value {
        let mut args = json!({"model": "toy", "demo": ""});
        for (k, v) in extra.as_object().into_iter().flatten() {
            args[k] = v.clone();
        }
        self.call("workbench.dataset_create", args)["dataset"].clone()
    }

    fn evaluate(&mut self, dataset: &Value, extra: Value) -> Value {
        let mut args = json!({"dataset": dataset["id"]});
        for (k, v) in extra.as_object().into_iter().flatten() {
            args[k] = v.clone();
        }
        self.call("workbench.evaluate", args)["run"].clone()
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

    fn dataset(&mut self, id: &Value, with_plan: bool) -> Value {
        self.call(
            "workbench.dataset",
            json!({"dataset": id, "include_plan": with_plan}),
        )["dataset"]
            .clone()
    }

    fn datasets(&mut self, args: Value) -> Vec<Value> {
        self.call("workbench.datasets", args)["datasets"]
            .as_array()
            .cloned()
            .unwrap()
    }

    fn patch(&mut self, dataset: &Value, args: Value) -> Value {
        let mut all = json!({"dataset": dataset["id"]});
        for (k, v) in args.as_object().into_iter().flatten() {
            all[k] = v.clone();
        }
        self.call("workbench.dataset_patch", all)["dataset"].clone()
    }

    /// A directory for files the user picks: outside the service's data.
    fn files(&self) -> std::path::PathBuf {
        let dir = self.dir.with_extension("files");
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
}

#[test]
fn each_demo_is_a_dataset_from_the_start_and_a_deleted_one_stays_deleted() {
    let mut wb = bench("demos");
    let db = rusqlite::Connection::open(wb.dir.join("service.db")).unwrap();
    let before = db
        .query_row(
            "SELECT count(*) FROM wb_datasets WHERE model='toy'",
            [],
            |r| r.get::<_, usize>(0),
        )
        .unwrap();
    assert!(before > 0);
    db.execute_batch("CREATE TRIGGER forbid_demo BEFORE INSERT ON wb_datasets BEGIN SELECT raise(ABORT,'catalog wrote input'); END;
                      CREATE TRIGGER forbid_profile BEFORE INSERT ON wb_profiles BEGIN SELECT raise(ABORT,'catalog wrote profile'); END;").unwrap();
    wb.call("workbench.models", json!({}));
    let demos = wb.call("workbench.model", json!({"model": "toy"}))["model"]["demo_info"].clone();
    let made: Vec<Value> = wb
        .datasets(json!({"model": "toy"}))
        .into_iter()
        .filter(|d| d["origin"] == "demo")
        .collect();
    let mut made_names: Vec<&str> = made.iter().map(|d| d["name"].as_str().unwrap()).collect();
    let mut demo_names: Vec<&str> = demos
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["name"].as_str().unwrap())
        .collect();
    made_names.sort();
    demo_names.sort();
    assert_eq!(made_names, demo_names);
    assert_eq!(before, made.len());
    db.execute_batch("DROP TRIGGER forbid_demo; DROP TRIGGER forbid_profile;")
        .unwrap();
    for dataset in &made {
        wb.call(
            "workbench.dataset_delete",
            json!({"dataset": dataset["id"], "confirmed":true,"expected_runs":0}),
        );
    }
    // A restart reads the catalog again.
    wb.service = Service::open(&wb.dir).unwrap();
    wb.call("workbench.models", json!({}));
    assert!(wb.datasets(json!({"model": "toy"})).is_empty());
    // A demo asked for by name is a new dataset of its own.
    let again = wb.demo(json!({}));
    assert_eq!(again["origin"], "demo");
    assert_eq!(again["name"], demos[0]["name"]);
}

#[test]
fn a_demo_dataset_made_before_demos_were_datasets_is_kept_not_made_twice() {
    let mut wb = bench("adopt");
    let made: Vec<Value> = wb
        .datasets(json!({"model": "toy"}))
        .into_iter()
        .filter(|d| d["origin"] == "demo")
        .collect();
    let [made] = made.as_slice() else {
        panic!("one demo dataset")
    };
    // As an earlier version left it: a demo dataset with no record of its demo.
    let db = rusqlite::Connection::open(wb.dir.join("service.db")).unwrap();
    db.execute(
        "UPDATE wb_datasets SET demo = NULL, name = 'Demo Week' WHERE id = ?1",
        [made["id"].as_str().unwrap()],
    )
    .unwrap();
    db.execute("DELETE FROM wb_demos_made", []).unwrap();
    drop(db);
    wb.service = Service::open(&wb.dir).unwrap();
    wb.call("workbench.models", json!({}));
    let kept = wb.datasets(json!({"model": "toy"}));
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(kept[0]["id"], made["id"]);
    assert_eq!(kept[0]["demo"], made["demo"]);
}

#[test]
fn the_engines_models_join_the_catalog_with_a_read_only_standard_profile() {
    let mut wb = bench("catalog");
    let models = wb.call("workbench.models", json!({}))["models"].clone();
    let ids: Vec<&Value> = models
        .as_array()
        .unwrap()
        .iter()
        .map(|m| &m["id"])
        .collect();
    assert_eq!(ids, [&json!("toy")]);
    assert_eq!(
        models[0]["levels"],
        json!({"hard": 2, "medium": 0, "soft": 1})
    );
    let model = wb.call("workbench.model", json!({"model": "toy"}))["model"].clone();
    assert_eq!(model["constraints"][0]["group"], "Coverage");
    let profiles: Vec<(Value, Value)> = model["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["name"].clone(), p["read_only"].clone()))
        .collect();
    assert_eq!(profiles, [(json!("Standard"), json!(true))]);
    let code = wb.refused(
        "workbench.profile_save",
        json!({"model": "toy", "name": "Standard", "profile": "toy-standard",
               "settings": {"weights": {"Unassigned shift": 2}}}),
    );
    assert_eq!(code, "read_only");
    assert_eq!(
        wb.refused(
            "workbench.profile_delete",
            json!({"model": "toy", "profile": "Standard", "confirmed":true})
        ),
        "read_only"
    );
}

#[test]
fn a_demo_dataset_is_stored_with_its_size() {
    let mut wb = bench("size");
    let dataset = wb.demo(json!({"tags": ["week", "demo"]}));
    assert_eq!(dataset["origin"], "demo");
    assert_eq!(
        dataset["size"],
        json!([{"label": "nurses", "one": "nurse", "count": 3}, {"label": "shifts", "one": "shift", "count": 6}])
    );
    assert_eq!(dataset["tags"], json!(["demo", "week"]));
    assert_eq!(
        wb.datasets(json!({"model": "toy", "tag": "week"}))[0]["id"],
        dataset["id"]
    );
    assert!(
        wb.datasets(json!({"query": "nothing-like-this"}))
            .is_empty()
    );
}

#[test]
fn freezing_needs_a_date_time_and_a_model_with_time() {
    let mut wb = bench("freeze");
    let dataset = wb.demo(json!({}));
    for (when, code) in [
        ("Monday", "invalid_settings"),
        ("2027-03-01T06:00", "freeze_unsupported"),
    ] {
        assert_eq!(
            wb.refused(
                "workbench.evaluate",
                json!({"dataset":dataset["id"],"overrides":{"solve":{"freeze_before":when}}})
            ),
            code
        );
    }
    let history = wb.call("workbench.runs", json!({"dataset":dataset["id"]}));
    let runs = history["runs"].as_array().unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0]["error"]["code"], "freeze_unsupported");
}

#[test]
fn evaluate_scores_the_plan_as_it_stands() {
    let mut wb = bench("evaluate");
    assert_eq!(
        wb.call("workbench.models", json!({}))["models"][0]["id"],
        "toy"
    );
    assert_eq!(
        wb.refused("workbench.run", json!({"run":"missing"})),
        "unknown_run"
    );
    assert_eq!(
        wb.refused("workbench.model", json!({"model":"missing"})),
        "unknown_model"
    );
    let dataset = wb.demo(json!({}));
    let fill = wb.call(
        "workbench.fill",
        json!({"dataset":dataset["id"],"top":2,"gateway_profile":"default"}),
    );
    assert!(!fill["items"].as_array().unwrap().is_empty());
    assert_eq!(
        wb.refused(
            "workbench.fill",
            json!({"dataset":dataset["id"],"gateway_profile":"default","profile":"missing"})
        ),
        "unknown_profile"
    );
    let run = wb.evaluate(&dataset, json!({}));
    let detail = wb.call("workbench.run", json!({"run":run["id"],"max_matches":2}));
    assert_eq!(
        detail["run"]["analysis"][0]["matches"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        wb.dataset(&dataset["id"], false)["runs"][0]["id"],
        run["id"]
    );
    assert_eq!(run["status"], "completed");
    assert_eq!(run["score"], "-6hard/0soft");
    assert_eq!(run["feasible"], false);
    assert_eq!(run["analysis"][0]["match_count"], 6);
    assert_eq!(run["analysis"][0]["matches"].as_array().unwrap().len(), 3);
}

#[test]
fn a_profile_weight_reaches_the_engine_and_a_misspelt_one_is_refused() {
    let mut wb = bench("weights");
    let dataset = wb.demo(json!({}));
    wb.call(
        "workbench.profile_save",
        json!({"model": "toy", "name": "Lenient", "settings": {"weights": {"Unassigned shift": 0}}}),
    );
    assert_eq!(
        wb.evaluate(&dataset, json!({"profile": "Lenient"}))["score"],
        "0hard/0soft"
    );
    let code = wb.refused(
        "workbench.profile_save",
        json!({"model": "toy", "name": "Typo", "settings": {"weights": {"Unasigned shift": 2}}}),
    );
    assert_eq!(code, "unknown_constraint");
}

#[test]
fn settings_apply_in_order_and_the_datasets_own_settings_win() {
    let mut wb = bench("precedence");
    let dataset = wb.demo(json!({"settings": {"weights": {"Unassigned shift": 3}}}));
    wb.call(
        "workbench.profile_save",
        json!({"model": "toy", "name": "Doubled", "settings": {"weights": {"Unassigned shift": 2}}}),
    );
    let run = wb.evaluate(
        &dataset,
        json!({"profile": "Doubled", "overrides": {"weights": {"Unassigned shift": 5}}}),
    );
    assert_eq!(run["config"]["weights"], json!({"Unassigned shift": 3}));
    assert_eq!(run["score"], "-18hard/0soft");
    let plain = wb.demo(json!({}));
    let run = wb.evaluate(
        &plain,
        json!({"profile": "Doubled", "overrides": {"weights": {"Unassigned shift": 5}}}),
    );
    assert_eq!(run["score"], "-30hard/0soft");
    // A parent's own settings come before the profile: the child of the
    // weighted dataset, under Doubled, is scored at 2.
    let child = wb.patch(&dataset, json!({}));
    assert_eq!(
        child["config"],
        json!({"weights": {"Unassigned shift": 3}, "params": {}, "solve": {}})
    );
    // The editor shows which layer each field came from.
    let traced = wb.call(
        "workbench.settings",
        json!({"dataset": child["id"], "profile": "Doubled", "overrides": {"solve": {"seconds": 9}}}),
    );
    assert_eq!(
        traced["settings"]["weights"],
        json!({"Unassigned shift": 3})
    );
    assert_eq!(
        traced["sources"],
        json!({"weights": {"Unassigned shift": "dataset"}, "params": {},
               "solve": {"seconds": "overrides", "unimproved_seconds": "model"}})
    );
    let plain_traced = wb.call(
        "workbench.settings",
        json!({"dataset": plain["id"], "profile": "Doubled"}),
    );
    assert_eq!(
        plain_traced["sources"]["weights"],
        json!({"Unassigned shift": "profile"})
    );
    // The default profile applies when none is named.
    let doubled = wb.call(
        "workbench.profile_default",
        json!({"model": "toy", "profile": "Doubled"}),
    )["profile"]
        .clone();
    assert_eq!(doubled["is_default"], true);
    assert_eq!(wb.evaluate(&plain, json!({}))["score"], "-12hard/0soft");
}

#[test]
fn a_check_reads_scores_and_lists_issues_without_storing_anything() {
    let mut wb = bench("check");
    let plan = wb.demo(json!({}));
    let good = wb.dataset(&plan["id"], true)["plan"].clone();
    let datasets = wb.datasets(json!({})).len();
    let runs = wb.call("workbench.runs", json!({}))["runs"]
        .as_array()
        .unwrap()
        .len();
    let checked = wb.call(
        "workbench.dataset_check",
        json!({"model": "toy", "plan": good}),
    );
    assert_eq!(checked["valid"], true);
    assert_eq!(
        checked["size"],
        json!([{"label": "nurses", "one": "nurse", "count": 3}, {"label": "shifts", "one": "shift", "count": 6}])
    );
    assert_eq!(checked["score"], "-6hard/0soft");
    assert_eq!(checked["feasible"], false);
    assert_eq!(checked["profile"], "Standard");
    let costing: Vec<&Value> = checked["costing"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| &c["name"])
        .collect();
    assert_eq!(costing, [&json!("Unassigned shift")]);
    let broken = wb.call(
        "workbench.dataset_check",
        json!({"model": "toy", "plan": {"nurses": [{"id": 0, "name": "solo"}],
                                       "shifts": [{"id": 0, "day": 0, "nurse_idx": 4}]}}),
    );
    assert_eq!(broken["valid"], false);
    assert_eq!(broken["issues"][0]["severity"], "error");
    let unread = wb.call(
        "workbench.dataset_check",
        json!({"model": "toy", "plan": {"nurses": "three"}}),
    );
    assert_eq!(unread["valid"], false);
    assert_eq!(unread["issues"][0]["code"], "invalid_plan");
    assert_eq!(
        wb.call(
            "workbench.dataset_check",
            json!({"model": "toy", "plan": [1, 2]})
        )["valid"],
        false
    );
    assert_eq!(wb.datasets(json!({})).len(), datasets);
    assert_eq!(
        wb.call("workbench.runs", json!({}))["runs"]
            .as_array()
            .unwrap()
            .len(),
        runs
    );
    assert_eq!(
        wb.refused(
            "workbench.dataset_check",
            json!({"model": "toy", "plan": good, "path": "x.json"})
        ),
        "one_source"
    );
}

#[test]
fn a_dataset_error_marks_the_solve_invalid_with_the_engines_issues() {
    let mut wb = bench("invalid");
    let dataset = wb.call(
        "workbench.dataset_create",
        json!({"model": "toy", "plan": {"nurses": [{"id": 0, "name": "solo"}],
                                        "shifts": [{"id": 0, "day": 0, "nurse_idx": 4}]}}),
    )["dataset"]
        .clone();
    let run = wb.solve(&dataset, 2);
    assert_eq!(run["status"], "invalid", "{run}");
    assert_eq!(run["error"]["code"], "invalid_dataset");
}

#[test]
fn a_dataset_comes_from_exactly_one_source_and_a_file_past_the_limit_is_refused() {
    let mut wb = bench("sources");
    assert_eq!(
        wb.refused("workbench.dataset_create", json!({"model": "toy"})),
        "one_source"
    );
    assert_eq!(
        wb.refused(
            "workbench.dataset_create",
            json!({"model": "toy", "demo": "", "plan": {}})
        ),
        "one_source"
    );
    assert_eq!(
        wb.refused(
            "workbench.dataset_create",
            json!({"model": "toy", "plan": [1]})
        ),
        "invalid_plan"
    );
    let made = wb.demo(json!({}));
    let plan = wb.dataset(&made["id"], true)["plan"].clone();
    let file = wb.files().join("week.json");
    let raw = format!("  {plan}\n");
    std::fs::write(&file, &raw).unwrap();
    let from_file = wb.call(
        "workbench.dataset_create",
        json!({"model": "toy", "path": file.to_str().unwrap(), "name": "From a file"}),
    )["dataset"]
        .clone();
    assert_eq!(
        (from_file["origin"].clone(), from_file["name"].clone()),
        (json!("upload"), json!("From a file"))
    );
    let history = wb.dataset(&from_file["id"], false);
    let source = &history["revisions"][0];
    assert_eq!(source["operation"], "workbench.dataset_create");
    assert_eq!(source["filename"], "week.json");
    assert_ne!(source["original"], source["digest"]);
    assert!(source["original"].is_string());
    let preview = wb.call(
        "workbench.dataset_check",
        json!({"model":"toy","path":file}),
    );
    std::fs::write(&file, plan.to_string()).unwrap();
    assert_eq!(
        wb.refused(
            "workbench.dataset_create",
            json!({"model":"toy","path":file,"check_digest":preview["check_digest"]})
        ),
        "stale_preview"
    );
    // Exactly the limit is read; one byte past it is refused unread.
    let limit = 200 * 1024 * 1024;
    let big = wb.files().join("big.json");
    std::fs::File::create(&big)
        .unwrap()
        .set_len(limit + 1)
        .unwrap();
    assert_eq!(
        wb.refused(
            "workbench.dataset_create",
            json!({"model": "toy", "path": big.to_str().unwrap()})
        ),
        "too_large"
    );
    std::fs::File::create(&big).unwrap().set_len(limit).unwrap();
    // Read, then refused as JSON: the size itself was allowed.
    assert_eq!(
        wb.refused(
            "workbench.dataset_create",
            json!({"model": "toy", "path": big.to_str().unwrap()})
        ),
        "invalid_json"
    );
    std::fs::remove_file(&big).ok();
    let hidden = wb.files().join(".hidden");
    std::fs::create_dir_all(&hidden).unwrap();
    std::fs::write(hidden.join("plan.json"), plan.to_string()).unwrap();
    assert_eq!(
        wb.refused(
            "workbench.dataset_create",
            json!({"model": "toy", "path": hidden.join("plan.json").to_str().unwrap()})
        ),
        "protected_path"
    );
}

#[test]
fn a_patch_makes_a_child_dataset_and_leaves_the_parent_alone() {
    let mut wb = bench("patch");
    let parent = wb.demo(json!({}));
    let child = wb.patch(
        &parent,
        json!({"name": "Pinned Monday", "operations": [
            {"op": "replace", "path": "/shifts/[id=0]/nurse_idx", "value": 1},
            {"op": "replace", "path": "/shifts/[id=0]/pinned", "value": true},
            {"op": "remove", "path": "/shifts/[id=5]"},
        ]}),
    );
    assert_eq!(child["parent_id"], parent["id"]);
    let shifts = child["size"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["label"] == "shifts")
        .unwrap()["count"]
        .clone();
    assert_eq!(shifts, 5);
    assert_eq!(
        wb.dataset(&parent["id"], false)["children"],
        json!([child["id"]])
    );
    assert_eq!(
        wb.dataset(&parent["id"], true)["plan"]["shifts"][0]["nurse_idx"],
        Value::Null
    );
    let code = wb.refused(
        "workbench.dataset_patch",
        json!({"dataset": parent["id"], "operations": [{"op": "replace", "path": "/shifts/[id=99]/day", "value": 1}]}),
    );
    assert_eq!(code, "invalid_patch");
}

#[test]
fn staged_rows_cannot_overwrite_or_fork_a_changed_plan() {
    let mut wb = bench("stale-editor");
    let dataset = wb.datasets(json!({"model":"toy"})).remove(0);
    let id = &dataset["id"];
    let table = wb.call(
        "workbench.dataset_table",
        json!({"dataset":id,"table":"shifts"}),
    );
    let mut patch = json!({"dataset":id,"in_place":true,"expected_revision":table["revision"],
        "operations":[{"op":"replace","path":"/shifts/[id=0]/pinned","value":true}]});
    wb.call("workbench.dataset_patch", patch.clone());
    patch["operations"][0]["value"] = json!(false);
    for in_place in [true, false] {
        patch["in_place"] = json!(in_place);
        assert_eq!(
            wb.refused("workbench.dataset_patch", patch.clone()),
            "stale"
        );
    }
    let latest = wb.dataset(id, true);
    assert!(table["revision"].is_string());
    assert_eq!(table["revision"], dataset["revision"]);
    assert_ne!(latest["revision"], table["revision"]);
    assert_eq!(latest["plan"]["shifts"][0]["pinned"], true);
    assert_eq!(wb.datasets(json!({"model":"toy"})).len(), 1);
    patch["in_place"] = json!(true);
    patch.as_object_mut().unwrap().remove("expected_revision");
    assert_eq!(
        wb.refused("workbench.dataset_patch", patch.clone()),
        "stale"
    );
    patch["expected_revision"] = latest["revision"].clone();
    wb.call("workbench.dataset_patch", patch);
    assert_eq!(wb.dataset(id, true)["plan"]["shifts"][0]["pinned"], false);
}

#[test]
fn an_edit_is_checked_before_it_is_saved_and_changes_in_place_only_before_any_run() {
    let mut wb = bench("inplace");
    let dataset = wb.demo(json!({}));
    let before = wb.datasets(json!({"model": "toy"})).len();
    let code = wb.refused(
        "workbench.dataset_patch",
        json!({"dataset": dataset["id"], "operations": [{"op": "replace", "path": "/shifts/[id=0]/nurse_idx", "value": "nobody"}]}),
    );
    assert_eq!(code, "invalid_plan");
    assert_eq!(wb.datasets(json!({"model": "toy"})).len(), before);
    let same = wb.patch(
        &dataset,
        json!({"in_place": true, "expected_revision": dataset["revision"], "operations": [{"op": "replace", "path": "/shifts/[id=0]/pinned", "value": true}]}),
    );
    assert_eq!(same["id"], dataset["id"]);
    assert_eq!(same["parent_id"], Value::Null);
    let record = wb.dataset(&dataset["id"], true);
    assert_eq!(record["plan"]["shifts"][0]["pinned"], true);
    assert_eq!(
        record["patch"],
        json!([{"op": "replace", "path": "/shifts/[id=0]/pinned", "value": true}])
    );
    wb.solve(&dataset, 1);
    let code = wb.refused(
        "workbench.dataset_patch",
        json!({"dataset": dataset["id"], "in_place": true,
               "operations": [{"op": "replace", "path": "/shifts/[id=0]/pinned", "value": false}]}),
    );
    assert_eq!(code, "has_runs");
}

#[test]
fn replanning_starts_from_a_solved_run() {
    let mut wb = bench("replan");
    let dataset = wb.demo(json!({}));
    let run = wb.solve(&dataset, 1);
    let child = wb.patch(
        &dataset,
        json!({"from_run": run["id"], "operations": [{"op": "replace", "path": "/shifts/[id=0]/pinned", "value": true}]}),
    );
    let plan = wb.dataset(&child["id"], true)["plan"].clone();
    assert_eq!(plan["shifts"][0]["pinned"], true);
    assert!(
        plan["shifts"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| !s["nurse_idx"].is_null())
    );
}

#[test]
fn a_run_knows_the_solve_before_it_and_a_dataset_its_lineage() {
    let mut wb = bench("lineage");
    let dataset = wb.demo(json!({}));
    let first = wb.solve(&dataset, 1);
    assert_eq!(first["previous"], Value::Null);
    wb.evaluate(&dataset, json!({}));
    let second = wb.solve(&dataset, 1);
    assert_eq!(second["previous"]["id"], first["id"]);
    assert_eq!(second["previous"]["score"], first["score"]);
    let child = wb.patch(
        &dataset,
        json!({"from_run": second["id"], "name": "Tuesday replan"}),
    );
    let grandchild = wb.patch(&child, json!({"name": "Tuesday copy"}));
    let lineage = wb.dataset(&child["id"], false)["lineage"].clone();
    let ancestors: Vec<&Value> = lineage["ancestors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| &a["name"])
        .collect();
    assert_eq!(ancestors, [&dataset["name"]]);
    let children: Vec<(Value, Value)> = lineage["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["name"].clone(), c["origin"].clone()))
        .collect();
    assert_eq!(children, [(json!("Tuesday copy"), json!("copy"))]);
    let deeper: Vec<Value> = wb.dataset(&grandchild["id"], false)["lineage"]["ancestors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["id"].clone())
        .collect();
    assert_eq!(deeper, [dataset["id"].clone(), child["id"].clone()]);
    let run = wb.call("workbench.run", json!({"run": second["id"]}))["run"].clone();
    assert_eq!(run["lineage"]["children"][0]["origin"], "run");
}

#[test]
fn a_replan_applies_the_models_own_changes_and_records_each_in_words() {
    let mut wb = bench("edits");
    let dataset = wb.demo(json!({}));
    let run = wb.solve(&dataset, 1);
    let child = wb.patch(
        &dataset,
        json!({"from_run": run["id"], "edits": [
            {"edit": "shift_cancelled", "args": {"shift": "0"}},
            {"edit": "shift_cancelled", "args": {"shift": "1"}},
        ]}),
    );
    assert_eq!(child["origin"], "run");
    assert_eq!(
        child["name"],
        format!("{} (replan)", dataset["name"].as_str().unwrap())
    );
    let stored = wb.dataset(&child["id"], true);
    let ids: Vec<&Value> = stored["plan"]["shifts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| &s["id"])
        .collect();
    assert_eq!(ids, [&json!(2), &json!(3), &json!(4), &json!(5)]);
    let summaries: Vec<&Value> = stored["patch"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["op"] == "edit")
        .map(|p| &p["summary"])
        .collect();
    assert_eq!(
        summaries,
        [
            &json!("Shift 0 on day 0 is cancelled."),
            &json!("Shift 1 on day 0 is cancelled.")
        ]
    );
    let code = wb.refused(
        "workbench.dataset_patch",
        json!({"dataset": dataset["id"], "edits": [{"edit": "shift_cancelled", "args": {"shift": "9"}}]}),
    );
    assert_eq!(code, "invalid_edit");
    let code = wb.refused(
        "workbench.dataset_patch",
        json!({"dataset": dataset["id"], "edits": [{"edit": "nothing"}]}),
    );
    assert_eq!(code, "unknown_edit");
}

#[test]
fn the_editor_reads_tables_addresses_rows_and_saves_a_staged_change() {
    let mut wb = bench("editor");
    let dataset = wb.demo(json!({}));
    // The toy describes no tables: they are read from the plan.
    let read = wb.call("workbench.dataset_table", json!({"dataset": dataset["id"]}));
    let tables: Vec<(Value, Value)> = read["tables"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (t["id"].clone(), t["count"].clone()))
        .collect();
    assert_eq!(
        tables,
        [(json!("nurses"), json!(3)), (json!("shifts"), json!(6))]
    );
    assert_eq!(read["table"]["id"], "nurses");
    assert_eq!(read["rows"][0]["address"], "/nurses/[id=0]");
    assert_eq!(read["rows"][0]["title"], "nurse-0");
    let shifts = wb.call(
        "workbench.dataset_table",
        json!({"dataset": dataset["id"], "table": "shifts", "query": "4"}),
    );
    assert_eq!(shifts["total"], 1);
    let row = shifts["rows"][0].clone();
    assert_eq!(row["address"], "/shifts/[id=4]");
    assert_eq!(row["hits"], json!([0]));
    // A staged change goes back as JSON Patch against the address.
    let child = wb.patch(&dataset, json!({"name": "Pinned", "operations": [
        {"op": "add", "path": format!("{}/pinned", row["address"].as_str().unwrap()), "value": true}]}));
    let again = wb.call(
        "workbench.dataset_table",
        json!({"dataset": child["id"], "table": "shifts", "query": "4"}),
    );
    assert_eq!(again["rows"][0]["fields"]["pinned"], true);
}

#[test]
fn a_duplicate_is_a_copy_of_its_parent() {
    let mut wb = bench("duplicate");
    let parent = wb.demo(json!({"name": "Week"}));
    let copy = wb.patch(&parent, json!({}));
    assert_eq!(
        (
            copy["origin"].clone(),
            copy["name"].clone(),
            copy["parent_id"].clone()
        ),
        (json!("copy"), json!("Week (copy)"), parent["id"].clone())
    );
    assert_eq!(
        wb.dataset(&copy["id"], true)["plan"],
        wb.dataset(&parent["id"], true)["plan"]
    );
}

#[test]
fn a_dataset_reads_its_size_and_its_parent_by_name() {
    let mut wb = bench("parent");
    let dataset = wb.demo(json!({"name": "Small week"}));
    let child = wb.patch(&dataset, json!({"name": "Small week, again"}));
    let listed = wb.datasets(json!({}));
    let find = |id: &Value| listed.iter().find(|d| d["id"] == *id).unwrap().clone();
    assert_eq!(find(&child["id"])["parent_name"], "Small week");
    assert_eq!(find(&child["id"])["size"], find(&dataset["id"])["size"]);
    assert_eq!(wb.dataset(&child["id"], false)["parent_name"], "Small week");
    // A dataset stored before sizes were kept is counted once on its first read.
    rusqlite::Connection::open(wb.dir.join("service.db"))
        .unwrap()
        .execute(
            "UPDATE wb_datasets SET size = NULL WHERE id = ?1",
            [dataset["id"].as_str().unwrap()],
        )
        .unwrap();
    let recounted = wb.datasets(json!({}));
    let again = recounted.iter().find(|d| d["id"] == dataset["id"]).unwrap();
    assert_eq!(again["size"], find(&dataset["id"])["size"]);
}

#[test]
fn renaming_retagging_and_deleting_a_dataset_takes_its_runs() {
    let mut wb = bench("update");
    let dataset = wb.demo(json!({}));
    let before = wb.dataset(&dataset["id"], false);
    let renamed = wb.call(
        "workbench.dataset_update",
        json!({"dataset": dataset["id"], "name": "  Week one ", "tags": ["b", "a"]}),
    )["dataset"]
        .clone();
    assert_eq!(
        (renamed["name"].clone(), renamed["tags"].clone()),
        (json!("Week one"), json!(["a", "b"]))
    );
    assert_eq!(
        wb.refused(
            "workbench.dataset_update",
            json!({"dataset":dataset["id"],"tags":[],"expected_edit":before["edit_token"]})
        ),
        "stale"
    );
    let current = wb.dataset(&dataset["id"], false);
    assert_eq!(current["tags"], renamed["tags"]);
    assert_eq!(current["revision"], before["revision"]);
    assert_ne!(current["edit_token"], before["edit_token"]);
    assert_eq!(
        wb.refused(
            "workbench.dataset_update",
            json!({"dataset": dataset["id"], "name": ""})
        ),
        "invalid_name"
    );
    let child = wb.patch(&dataset, json!({}));
    assert_eq!(wb.refused("workbench.dataset_delete", json!({"dataset":dataset["id"],"confirmed":true,"expected_runs":0,"expected_deletion":current["deletion_token"]})), "stale");
    let run = wb.evaluate(&dataset, json!({}));
    let path = wb.files().join("week.json");
    wb.call(
        "workbench.export",
        json!({"dataset":dataset["id"],"path":path}),
    );
    let plan: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert!(plan["shifts"].is_array());
    assert_eq!(
        wb.refused("workbench.dataset_delete", json!({"dataset":dataset["id"]})),
        "confirm_required"
    );
    assert_eq!(
        wb.refused(
            "workbench.dataset_delete",
            json!({"dataset":dataset["id"],"confirmed":true,"expected_runs":0})
        ),
        "confirm_required"
    );
    assert_eq!(
        wb.dataset(&dataset["id"], false)["runs"][0]["id"],
        run["id"]
    );
    let deleted = wb.call(
        "workbench.dataset_delete",
        json!({"dataset": dataset["id"],"confirmed":true,"expected_runs":1}),
    );
    assert_eq!(deleted["deleted"], dataset["id"]);
    assert_eq!(
        wb.refused("workbench.run", json!({"run": run["id"]})),
        "unknown_run"
    );
    // Removing the library link does not erase the exact source.
    let retained = wb.dataset(&child["id"], false);
    assert_eq!(retained["parent_id"], Value::Null);
    let source = &retained["revisions"][0];
    assert_eq!(source["source_dataset"], dataset["id"]);
    assert_eq!(source["parent_label"], before["name"]);
    assert_eq!(source["parent_revision"], before["revisions"][0]["id"]);
    assert_eq!(
        wb.refused("workbench.dataset", json!({"dataset": dataset["id"]})),
        "unknown_dataset"
    );
}

#[test]
fn profiles_export_and_import() {
    let mut wb = bench("profiles");
    wb.call(
        "workbench.profile_save",
        json!({"model": "toy", "name": "Strict",
               "settings": {"weights": {"Shift for the first nurse": 4}, "solve": {"seconds": 5}}}),
    );
    let path = wb.files().join("strict.json");
    let exported = wb.call(
        "workbench.profile_export",
        json!({"model": "toy", "profile": "Strict", "path": path.to_str().unwrap()}),
    );
    assert_eq!(
        exported["path"],
        path.canonicalize().unwrap().to_str().unwrap()
    );
    let imported = wb.call(
        "workbench.profile_import",
        json!({"path": path.to_str().unwrap(), "name": "Strict copy"}),
    )["profile"]
        .clone();
    assert_eq!(imported["weights"], json!({"Shift for the first nurse": 4}));
    assert_eq!(imported["solve"], json!({"seconds": 5}));
    let document: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(document["format"], "solverforge-workbench-profile");
    assert_eq!(
        wb.refused(
            "workbench.profile_import",
            json!({"document":document,"path":path})
        ),
        "one_source"
    );
    let from_document = wb.call(
        "workbench.profile_import",
        json!({"document": document, "name": "Third"}),
    );
    assert_eq!(from_document["profile"]["name"], "Third");
    assert_eq!(
        wb.refused(
            "workbench.profile_import",
            json!({"document": {"format": "other"}})
        ),
        "invalid_profile"
    );
    assert_eq!(
        wb.refused("workbench.profile_import", json!({})),
        "one_source"
    );
}

#[test]
fn a_profile_save_checks_names_revisions_weights_and_the_limit() {
    let mut wb = bench("profile-limits");
    let saved = wb.call(
        "workbench.profile_save",
        json!({"model": "toy", "name": "Tuned", "settings": {"weights": {"Unassigned shift": 1_000_000}}}),
    )["profile"]
        .clone();
    assert_eq!(saved["revision"], 1);
    assert_eq!(
        wb.refused(
            "workbench.profile_save",
            json!({"model": "toy", "name": "Over", "settings": {"weights": {"Unassigned shift": 1_000_001}}})
        ),
        "invalid_weights"
    );
    assert_eq!(
        wb.refused(
            "workbench.profile_save",
            json!({"model": "toy", "name": "Negative", "settings": {"weights": {"Unassigned shift": -1}}})
        ),
        "invalid_weights"
    );
    assert_eq!(
        wb.refused(
            "workbench.profile_save",
            json!({"model": "toy", "name": "Tuned"})
        ),
        "name_taken"
    );
    assert_eq!(
        wb.refused(
            "workbench.profile_save",
            json!({"model": "toy", "name": "Fast", "settings": {"params": {"speed": 40}}})
        ),
        "unknown_parameter"
    );
    let updated = wb.call(
        "workbench.profile_save",
        json!({"model": "toy", "name": "Tuned", "profile": saved["id"], "expected_revision": 1,
               "description": "heavier", "settings": {"weights": {"Unassigned shift": 7}}}),
    )["profile"]
        .clone();
    assert_eq!(
        (updated["revision"].clone(), updated["description"].clone()),
        (json!(2), json!("heavier"))
    );
    let stale = wb.refused(
        "workbench.profile_save",
        json!({"model": "toy", "name": "Tuned", "profile": saved["id"], "expected_revision": 1}),
    );
    assert_eq!(stale, "stale");
    let copied = wb.call(
        "workbench.profile_save",
        json!({"model": "toy", "name": "Tuned copy", "copy_from": "Tuned", "settings": {"solve": {"seconds": 3}}}),
    )["profile"]
        .clone();
    assert_eq!(copied["weights"], json!({"Unassigned shift": 7}));
    assert_eq!(copied["solve"], json!({"seconds": 3}));
    // Standard, Tuned and Tuned copy: 47 more reach the limit of 50.
    for n in 0..47 {
        wb.call(
            "workbench.profile_save",
            json!({"model": "toy", "name": format!("P{n}")}),
        );
    }
    assert_eq!(
        wb.refused(
            "workbench.profile_save",
            json!({"model": "toy", "name": "One too many"})
        ),
        "too_many_profiles"
    );
    assert_eq!(
        wb.refused(
            "workbench.profile_delete",
            json!({"model":"toy","profile":"P0"})
        ),
        "confirm_required"
    );
    let deleted = wb.call(
        "workbench.profile_delete",
        json!({"model": "toy", "profile": "P0","confirmed":true}),
    );
    assert_eq!(deleted["ok"], true);
    wb.call(
        "workbench.profile_save",
        json!({"model": "toy", "name": "Fits again"}),
    );
}

#[test]
fn a_profile_cannot_win_by_switching_off_the_rule_used_to_compare_it() {
    let mut wb = bench("blind");
    let first = wb.demo(json!({}));
    let second = wb.demo(json!({"name":"Second"}));
    wb.call("workbench.profile_save",json!({"model":"toy","name":"Blind","settings":{"weights":{"Shift for the first nurse":0}}}));
    let trial = wb.call(
        "workbench.experiment_create",
        json!({
            "budget_wall_s":300,"budget_cpu_s":300,"datasets":[first["id"],second["id"]],"profiles":["Standard","Blind"],"repeats":2,
            "overrides":{"solve":{"seconds":30,"best_score":"0hard/0soft"}}
        }),
    );
    let args = json!({"experiment":trial["experiment"]["id"]});
    let start = Instant::now();
    let done = loop {
        let report = wb.call("workbench.experiment", args.clone());
        let e = &report["experiment"];
        if e["done"] == true {
            break e.clone();
        }
        assert!(start.elapsed().as_secs() < 120, "{report}");
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(done["judge_name"], "Standard");
    assert_eq!(done["statuses"], json!({"completed":8}));
    assert_eq!(done["ranking"][0]["profile"], "Standard");
    assert_eq!(done["ranking"][0]["average_place"], 1.0);
    assert_eq!(done["ranking"][1]["profile"], "Blind");
    assert_eq!(done["kpis"][0]["id"], "assigned");
    assert_eq!(done["cells"].as_array().unwrap().len(), 4);
    for cell in done["cells"].as_array().unwrap() {
        assert_eq!(cell["feasible"], 2);
        assert_eq!(cell["kpis"]["assigned"], 6.0);
        if cell["profile_id"] == "toy-standard" {
            assert_eq!(cell["best"]["score"], "0hard/0soft");
            assert_eq!(cell["worst"], "0hard/0soft");
        } else {
            assert_ne!(cell["best"]["score"], "0hard/0soft");
        }
    }
    let model = json!({"model":"toy"});
    assert_eq!(
        wb.call("workbench.experiments", model.clone())["experiments"][0]["runs"],
        8
    );
    let trends = wb.call("workbench.trends", model.clone());
    assert_eq!(trends["solves"].as_array().unwrap().len(), 8);
    assert_eq!(trends["feasible_share"], 1.0);
    assert_eq!(trends["same_basis"], false);
    for item in trends["solves"].as_array().unwrap() {
        assert_eq!(item["revision_number"], 1);
        assert!(item["dataset_revision"].is_string());
        assert!(item["prepared_digest"].is_string());
        assert!(item["build_digest"].is_string());
        assert!(item["profile_revision"].is_number());
    }
    assert_eq!(trends["kpis"][0]["id"], "assigned");
    assert_eq!(trends["kpis"][0]["points"].as_array().unwrap().len(), 8);
    wb.call(
        "workbench.experiment_delete",
        json!({"experiment":args["experiment"],"confirmed":true}),
    );
    assert_eq!(
        wb.call("workbench.experiments", model.clone())["experiments"],
        json!([])
    );
    assert_eq!(wb.call("workbench.runs", model)["runs"], json!([]));
}

#[test]
fn the_index_tells_similar_inputs_apart_without_opening_them() {
    let mut wb = bench("index-facts");
    let demo = wb.demo(json!({}));
    let plan = wb.dataset(&demo["id"], true)["plan"].clone();
    std::fs::create_dir_all(wb.files()).unwrap();
    let file = wb.files().join("tuesday.json");
    std::fs::write(&file, plan.to_string()).unwrap();
    let model = demo["model_id"].clone();
    let imported = wb.call(
        "workbench.dataset_create",
        json!({"model":model,"path":file,"name":"Ward"}),
    )["dataset"]
        .clone();
    let copy = wb.patch(&imported, json!({"operations":[],"name":"Ward"}));
    let problem = wb.call("problem.create", json!({"name":"Ghent"}))["problem"]["id"].clone();
    wb.call(
        "problem.link",
        json!({"problem":problem,"kind":"dataset","target":imported["id"]}),
    );
    wb.evaluate(&imported, json!({}));
    wb.call(
        "workbench.dataset_update",
        json!({"dataset":copy["id"],"held_out":true}),
    );
    let records = wb.call("workbench.models", json!({"list":"datasets"}))["records"].clone();
    let row = |id: &Value| {
        records
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == *id)
            .unwrap()
            .clone()
    };
    let (imported, copy) = (row(&imported["id"]), row(&copy["id"]));
    assert_eq!(imported["filename"], "tuesday.json");
    assert_eq!(imported["example"], false);
    assert_eq!(imported["runs"], 1);
    assert_eq!(imported["problems"][0]["name"], "Ghent");
    assert!(imported["parent_name"].is_null());
    assert_eq!(copy["parent"], imported["id"]);
    assert_eq!(copy["parent_name"], "Ward");
    assert_eq!(copy["runs"], 0);
    assert_eq!(copy["problems"], json!([]));
    assert_eq!(copy["size"], imported["size"]);
    // Listing a held-out input is not opening it.
    assert_eq!(copy["held_out"], true);
    // A list can rename what it shows, unless it changed since.
    let rename = json!({"dataset":copy["id"],"name":"Ward 2","expected_edit":copy["edit_token"]});
    wb.call("workbench.dataset_update", rename.clone());
    assert_eq!(wb.refused("workbench.dataset_update", rename), "stale");
    let opened: Option<String> = rusqlite::Connection::open(wb.dir.join("service.db"))
        .unwrap()
        .query_row(
            "SELECT held_out_opened_at FROM wb_datasets WHERE id=?1",
            [copy["id"].as_str()],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(opened, None);
}

#[test]
fn the_index_says_what_each_profile_sets_and_who_uses_it() {
    let mut wb = bench("profile-facts");
    let demo = wb.demo(json!({}));
    let saved = wb.call(
        "workbench.profile_save",
        json!({"model":"toy","name":"Night","settings":{"weights":{"Unassigned shift":2},"solve":{"seconds":90}}}),
    )["profile"]
        .clone();
    let problem = wb.call("problem.create", json!({"name":"Ghent"}))["problem"]["id"].clone();
    wb.call(
        "problem.prefer",
        json!({"problem":problem,"model":"toy","profile":saved["id"]}),
    );
    wb.evaluate(&demo, json!({"profile":"Night"}));
    let records = wb.call("workbench.models", json!({"list":"profiles"}))["records"].clone();
    let row = |name: &str| {
        records
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"] == name && r["model_id"] == "toy")
            .unwrap()
            .clone()
    };
    let night = row("Night");
    assert_eq!(night["settings"]["weights"], json!({"Unassigned shift":2}));
    assert_eq!(night["settings"]["solve"]["seconds"], 90);
    assert_eq!(night["revision"], 1);
    assert_eq!(night["runs"], 1);
    assert_eq!(night["problems"][0]["name"], "Ghent");
    let standard = row("Standard");
    assert_eq!(standard["read_only"], true);
    assert_eq!(standard["is_default"], true);
    assert_eq!(standard["runs"], 0);
    assert_eq!(standard["problems"], json!([]));
}
