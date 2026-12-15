//! S05 acceptance for custom models: upstream's tests/test_custom.py
//! registered-and-used cases, translated. Each fixture is a solverforge-cli
//! project whose engine Studio generates and builds with cargo, so these
//! need a Rust toolchain and the crates.io registry; `make acceptance` runs
//! them. Builds share one cargo target directory and are incremental after
//! the first.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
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
    dir: PathBuf,
    service: Service,
    n: u64,
}

impl Drop for Bench {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
        std::fs::remove_dir_all(self.dir.with_extension("projects")).ok();
    }
}

fn bench(name: &str) -> Bench {
    let guard = ENV_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let shared = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/custom-models");
    std::fs::create_dir_all(&shared).unwrap();
    // SAFETY: the lock keeps tests from racing on these variables.
    unsafe {
        std::env::set_var("STUDIO_WORKBENCH_ENGINE", TESTKIT);
        std::env::set_var("STUDIO_CUSTOM_TARGET", &shared);
        std::env::set_var(
            "STUDIO_DISPATCH_WORKER",
            shared
                .parent()
                .unwrap()
                .join("debug")
                .join(format!("studio-dispatch{}", std::env::consts::EXE_SUFFIX)),
        );
    }
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("studio-custom-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::remove_dir_all(dir.with_extension("projects")).ok();
    let service = Service::open(&dir).unwrap();
    Bench {
        _guard: guard,
        dir,
        service,
        n: 0,
    }
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let name = entry.file_name();
        if name == "target" || name == "Cargo.lock" {
            continue;
        }
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &to.join(name));
        } else {
            std::fs::copy(entry.path(), to.join(name)).unwrap();
        }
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

    /// A copy of a fixture project, outside the service's data.
    fn project(&self, name: &str) -> PathBuf {
        let to = self.dir.with_extension("projects").join(name);
        copy_dir(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/custom")
                .join(name),
            &to,
        );
        to
    }

    /// Registers and follows the build to its end.
    fn register(&mut self, args: Value) -> (Value, Value) {
        let started = self.call("workbench.model_register", args);
        let Some(build) = started["build"]["id"].as_str().map(str::to_string) else {
            return (started, Value::Null);
        };
        let deadline = Instant::now() + Duration::from_secs(1800);
        loop {
            let build =
                self.call("workbench.model_build", json!({"build": build}))["build"].clone();
            if build["status"] == "done" || build["status"] == "failed" {
                return (started, build);
            }
            assert!(Instant::now() < deadline, "build did not finish: {build}");
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    fn solve(&mut self, dataset: &Value) -> Value {
        let id = self.call(
            "workbench.solve",
            json!({"dataset": dataset["id"], "overrides": {"solve": {"seconds": 3, "unimproved_seconds": 2}}}),
        )["run"]["id"]
            .clone();
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let run = self.call("workbench.run", json!({"run": id}))["run"].clone();
            if run["status"] != "queued" && run["status"] != "solving" {
                return run;
            }
            assert!(Instant::now() < deadline, "run did not finish: {run}");
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

#[test]
#[ignore = "builds the CLI project and checks the same assignment through both engines"]
fn one_hot_assignment_executes_the_registered_scalar_model() {
    let mut wb = bench("projection");
    let root = wb.project("crew-tasks");
    let (_, build) = wb.register(json!({"path": root}));
    assert_eq!(build["status"], "done", "{build}");
    let plan = json!({"resources":[
        {"id":"ada","name":"Ada","skill":"electrical","slot":0},
        {"id":"ben","name":"Ben","skill":"plumbing","slot":1}],
        "tasks":[{"id":"pipe","name":"Plumbing","skill":"plumbing","hours":1,"resource_idx":null},
                 {"id":"wire","name":"Wiring","skill":"electrical","hours":1,"resource_idx":null}],"score":null});
    let data = wb.call(
        "workbench.dataset_create",
        json!({"model":"crew-tasks","name":"Projection","plan":plan}),
    );
    let solved = wb.solve(&data["dataset"]);
    assert_eq!(solved["feasible"], true, "{solved}");
    let opened = wb.call(
        "project.open",
        json!({"path":root,"files":{
        "crew.lp":include_str!("../../../docs/studio/case/crew.lp"),
        "crew.lp.mapping.json":include_str!("../../../docs/studio/case/crew.lp.mapping.json")}}),
    );
    let mut dispatch = |id: &str, op: &str, args: Value| {
        wb.service.dispatch(&Command {
            v: 1,
            id: id.into(),
            project: Some(studio_project::id::ProjectId(
                opened["project"]["id"].as_str().unwrap().into(),
            )),
            expected_revision: Some(studio_project::RevisionId(
                opened["revision"]["id"].as_str().unwrap().into(),
            )),
            op: op.into(),
            actor: "ui".into(),
            args,
        })
    };
    let mut review = |id: &str, args: Value| dispatch(id, "formulation.review", args);
    let original = review("solve", json!({"file":"crew.lp","mode":"original"}));
    assert_eq!(original["report"]["objective"], 7., "{original}");
    let mut target = original["candidate_targets"][0].to_owned();
    assert_eq!(target["dataset"], data["dataset"]["id"], "{original}");
    assert_eq!(target["runs"][0]["id"], solved["id"]);
    assert_eq!(target["runs"][0]["plan_digest"], solved["plan_digest"]);
    target["mapping_digest"] = json!(original["mapping_digest"]);
    let mut from_run = json!({"file":"crew.lp","mode":"check","candidate":target,"candidate_run":{"id":solved["id"],"plan_digest":solved["plan_digest"]}});
    let checked = review("from-run", json!(from_run));
    assert_eq!(
        checked["report"]["status"], "feasible",
        "{checked} {solved}"
    );
    assert_eq!(checked["report"]["values"], original["report"]["values"]);
    assert_eq!(
        checked["candidate_run"]["decisions"],
        json!([{"id":"pipe","value":"ben"},{"id":"wire","value":"ada"}])
    );
    assert_eq!(checked["candidate_run"]["score"], solved["score"]);
    assert!(checked["candidate_run"]["config"].get("engine").is_none());
    assert_eq!(checked["report"]["objective"], 7.);
    assert_eq!(checked["candidate"]["evaluation"]["score"], solved["score"]);
    from_run["candidate_run"]["plan_digest"] = json!("changed");
    assert_eq!(
        review("stale-run", json!(from_run))["code"],
        "stale_preview"
    );
    from_run["values"] = json!([1, 0, 0, 1]);
    assert_eq!(review("edited-run", from_run)["code"], "invalid_argument");
    let check =
        |values: Value| json!({"file":"crew.lp","mode":"check","values":values,"candidate":target});
    let good = review("good", check(json!(original["report"]["values"])));
    assert_eq!(good["candidate"]["evaluation"]["feasible"], true, "{good}");
    assert_eq!(good["candidate"]["plan"]["tasks"][0]["resource_idx"], 1);
    let bad = review("bad", check(json!([1, 0, 0, 1])));
    assert_eq!(bad["report"]["status"], "feasible");
    assert_eq!(bad["report"]["objective"], 10.);
    assert_eq!(bad["report"]["domain_verdict"], "unknown");
    assert_eq!(bad["candidate"]["evaluation"]["feasible"], false, "{bad}");
    assert!(
        bad["candidate"]["evaluation"]["analysis"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["name"] == "skill_match" && c["match_count"] == 2)
    );
    assert_eq!(
        review("partial", check(json!([0, 0, 0, 1])))["code"],
        "unmapped"
    );
    let mut stale = check(json!([1, 0, 0, 1]));
    stale["candidate"]["plan_digest"] = json!("changed");
    assert_eq!(review("stale", stale)["code"], "stale_preview");
    assert_eq!(good["feasibility_mismatch"], false);
    assert_eq!(bad["feasibility_mismatch"], true);
    assert_eq!(bad["candidate_links"]["type"], "Task");
    assert_eq!(
        bad["candidate_links"]["locations"]["pipe"],
        json!({"row":1,"column":3,"line":5,"symbol":"pipe_ada"})
    );
    assert_eq!(
        good["candidate_links"]["locations"]["pipe"]["symbol"],
        "pipe_ben"
    );
    let saved = json!({"file":"crew.lp","artifact":bad["artifact"]});
    let receipt = dispatch("save", "formulation.capture", json!(saved));
    assert_eq!(
        receipt["regressions"][0]["severity"], "solverforge",
        "{receipt}"
    );
    assert_eq!(
        dispatch("implicit", "formulation.replay", saved)["code"],
        "stale_preview"
    );
    let replay = dispatch(
        "replay",
        "formulation.replay",
        json!({"file":"crew.lp","artifact":bad["artifact"],"recheck_candidate":true}),
    );
    assert_eq!(replay["replay"]["reproduced"], true, "{replay}");
    assert_eq!(replay["candidate"], bad["candidate"]);
    assert_eq!(replay["candidate_links"], bad["candidate_links"]);
    assert_eq!(replay["report"]["domain_verdict"], "unknown");
    let stored = wb.call(
        "workbench.dataset",
        json!({"dataset":target["dataset"],"include_plan":true}),
    );
    assert_eq!(stored["dataset"]["plan"], plan);
}

#[test]
#[ignore = "builds a custom engine with cargo; make acceptance runs it"]
fn a_scalar_project_is_a_model_with_weights_that_solves() {
    let mut wb = bench("scalar");
    let parent = wb.dir.with_extension("projects");
    std::fs::create_dir(&parent).unwrap();
    let root = parent.join("crew-tasks");
    let create =
        json!({"path":parent,"starter":"crew-tasks","model":"crew-tasks","name":"Crew tasks"});
    let (started, build) = wb.register(create.clone());
    assert!(root.join("src/domain/plan.rs").is_file());
    assert_eq!(
        wb.refused("workbench.model_register", create),
        "project_exists"
    );
    assert_eq!(started["built"], true);
    assert_eq!(started["warnings"], json!([]));
    assert_eq!(build["status"], "done", "{build}");
    assert_eq!(build["phase"], "Ready");
    assert!(
        build["total"].as_i64().unwrap() > 50 && build["compiled"] == build["total"],
        "{build}"
    );
    assert!(!build["log"].as_str().unwrap().is_empty());
    let model = wb.call("workbench.model", json!({"model": "crew-tasks"}))["model"].clone();
    assert_eq!(
        (
            model["id"].clone(),
            model["kind"].clone(),
            model["name"].clone(),
            model["source"].clone()
        ),
        (
            json!("crew-tasks"),
            json!("custom"),
            json!("Crew tasks"),
            json!(root.canonicalize().unwrap().to_str().unwrap())
        )
    );
    assert_eq!(
        (
            model["weights"].clone(),
            model["view"].clone(),
            model["changed"].clone()
        ),
        (json!(true), json!("assignments"), json!(false))
    );
    assert_eq!(model["demos"], json!(["STANDARD", "SMALL", "LARGE"]));
    let mut levels: Vec<(String, String, String)> = model["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["name"].as_str().unwrap().into(),
                c["level"].as_str().unwrap().into(),
                c["group"].as_str().unwrap().into(),
            )
        })
        .collect();
    levels.sort();
    assert_eq!(
        levels,
        [
            (
                "assign_every_task".into(),
                "hard".into(),
                "Hard rules".into()
            ),
            ("skill_match".into(), "hard".into(), "Hard rules".into()),
            ("spread_hours".into(), "soft".into(), "Soft goals".into()),
        ]
    );
    // Stock models list first.
    let ids: Vec<Value> = wb.call("workbench.models", json!({}))["models"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].clone())
        .collect();
    assert_eq!(ids, [json!("toy"), json!("crew-tasks")]);
    // Registering an unchanged project again builds nothing.
    let (again, _) = wb.register(json!({"path": root.to_str().unwrap()}));
    assert_eq!(
        (again["built"].clone(), again["build"].clone()),
        (json!(false), Value::Null)
    );

    let dataset = wb.call(
        "workbench.dataset_create",
        json!({"model": "crew-tasks", "demo": "SMALL"}),
    )["dataset"]
        .clone();
    let before = wb.call("workbench.evaluate", json!({"dataset": dataset["id"]}))["run"].clone();
    assert_eq!(before["score"], "-8hard/0soft");
    let open = before["kpis"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["id"] == "tasks_resource_idx_open")
        .unwrap()["value"]
        .clone();
    assert_eq!(open, 8.0);
    // A profile weights a constraint through the plan's #[constraint_weights] field.
    wb.call(
        "workbench.profile_save",
        json!({"model": "crew-tasks", "name": "Assign first", "settings": {"weights": {"assign_every_task": 3}}}),
    );
    let weighted = wb.call(
        "workbench.evaluate",
        json!({"dataset": dataset["id"], "profile": "Assign first"}),
    )["run"]
        .clone();
    assert_eq!(weighted["score"], "-24hard/0soft");
    let run = wb.solve(&dataset);
    assert_eq!(
        (run["status"].clone(), run["feasible"].clone()),
        (json!("completed"), json!(true)),
        "{run}"
    );

    // A change to the project shows on the model and a new registration rebuilds it.
    let lib = root.join("src/lib.rs");
    std::fs::write(&lib, std::fs::read_to_string(&lib).unwrap() + "\n").unwrap();
    assert_eq!(
        wb.call("workbench.model", json!({"model": "crew-tasks"}))["model"]["changed"],
        true
    );
    let (rebuilt, build) = wb.register(json!({"path": root.to_str().unwrap()}));
    assert_eq!(
        (rebuilt["built"].clone(), build["status"].clone()),
        (json!(true), json!("done"))
    );
    assert_eq!(
        wb.call("workbench.model", json!({"model": "crew-tasks"}))["model"]["changed"],
        false
    );

    // Registration refuses a stock id and another project's id.
    assert_eq!(
        wb.refused(
            "workbench.model_register",
            json!({"path": root.to_str().unwrap(), "model": "toy"})
        ),
        "id_taken"
    );
    let other = wb.dir.with_extension("projects").join("elsewhere");
    copy_dir(&root, &other);
    assert_eq!(
        wb.refused(
            "workbench.model_register",
            json!({"path": other.to_str().unwrap(), "model": "crew-tasks"})
        ),
        "id_taken"
    );
}

#[test]
#[ignore = "builds a custom engine with cargo; make acceptance runs it"]
fn a_list_project_solves_its_rounds_without_weights() {
    let mut wb = bench("list");
    let root = wb.project("route-visits");
    let (started, build) = wb.register(json!({"path": root.to_str().unwrap()}));
    assert_eq!(build["status"], "done", "{build}");
    assert!(
        started["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w.as_str().unwrap().contains("#[constraint_weights]"))
    );
    let model = wb.call("workbench.model", json!({"model": "route-visits"}))["model"].clone();
    assert_eq!(model["weights"], false);
    assert_eq!(model["name"], "Route Visits");
    assert_eq!(
        wb.refused(
            "workbench.profile_save",
            json!({"model": "route-visits", "name": "Heavier", "settings": {"weights": {"short_routes": 2}}})
        ),
        "weights_unsupported"
    );
    let dataset = wb.call(
        "workbench.dataset_create",
        json!({"model": "route-visits", "demo": "SMALL"}),
    )["dataset"]
        .clone();
    let run = wb.solve(&dataset);
    assert_eq!(run["status"], "completed", "{run}");
    // Ten visits on three vans of capacity 4, 5 and 6: the even split 4/3/3 costs 34.
    assert_eq!(run["score"], "0hard/-34soft");

    // Removing it drops its data and engine but not the project.
    assert_eq!(
        wb.refused("workbench.model_remove", json!({"model": "toy"})),
        "stock_model"
    );
    let built = wb.dir.join("custom").join("route-visits");
    assert!(built.is_dir());
    wb.call("workbench.model_remove", json!({"model": "route-visits"}));
    assert_eq!(
        wb.refused("workbench.model", json!({"model": "route-visits"})),
        "unknown_model"
    );
    assert!(
        wb.call("workbench.datasets", json!({"model": ""}))["datasets"]
            .as_array()
            .unwrap()
            .iter()
            .all(|d| d["model_id"] != "route-visits")
    );
    assert!(!built.exists() && root.join("Cargo.toml").is_file());
}

#[test]
#[ignore = "builds a custom engine with cargo; make acceptance runs it"]
fn a_build_failure_reports_the_compiler_errors_and_registers_nothing() {
    let mut wb = bench("broken");
    let root = wb.project("route-visits");
    let path = root.join("src/constraints/short_routes.rs");
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace("entity.visits.len() as i64;", "entity.stops.len() as i64;");
    std::fs::write(&path, text).unwrap();
    let (_, build) = wb.register(json!({"path": root.to_str().unwrap()}));
    assert_eq!(
        (build["status"].clone(), build["error"]["code"].clone()),
        (json!("failed"), json!("build_failed")),
        "{build}"
    );
    assert!(
        build["error"]["errors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l.as_str().unwrap().contains("no field `stops`")),
        "{build}"
    );
    assert_eq!(
        wb.refused("workbench.model", json!({"model": "route-visits"})),
        "unknown_model"
    );
}

#[test]
fn a_project_is_refused_before_any_build() {
    let mut wb = bench("refused");
    let root = wb.project("crew-tasks");
    let cargo = root.join("Cargo.toml");
    let text = std::fs::read_to_string(&cargo)
        .unwrap()
        .replace("version = \"0.31.1\"", "version = \"0.26.1\"");
    std::fs::write(&cargo, text).unwrap();
    assert_eq!(
        wb.refused(
            "workbench.model_register",
            json!({"path": root.to_str().unwrap()})
        ),
        "version_mismatch"
    );
    assert_eq!(
        wb.refused(
            "workbench.model_register",
            json!({"path": root.join("src").to_str().unwrap()})
        ),
        "not_a_project"
    );
    let good = wb.project("route-visits");
    assert_eq!(
        wb.refused(
            "workbench.model_register",
            json!({"path": good.to_str().unwrap(), "model": "Bad Id"})
        ),
        "invalid_id"
    );
    let hidden = wb.dir.with_extension("projects").join(".hidden");
    copy_dir(&root, &hidden);
    assert_eq!(
        wb.refused(
            "workbench.model_register",
            json!({"path": hidden.to_str().unwrap()})
        ),
        "protected_path"
    );
    assert!(
        wb.call("workbench.model_build", json!({}))["builds"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}
