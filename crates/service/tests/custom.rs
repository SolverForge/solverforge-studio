//! S05 acceptance for custom models: upstream's tests/test_custom.py
//! registered-and-used cases, translated. Each fixture is a solverforge-cli
//! project whose engine Studio generates and builds with cargo, so these
//! need a Rust toolchain and the crates.io registry; `make acceptance` runs
//! them. Builds share one cargo target directory and are incremental after
//! the first.

#[path = "support/worker.rs"]
mod worker;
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
        std::env::set_var("STUDIO_DISPATCH_WORKER", worker::dispatch());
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
#[ignore = "make acceptance: builds the CLI project and checks the same assignment through both engines"]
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
        "crew-finish.lp":include_str!("../../../docs/studio/case/crew-finish.lp"),
        "crew-finish.lp.mapping.json":include_str!("../../../docs/studio/case/crew-finish.lp.mapping.json"),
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
    assert_eq!(target["model_name"], build["name"], "{target}");
    assert_eq!(target["revision"], 1);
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
    let auxiliary = review(
        "aux-inspect",
        json!({"file":"crew-finish.lp","mode":"inspect"}),
    );
    let mut completion = from_run.clone();
    completion["file"] = json!("crew-finish.lp");
    completion["candidate"]["mapping_digest"] = auxiliary["mapping_digest"].clone();
    assert_eq!(
        review("no-inference", completion.clone())["code"],
        "unmapped"
    );
    completion["mode"] = json!("completion");
    let finished = review("aux-complete", completion.clone());
    assert_eq!(finished["report"]["status"], "optimal", "{finished}");
    assert_eq!(finished["report"]["pins"], json!({"1":0,"2":1,"3":1,"4":0}));
    assert_eq!(finished["report"]["values"][0], 6.);
    assert_eq!(finished["report"]["objective"], 6.);
    assert_eq!(
        finished["candidate_run"]["plan_digest"],
        solved["plan_digest"]
    );
    assert_eq!(
        finished["candidate"]["evaluation"]["score"],
        solved["score"]
    );
    assert_eq!(
        finished["candidate_run"]["decisions"],
        checked["candidate_run"]["decisions"]
    );
    let mut edit = json!({"file":"crew-finish.lp","mode":"check","candidate":completion["candidate"],
        "base_values":[9,1,0,0,1],"decisions":[{"id":"wire","value":"ada"},{"id":"pipe","value":"ben"}]});
    let crew_review = review(
        "correct-crew",
        json!({"file":"crew.lp","mode":"check","candidate":target,"base_values":[1,0,0,1],"decisions":edit["decisions"]}),
    );
    let corrected = review("correct", edit.clone());
    assert_eq!(corrected["report"]["objective"], 9., "{corrected}");
    assert_eq!(corrected["report"]["check"]["feasible"], true);
    assert_eq!(corrected["candidate"]["evaluation"]["feasible"], true);
    assert!(corrected.get("candidate_run").is_none());
    let mut rejected = edit.clone();
    rejected["decisions"] = json!([{"id":"wire","value":"ben"},{"id":"pipe","value":"ada"}]);
    let rejected = review("reject-edit", rejected);
    edit["decisions"].as_array_mut().unwrap().pop();
    assert_eq!(review("missing-choice", edit.clone())["code"], "unmapped");
    edit["candidate_run"] = completion["candidate_run"].clone();
    assert_eq!(review("overwrite-solve", edit)["code"], "invalid_argument");
    completion["pins"] = json!({"0":9});
    assert_eq!(review("no-edits", completion)["code"], "invalid_argument");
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
    let save =
        |r: &Value| json!({"file":"crew-finish.lp","review":r["review"],"artifact":r["artifact"]});
    let op = "formulation.save_candidate";
    // Exercise both representations of the exact same real candidate review.
    let db = rusqlite::Connection::open(wb.dir.join("service.db")).unwrap();
    let set_review = |value: &Value, reference: bool| {
        assert_eq!(
            db.execute(
                "UPDATE receipts SET response=?1,report_ref=?2 WHERE key='correct'",
                rusqlite::params![value.to_string(), reference]
            )
            .unwrap(),
            1
        )
    };
    set_review(&corrected, false);
    let mut link = save(&corrected);
    link["link_only"] = json!(true);
    let count = || {
        db.query_row("SELECT count(*) FROM wb_datasets", [], |r| {
            r.get::<_, usize>(0)
        })
        .unwrap()
    };
    let before = count();
    let linked = dispatch("link", op, link.clone());
    assert!(linked["linked_revision"].is_string(), "{linked}");
    assert_eq!(linked["linked_revision"], target["dataset_revision"]);
    assert_eq!(dispatch("link", op, link), linked);
    assert_eq!(count(), before);
    let second = dispatch(
        "link-crew",
        op,
        json!({"file":"crew.lp","review":crew_review["review"],"artifact":crew_review["artifact"],"link_only":true}),
    );
    assert_eq!(
        second["linked_revision"], target["dataset_revision"],
        "{second}"
    );
    assert_eq!(count(), before);
    // A finished solve that passed is evidence too, without an edit.
    let from_solve = dispatch(
        "link-solve",
        op,
        json!({"file":"crew.lp","review":checked["review"],"artifact":checked["artifact"],"link_only":true}),
    );
    assert_eq!(
        from_solve["linked_revision"], target["dataset_revision"],
        "{from_solve}"
    );
    assert_eq!(count(), before);
    assert_eq!(dispatch("keep-inline", op, save(&corrected))["ok"], true);
    set_review(&save(&corrected), true);
    assert_eq!(
        dispatch("refuse", op, save(&rejected))["code"],
        "invalid_plan"
    );
    let mut wrong = save(&corrected);
    wrong["artifact"] = rejected["artifact"].clone();
    assert_eq!(dispatch("wrong", op, wrong)["code"], "stale_preview");
    let saved = dispatch("keep", op, save(&corrected));
    assert_eq!(saved["ok"], true, "{saved}");
    assert_eq!(dispatch("keep", op, save(&corrected)), saved);
    let mut draft = json!({"datasets":[target["dataset"]],"profiles":["Standard"],"budget_cpu_s":60,"budget_wall_s":90,"overrides":{"solve":{"seconds":2}}});
    let options = wb.call("workbench.experiment_plan", draft.clone());
    let input = &options["plan"]["inputs"][0];
    assert_eq!(input["checks"].as_array().unwrap().len(), 3);
    assert!(input["association"].is_null());
    assert_eq!(
        wb.refused("workbench.experiment_create", draft.clone()),
        "check_required"
    );
    let key = target["dataset"].as_str().unwrap();
    draft["checks"][key] = json!("not-linked");
    assert_eq!(
        wb.refused("workbench.experiment_plan", draft.clone()),
        "stale_preview"
    );
    for choice in [&crew_review, &corrected] {
        draft["checks"][key] = choice["artifact"].clone();
        let preview = wb.call("workbench.experiment_plan", draft.clone());
        assert_eq!(
            preview["plan"]["inputs"][0]["association"]["file"],
            choice["file"]
        );
        draft["preview_token"] = preview["plan"]["preview_token"].clone();
    }
    draft["accept_checks"] = json!(true);
    let selected = wb.call("workbench.experiment_create", draft);
    let pinned: String = db
        .query_row(
            "SELECT judge_config->>'$.formulation.file' FROM wb_runs WHERE experiment=?1",
            [selected["experiment"]["id"].as_str().unwrap()],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(pinned, "crew-finish.lp");
    let child = wb.call(
        "workbench.dataset",
        json!({"dataset":saved["child_dataset"]["id"],"include_plan":true}),
    );
    assert_eq!(child["dataset"]["parent_id"], target["dataset"]);
    assert_eq!(child["dataset"]["plan"], corrected["candidate"]["plan"]);
    let stored = wb.call(
        "workbench.dataset",
        json!({"dataset":target["dataset"],"include_plan":true}),
    );
    assert_eq!(stored["dataset"]["plan"], plan);

    let mut proposal = json!({"datasets":[child["dataset"]["id"]],"profiles":["Standard"],"budget_cpu_s":60,"budget_wall_s":90,"overrides":{"solve":{"seconds":2}}});
    let preview = wb.call("workbench.experiment_plan", proposal.clone());
    assert_eq!(
        preview["plan"]["inputs"][0]["association"]["artifact"],
        corrected["artifact"]
    );
    proposal["preview_token"] = preview["plan"]["preview_token"].clone();
    assert_eq!(
        wb.refused("workbench.experiment_create", proposal.clone()),
        "confirmation_required"
    );
    proposal["accept_checks"] = json!(true);
    let comparison = wb.call("workbench.experiment_create", proposal);
    let deadline = Instant::now() + Duration::from_secs(90);
    let best = loop {
        let response = wb.call(
            "workbench.experiment",
            json!({"experiment":comparison["experiment"]["id"]}),
        );
        let report = &response["experiment"];
        assert_eq!(report["judge_errors"], json!([]), "{report}");
        if report["done"] == true {
            assert_eq!(report["cells"][0]["finished"], 1, "{report}");
            break report["cells"][0]["best"].clone();
        }
        assert!(Instant::now() < deadline, "{report}");
        std::thread::sleep(Duration::from_millis(200));
    };
    assert_eq!(best["score"], "6.0", "{best}");
    assert_eq!(best["sense"], "minimize");
    assert_eq!(best["feasible"], true);
    let result = wb.call("workbench.run", json!({"run":best["run_id"]}));
    let check = &result["run"]["config"]["formulation_check"];
    assert_eq!(check["mapping_digest"], auxiliary["mapping_digest"]);
    assert_eq!(check["original_feasibility"], "pass");
    assert_eq!(check["domain_feasibility"], "unknown");
    assert_eq!(check["auxiliary_completion"], true);
}

#[test]
#[ignore = "make acceptance: builds the registered parent with cargo"]
fn review_shows_the_diff_and_writes_nothing() {
    use sha2::{Digest, Sha256};
    let mut wb = bench("variant-review");
    let root = wb.project("crew-tasks");
    let (_, parent) = wb.register(json!({"path":root}));
    assert_eq!(parent["status"], "done", "{parent}");
    let model = json!({"model":"crew-tasks"});
    let source = wb.call("workbench.variant_source", model.clone());
    let file = "src/constraints/spread_hours.rs";
    let original = source["sources"][file].as_str().unwrap();
    let edited = original.replace("left.hours * right.hours", "2 * left.hours * right.hours");
    let path = root.with_file_name("preview");
    let mut args = json!({"model":"crew-tasks","revision":source["revision"],
        "edits":{(file):edited},"path":path});
    let op = "workbench.variant_review";
    let review = wb.call(op, args.clone());
    assert_eq!(review["network"], "none");
    assert_eq!(review["dependencies"], "unchanged");
    let change = &review["changes"][0];
    assert_eq!(change["file"], file);
    assert_eq!(
        change["before_sha256"],
        format!("{:x}", Sha256::digest(original))
    );
    assert_eq!(
        change["after_sha256"],
        format!("{:x}", Sha256::digest(&edited))
    );
    let lines = change["hunks"].as_array().unwrap();
    let old: Vec<_> = original.split_inclusive('\n').collect();
    let at = old
        .iter()
        .position(|l| l.contains("left.hours * right.hours"))
        .unwrap();
    let mut expected: Vec<_> = old[at.saturating_sub(3)..at]
        .iter()
        .map(|l| format!(" {l}"))
        .collect();
    expected.push(format!("-{}", old[at]));
    expected.push(format!(
        "+{}",
        edited.split_inclusive('\n').nth(at).unwrap()
    ));
    expected.extend(old.iter().skip(at + 1).take(3).map(|l| format!(" {l}")));
    assert_eq!(lines, &expected);
    args["edits"] = json!({"Cargo.toml":"changed"});
    assert_eq!(wb.refused(op, args.clone()), "invalid_argument");
    args["revision"] = json!("stale");
    assert_eq!(wb.refused(op, args), "stale");
    assert!(!path.exists());
    assert_eq!(wb.call("workbench.variant_source", model), source);
}

#[test]
#[ignore = "make acceptance: builds the draft's parent with cargo"]
fn drafts_survive_reopen_and_record_the_proposer() {
    let mut wb = bench("variant-drafts");
    let root = wb.project("crew-tasks");
    let (_, parent) = wb.register(json!({"path":root}));
    assert_eq!(parent["status"], "done", "{parent}");
    let model = json!({"model":"crew-tasks"});
    let source = wb.call("workbench.variant_source", model.clone());
    let mut proposal = json!({"model":"crew-tasks", "revision":source["revision"],
        "edits":{"solver.toml":"[termination]\nseconds_spent_limit = 5\n"}});
    let save = "workbench.variant_draft_save";
    let mine = wb.call(save, proposal.clone());
    proposal["edits"]["solver.toml"] = json!("[termination]\nseconds_spent_limit = 10\n");
    let agent = wb.service.dispatch(&Command {
        v: 1,
        id: "agent-proposal".into(),
        project: None,
        expected_revision: None,
        op: save.into(),
        args: proposal.clone(),
        actor: "cli".into(),
    });
    assert_eq!(agent["ok"], true, "{agent}");
    wb.service = Service::open(&wb.dir).unwrap();
    let list = "workbench.variant_drafts";
    let drafts = wb.call(list, model.clone());
    assert_eq!(drafts["drafts"][0]["id"], agent["id"]);
    assert_eq!(drafts["drafts"][0]["edits"], proposal["edits"]);
    assert_eq!(drafts["drafts"][1]["id"], mine["id"]);
    assert_eq!(drafts["drafts"][1]["proposed_by"], "ui");
    proposal["id"] = agent["id"].clone();
    proposal["edits"]["solver.toml"] = json!("[termination]\nseconds_spent_limit = 15\n");
    proposal["id"] = wb.call(save, proposal.clone())["id"].clone();
    let path = root.with_file_name("accepted");
    proposal["path"] = json!(path);
    wb.call("workbench.variant_create", proposal);
    let record: Value =
        serde_json::from_slice(&std::fs::read(path.join("studio-variant.json")).unwrap()).unwrap();
    assert_eq!(record["accepted_by"], "ui");
    assert_eq!(record["proposed_by"], "cli");
    assert_eq!(
        wb.call(list, model.clone())["drafts"],
        json!([drafts["drafts"][1]])
    );
    assert_eq!(wb.call("workbench.variant_source", model), source);
}

#[test]
#[ignore = "make acceptance: builds the parent and a variant with a doubled skill penalty"]
fn changed_penalty_is_caught_on_fixed_plans() {
    let mut wb = bench("penalty");
    let root = wb.project("crew-tasks");
    let (_, parent) = wb.register(json!({"path": root}));
    assert_eq!(parent["status"], "done", "{parent}");
    let source = wb.call("workbench.variant_source", json!({"model":"crew-tasks"}));
    let path = root.with_file_name("double");
    let file = "src/constraints/skill_match.rs";
    let one = "<HardSoftScore as Score>::one_hard()";
    let edit = source["sources"][file]
        .as_str()
        .unwrap()
        .replace(one, &format!("{one} + {one}"));
    let copy = wb.call("workbench.variant_create",json!({"model":"crew-tasks","revision":source["revision"],"path":path,"edits":{(file):edit}}));
    let (_, build) =
        wb.register(json!({"path":path,"model":"double","candidate":copy["record"]["variant"]}));
    assert_eq!(build["status"], "done", "{build}");
    let demo = wb.call(
        "workbench.dataset_create",
        json!({"model":"crew-tasks","demo":"SMALL"}),
    );
    let operations: Vec<_> = (0..8)
        .map(|i| json!({"op":"replace","path":format!("/tasks/{i}/resource_idx"),"value":0}))
        .collect();
    let assigned = wb.call(
        "workbench.dataset_patch",
        json!({"dataset":demo["dataset"]["id"],"operations":operations}),
    );
    let id = &assigned["dataset"]["id"];
    let result = wb.call(
        "workbench.variant_check",
        json!({"model":"double","datasets":[id]}),
    );
    let fixed = &result["results"][0]["fixed"];
    assert_eq!(fixed["status"], "mismatch", "{result}");
    assert_eq!(fixed["differences"][0]["name"], "skill_match");
    let saved = wb.call(
        "workbench.dataset",
        json!({"dataset":fixed["regression"],"include_plan":true}),
    );
    assert_eq!(saved["dataset"]["parent_id"], *id);
    let tasks = saved["dataset"]["plan"]["tasks"].as_array().unwrap();
    assert_eq!(
        tasks
            .iter()
            .filter(|t| !t["resource_idx"].is_null())
            .count(),
        1
    );
}

#[test]
#[ignore = "make acceptance: builds the parent and accepted variant with cargo"]
fn accepted_variant_builds_with_identity() {
    accepted_variant("identity");
}

fn accepted_variant(case: &str) -> (Bench, PathBuf) {
    use sha2::{Digest, Sha256};
    let mut wb = bench(case);
    let root = wb.project("crew-tasks");
    let (_, parent) = wb.register(json!({"path": root}));
    assert_eq!(parent["status"], "done", "{parent}");
    let source = wb.call("workbench.variant_source", json!({"model":"crew-tasks"}));
    let path = root.with_file_name("accepted");
    let settings = format!(
        "{}\n# accepted\n",
        source["sources"]["solver.toml"].as_str().unwrap()
    );
    let copy = wb.call(
        "workbench.variant_create",
        json!({
            "model":"crew-tasks", "revision":source["revision"], "path":path,
            "edits":{"solver.toml":settings}
        }),
    );
    let (_, build) = wb.register(json!({
        "path":path, "model":"accepted", "candidate":copy["record"]["variant"]
    }));
    assert_eq!(build["status"], "done", "{build}");
    let folder = wb
        .dir
        .join("custom/accepted")
        .join(build["id"].as_str().unwrap());
    let identity: Value =
        serde_json::from_slice(&std::fs::read(folder.join("build.json")).unwrap()).unwrap();
    assert_eq!(identity, build["build_identity"]);
    let hash = |file: PathBuf| format!("{:x}", Sha256::digest(std::fs::read(file).unwrap()));
    let binary = format!(
        "solverforge-workbench-accepted{}",
        std::env::consts::EXE_SUFFIX
    );
    assert_eq!(identity["binary_sha256"], hash(folder.join(&binary)));
    assert_eq!(
        identity["cargo_lock_sha256"],
        hash(folder.join("Cargo.lock"))
    );
    assert_eq!(
        identity["solver_toml_sha256"],
        hash(path.join("solver.toml"))
    );
    assert_ne!(
        identity["source_tree"],
        parent["build_identity"]["source_tree"]
    );
    assert_eq!(identity["profile"], "release");
    let host = format!("host: {}", identity["target"].as_str().unwrap());
    assert!(
        identity["rustc"]
            .as_str()
            .unwrap()
            .lines()
            .any(|line| line == host)
    );
    wb.service = Service::open(&wb.dir).unwrap();
    let model = wb.call("workbench.model", json!({"model":"accepted"}));
    assert_eq!(model["model"]["build_identity"], identity);
    (wb, folder.join(binary))
}

fn check_demo(wb: &mut Bench) -> Value {
    let demo = wb.call(
        "workbench.dataset_create",
        json!({"model":"crew-tasks","demo":"SMALL"}),
    );
    wb.call(
        "workbench.variant_check",
        json!({"model":"accepted","datasets":[demo["dataset"]["id"]]}),
    )["results"][0]
        .clone()
}

#[test]
#[ignore = "make acceptance: builds the parent, variant and full-assert worker"]
fn unchanged_variant_passes_both_checks() {
    let (mut wb, binary) = accepted_variant("full-assert");
    let before = std::fs::read(&binary).unwrap();
    let source = wb.call("workbench.variant_source", json!({"model":"accepted"}));
    let result = check_demo(&mut wb);
    assert_eq!(result["fixed"]["status"], "pass", "{result}");
    assert_eq!(result["incremental"]["status"], "pass", "{result}");
    assert!(
        result["incremental"]["steps"].as_u64().unwrap() > 0,
        "{result}"
    );
    assert!(before == std::fs::read(binary).unwrap());
    wb.service = Service::open(&wb.dir).unwrap();
    let reopened = wb.call("workbench.variant_source", json!({"model":"accepted"}));
    assert_eq!(reopened["sources"], source["sources"]);
    assert_eq!(reopened["check"]["results"][0], result);
}

#[test]
#[ignore = "make acceptance: builds then removes a variant engine"]
fn engine_error_is_unknown() {
    let (mut wb, binary) = accepted_variant("missing-check");
    std::fs::remove_file(binary).unwrap();
    let result = check_demo(&mut wb);
    for key in ["fixed", "incremental"] {
        assert_eq!(result[key]["status"], "unknown", "{result}");
        assert_eq!(result[key]["error"]["code"], "engine_missing", "{result}");
    }
}

#[test]
#[ignore = "builds a custom engine with cargo; make acceptance runs it"]
fn stale_build_is_refused_and_previous_build_kept() {
    let mut wb = bench("stale-build");
    let root = wb.project("crew-tasks");
    let (_, build) = wb.register(json!({"path": root}));
    assert_eq!(build["status"], "done", "{build}");
    let created = wb.call(
        "workbench.dataset_create",
        json!({"model":"crew-tasks","demo":"SMALL"}),
    );
    let dataset = &created["dataset"];
    let run = wb.solve(dataset);
    assert_eq!(run["build_digest"], build["build_digest"]);
    let source = root.join("src/lib.rs");
    let original = std::fs::read_to_string(&source).unwrap();
    std::fs::write(&source, format!("{original}\n")).unwrap();
    assert_eq!(
        wb.refused("workbench.solve", json!({"dataset":dataset["id"]})),
        "stale_build"
    );
    let args = json!({"datasets":[dataset["id"]],"profiles":["Standard"],"budget_cpu_s":60,"budget_wall_s":90,"overrides":{"solve":{"seconds":3}}});
    for op in ["workbench.experiment_plan", "workbench.experiment_create"] {
        assert_eq!(wb.refused(op, args.clone()), "stale_build");
    }
    let saved = wb.call("workbench.run", json!({"run":run["id"]}));
    assert_eq!(saved["run"]["score"], run["score"]);
    assert_eq!(saved["run"]["build_digest"], build["build_digest"]);
    std::fs::write(source, original).unwrap();
    wb.call("workbench.experiment_plan", args);
}

#[test]
#[ignore = "builds a custom engine with cargo; make acceptance runs it"]
fn an_older_build_that_reads_different_data_is_not_offered() {
    let mut wb = bench("older-schema");
    let root = wb.project("crew-tasks");
    let (_, first) = wb.register(json!({"path":root}));
    assert_eq!(first["status"], "done", "{first}");
    let rule = root.join("src/constraints/spread_hours.rs");
    let text = std::fs::read_to_string(&rule).unwrap();
    std::fs::write(
        &rule,
        text.replace("left.hours * right.hours", "2 * left.hours * right.hours"),
    )
    .unwrap();
    let (_, second) = wb.register(json!({"path":root,"model":"crew-tasks"}));
    assert_eq!(second["status"], "done", "{second}");
    let dataset = wb.call(
        "workbench.dataset_create",
        json!({"model":"crew-tasks","demo":"SMALL"}),
    )["dataset"]["id"]
        .clone();
    let offered = |wb: &mut Bench| -> Vec<Value> {
        wb.call("workbench.compatible", json!({"dataset":dataset}))["versions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|choice| choice["version"]["build"].clone())
            .collect()
    };
    // A changed rule reads the same data, so the older build still fits.
    assert!(offered(&mut wb).contains(&first["build_digest"]));

    let task = root.join("src/domain/task.rs");
    let text = std::fs::read_to_string(&task).unwrap();
    let field = "    #[serde(default)]\n    pub crew_note: Option<String>,\n";
    let at = text.find("    pub hours").unwrap();
    std::fs::write(&task, format!("{}{field}{}", &text[..at], &text[at..])).unwrap();
    for file in [task, root.join("src/data/data_seed.rs")] {
        let text = std::fs::read_to_string(&file).unwrap();
        let made = text.replacen(
            "resource_idx: None,",
            "resource_idx: None,\n            crew_note: None,",
            1,
        );
        std::fs::write(&file, made).unwrap();
    }
    let (_, third) = wb.register(json!({"path":root,"model":"crew-tasks"}));
    assert_eq!(third["status"], "done", "{third}");
    let builds = offered(&mut wb);
    assert!(builds.contains(&third["build_digest"]));
    for older in [&first, &second] {
        assert!(!builds.contains(&older["build_digest"]));
        assert_eq!(
            wb.refused(
                "workbench.settings",
                json!({"dataset":dataset,"model":"crew-tasks","build":older["build_digest"]}),
            ),
            "incompatible_versions"
        );
    }
}

#[test]
#[ignore = "make acceptance: builds the parent and a changed optimizer with cargo"]
fn variants_of_one_parent_compare_on_the_same_datasets() {
    let mut wb = bench("variant-comparison");
    let root = wb.project("crew-tasks");
    let (_, parent) = wb.register(json!({"path":root}));
    assert_eq!(parent["status"], "done", "{parent}");
    let source = wb.call("workbench.variant_source", json!({"model":"crew-tasks"}));
    let file = "src/constraints/spread_hours.rs";
    let edited = source["sources"][file]
        .as_str()
        .unwrap()
        .replace("left.hours * right.hours", "2 * left.hours * right.hours");
    let path = root.with_file_name("double");
    let copy = wb.call("workbench.variant_create",json!({"model":"crew-tasks","revision":source["revision"],"path":path,"edits":{(file):edited}}));
    let args = json!({"path":path,"model":"double","candidate":copy["record"]["variant"]});
    std::fs::write(path.join(file), format!("{edited}\n")).unwrap();
    assert_eq!(
        wb.refused("workbench.model_register", args.clone()),
        "project_changed"
    );
    std::fs::write(path.join(file), edited).unwrap();
    let (_, child) = wb.register(args);
    assert_eq!(child["status"], "done", "{child}");
    assert_eq!(child["parent_model"], "crew-tasks");
    assert!(child["domain_digest"].is_string());
    assert_eq!(child["domain_digest"], parent["domain_digest"]);
    let dataset = wb.call(
        "workbench.dataset_create",
        json!({"model":"crew-tasks","demo":"SMALL"}),
    );
    let versions = [&child, &parent]
        .map(|b| json!({"model":b["model_id"],"build":b["build_digest"],"profile":"Standard"}));
    let args = json!({"datasets":[dataset["dataset"]["id"]],"versions":versions,"budget_cpu_s":60,"budget_wall_s":90,"overrides":{"solve":{"seconds":3}}});
    let mut single = versions[0].clone();
    single["dataset"] = dataset["dataset"]["id"].clone();
    let draft = wb.call("workbench.settings", single.clone());
    assert_eq!(draft["input_model"], "crew-tasks");
    assert_eq!(draft["model"], "double");
    single["preview_token"] = draft["preview_token"].clone();
    let measured = wb.call("workbench.evaluate", single);
    assert_eq!(measured["run"]["build_digest"], child["build_digest"]);
    assert_eq!(
        measured["run"]["dataset_revision"],
        draft["input"]["revision"]
    );
    let variant_source = std::fs::read(path.join(file)).unwrap();
    std::fs::write(path.join(file), [variant_source.as_slice(), b"\n"].concat()).unwrap();
    assert_eq!(
        wb.refused("workbench.experiment_create", args.clone()),
        "stale_build"
    );
    std::fs::write(path.join(file), variant_source).unwrap();
    let comparison = wb.call("workbench.experiment_create", args.clone());
    let deadline = Instant::now() + Duration::from_secs(90);
    let report = loop {
        let response = wb.call(
            "workbench.experiment",
            json!({"experiment":comparison["experiment"]["id"]}),
        );
        let report = &response["experiment"];
        assert_eq!(report["judge_errors"], json!([]), "{report}");
        if report["done"] == true {
            break report.clone();
        }
        assert!(Instant::now() < deadline, "{report}");
        std::thread::sleep(Duration::from_millis(200));
    };
    assert_eq!(report["model_id"], "crew-tasks");
    assert_eq!(report["correctness_warning"], "unknown");
    let preview = wb.call(
        "workbench.experiment",
        json!({"experiment":report["id"],"include_report":true}),
    );
    let markdown = preview["markdown"].as_str().unwrap();
    assert!(
        markdown.contains("+++ b/src/constraints/spread_hours.rs"),
        "{markdown}"
    );
    assert!(markdown.contains("2 * left.hours * right.hours"));
    assert!(markdown.contains(source["revision"].as_str().unwrap()));
    for (i, pin) in versions.iter().enumerate() {
        let cell = &report["cells"][i];
        assert_eq!(cell["finished"], 1, "{report}");
        let result = wb.call("workbench.run", json!({"run":cell["best"]["run_id"]}));
        let run = &result["run"];
        assert_eq!(run["model"], pin["model"]);
        assert_eq!(run["build_digest"], pin["build"]);
        assert_eq!(run["dataset"], dataset["dataset"]["id"]);
        assert_eq!(run["score"] == cell["best"]["score"], i == 1, "{cell}");
        if run["model"] == "double" {
            let kit = root.with_file_name("double-kit");
            let review = wb.call("workbench.optimizer_preview", json!({"run":run["id"]}));
            let mut export = json!({"run":run["id"],"path":kit,"include_data":true,
                "review":review["review"],"expected_plan":"stale"});
            assert_eq!(
                wb.refused("workbench.export_optimizer", export.clone()),
                "stale"
            );
            assert!(!kit.exists());
            export["expected_plan"] = run["plan_digest"].clone();
            wb.call("workbench.export_optimizer", export);
            let card: Value =
                serde_json::from_slice(&std::fs::read(kit.join("model.json")).unwrap()).unwrap();
            assert_eq!(card["model"], "double");
            let mapping: Value =
                serde_json::from_slice(&std::fs::read(kit.join("mapping.json")).unwrap()).unwrap();
            assert_eq!(mapping["model"], card["model"]);
            assert!(!mapping["constraints"].as_array().unwrap().is_empty());
            assert!(kit.join(mapping["variables"].as_str().unwrap()).is_file());
            assert_eq!(card["build_identity"], child["build_identity"]);
            assert_eq!(card["build_identity"]["binary_sha256"], pin["build"]);
            assert_eq!(card["run"]["score"], run["score"]);
            assert_eq!(card["run"]["judged_score"], cell["best"]["score"]);
            assert_eq!(
                std::fs::read(kit.join("model").join(file)).unwrap(),
                std::fs::read(path.join(file)).unwrap()
            );
        }
    }
}

#[test]
#[ignore = "builds a custom engine with cargo; make acceptance runs it"]
fn a_scalar_project_is_a_model_with_weights_that_solves() {
    let mut wb = bench("scalar");
    let root = wb.project("crew-tasks");
    let first = wb.call("problem.create", json!({"name":"First"}))["problem"]["id"].clone();
    let second = wb.call("problem.create", json!({"name":"Second"}))["problem"]["id"].clone();
    let (started, build) = wb.register(json!({"path": root.to_str().unwrap(), "name": "Crew tasks","problem":first,"problem_revision":1}));
    wb.call(
        "problem.link",
        json!({"problem":second,"kind":"model","target":"crew-tasks"}),
    );
    for id in [first, second] {
        let targets = wb.call("problem.targets", json!({"problem":id,"kind":"model"}));
        assert!(
            targets["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|m| m["id"] == "crew-tasks" && m["linked"] == true)
        );
    }
    assert_eq!(started["built"], true);
    assert_eq!(started["warnings"], json!([]));
    assert_eq!(build["status"], "done", "{build}");
    assert_eq!(build["phase"], "Ready");
    let first_build = build.clone();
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
    let fill = wb.call(
        "workbench.fill",
        json!({"dataset":dataset["id"],"items":["task-0"],"top":2}),
    );
    let item = &fill["items"][0];
    assert_eq!(item["label"], "electrical job 0");
    assert_eq!(item["type"], "Task");
    let best = &item["options"][0];
    assert!(matches!(best["label"].as_str(), Some("Ada" | "Dario")));
    let copy = wb.call("workbench.fill_apply", json!({"dataset":dataset["id"],"item":"task-0","value":best["id"],"expected_revision":fill["revision"]}));
    let placed = &copy["dataset"]["patch"][0];
    assert_eq!(placed["item_label"], item["label"], "{placed}");
    assert_eq!(placed["value_label"], best["label"], "{placed}");
    assert_eq!(
        wb.call(
            "workbench.evaluate",
            json!({"dataset":copy["dataset"]["id"]})
        )["run"]["score"],
        "-7hard/0soft"
    );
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

    let view = wb.call("workbench.view", json!({"run":run["id"]}));
    assert_eq!(view["view"]["kind"], "assignments");
    let board = &view["view"]["boards"][0];
    assert_eq!(board["title"], "Task by Resource");
    let lanes = board["lanes"].as_array().unwrap();
    assert_eq!(
        lanes.iter().map(|l| &l["label"]).collect::<Vec<_>>(),
        ["Ada", "Bruno", "Carla"]
    );
    assert_eq!(
        lanes
            .iter()
            .map(|l| l["items"].as_array().unwrap().len())
            .sum::<usize>(),
        8
    );
    assert_eq!(board["unassigned"], json!([]));

    let preview = "workbench.optimizer_preview";
    let export = "workbench.export_optimizer";
    let kit = root.with_file_name("crew-kit");
    let mut args =
        json!({"run":run["id"],"path":kit,"expected_plan":run["plan_digest"],"include_data":true});
    assert_eq!(wb.refused(export, args.clone()), "stale");
    std::fs::write(root.join("internal.json"), "private").unwrap();
    args["review"] = wb.call(preview, json!({"run":run["id"]}))["review"].clone();
    let mut partial = args.clone();
    partial["review"]["files"] = json!([]);
    assert_eq!(wb.refused(export, partial), "stale");
    #[cfg(unix)]
    {
        let link = root.join("src/alias.rs");
        std::os::unix::fs::symlink(root.join("internal.json"), &link).unwrap();
        assert_eq!(wb.refused(export, args.clone()), "unsupported_source");
        std::fs::remove_file(link).unwrap();
    }
    assert!(!kit.exists());
    wb.call(export, args.clone());
    assert!(!kit.join("model/internal.json").exists());
    assert!(
        !std::fs::read_to_string(kit.join("Cargo.toml"))
            .unwrap()
            .contains(root.to_str().unwrap())
    );
    assert!(
        std::process::Command::new("cargo")
            .args(["tree", "--locked", "--offline", "--depth", "0"])
            .current_dir(&kit)
            .status()
            .unwrap()
            .success()
    );
    // A valid dependency tree alone does not prove the exported runtime has every module.
    assert!(
        std::process::Command::new("cargo")
            .args(["build", "--locked", "--offline", "--release"])
            .current_dir(&kit)
            .env("CARGO_TARGET_DIR", kit.join("target"))
            .status()
            .unwrap()
            .success()
    );
    // A change to the project shows on the model and a new registration rebuilds it.
    let lib = root.join("src/lib.rs");
    std::fs::write(&lib, std::fs::read_to_string(&lib).unwrap() + "\n").unwrap();
    assert_eq!(
        wb.call("workbench.model", json!({"model": "crew-tasks"}))["model"]["changed"],
        true
    );
    let db = rusqlite::Connection::open(wb.dir.join("service.db")).unwrap();
    args["path"] = json!(kit.with_file_name("changed"));
    assert_eq!(wb.refused(export, args.clone()), "stale");
    let engine = |record: &Value| -> PathBuf {
        db.query_row(
            "SELECT json_extract(config,'$.engine') FROM wb_runs WHERE id=?1",
            [record["id"].as_str().unwrap()],
            |row| row.get::<_, String>(0),
        )
        .unwrap()
        .into()
    };
    let original = engine(&run);
    let original_bytes = std::fs::read(&original).unwrap();
    let adapter = original.with_file_name("src").join("main.rs");
    let original_source = std::fs::read(&adapter).unwrap();
    let lock = original.with_file_name("Cargo.lock");
    let original_lock = std::fs::read(&lock).unwrap();
    let (rebuilt, build) =
        wb.register(json!({"path": root.to_str().unwrap(), "name":"Crew revised"}));
    assert_eq!(
        (rebuilt["built"].clone(), build["status"].clone()),
        (json!(true), json!("done"))
    );
    assert_eq!(
        wb.call("workbench.model", json!({"model": "crew-tasks"}))["model"]["changed"],
        false
    );

    let revised = wb.call("workbench.evaluate", json!({"dataset":dataset["id"]}));
    let current = engine(&revised["run"]);
    assert_ne!(first_build["source_version"], build["source_version"]);
    assert_ne!(first_build["build_digest"], build["build_digest"]);
    let versions = [&first_build, &build]
        .map(|b| json!({"model":"crew-tasks","profile":"Standard","build":b["build_digest"]}));
    let comparison = wb.call("workbench.experiment_create",json!({"datasets":[dataset["id"]],"versions":versions,"budget_cpu_s":60,"budget_wall_s":90,"overrides":{"solve":{"seconds":2}}}));
    let deadline = Instant::now() + Duration::from_secs(90);
    let report = loop {
        let response = wb.call(
            "workbench.experiment",
            json!({"experiment":comparison["experiment"]["id"]}),
        );
        let report = &response["experiment"];
        assert_eq!(report["judge_errors"], json!([]), "{report}");
        if report["done"] == true {
            break report.clone();
        }
        assert!(Instant::now() < deadline, "{report}");
        std::thread::sleep(Duration::from_millis(200));
    };
    assert_eq!(report["cells"].as_array().unwrap().len(), 2);
    for (i, pin) in versions.iter().enumerate() {
        let cell = &report["cells"][i];
        assert_eq!(cell["version"]["build"], pin["build"]);
        assert_eq!(cell["finished"], 1, "{report}");
        assert_eq!(cell["samples"].as_array().unwrap().len(), 1);
        assert_eq!(report["ranking"][i]["runs"], 1);
        let (actual,judge):(String,String) = db.query_row("SELECT json_extract(config,'$.build_digest'),json_extract(judge_config,'$.expected_build') FROM wb_runs WHERE id=?1",[cell["best"]["run_id"].as_str().unwrap()],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
        assert_eq!(pin["build"], actual);
        assert_eq!(build["build_digest"], judge);
    }
    for (record, path) in [(&first_build, &original), (&build, &current)] {
        use sha2::{Digest, Sha256};
        let digest = Sha256::digest(std::fs::read(path).unwrap());
        let saved = wb.call("workbench.model_build", json!({"build":record["id"]}));
        assert_eq!(saved["build"]["build_digest"], format!("{digest:x}"));
        assert_eq!(saved["build"]["source_version"], record["source_version"]);
    }
    assert_eq!(wb.refused(export, args), "stale");
    assert_eq!(engine(&run), original);
    assert_ne!(
        original, current,
        "rebuilding replaced a saved run's engine"
    );
    assert!(std::fs::read(&original).unwrap() == original_bytes);
    assert_eq!(std::fs::read(adapter).unwrap(), original_source);
    assert_eq!(std::fs::read(lock).unwrap(), original_lock);
    assert_ne!(
        std::fs::read(current.with_file_name("src").join("main.rs")).unwrap(),
        original_source
    );
    for (exe, name) in [(original, "Crew tasks"), (current, "Crew revised")] {
        use std::io::Write;
        let mut child = std::process::Command::new(exe)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(
            child.stdin.take().unwrap(),
            "{}",
            json!({"command":"describe","model":"crew-tasks"})
        )
        .unwrap();
        let reply = child.wait_with_output().unwrap();
        assert!(reply.status.success());
        assert_eq!(
            serde_json::from_slice::<Value>(&reply.stdout).unwrap()["name"],
            name
        );
    }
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
fn declared_semantics_redraw_a_saved_run_as_routes_and_a_timeline() {
    let mut wb = bench("semantics");
    let root = wb.project("delivery-rounds");
    let app = root.join("solverforge.app.toml");
    let declared = std::fs::read_to_string(&app).unwrap();
    let bare = &declared[..declared.find("[semantics").unwrap()];
    std::fs::write(&app, bare).unwrap();

    // Without semantics the model is a board.
    let (_, build) = wb.register(json!({"path": root.to_str().unwrap()}));
    assert_eq!(build["status"], "done", "{build}");
    let dataset = wb.call(
        "workbench.dataset_create",
        json!({"model": "delivery-rounds", "demo": "SMALL"}),
    )["dataset"]
        .clone();
    let run = wb.solve(&dataset);
    assert_eq!(run["status"], "completed", "{run}");
    let board = wb.call("workbench.view", json!({"run": run["id"]}));
    assert_eq!(board["view"]["kind"], "assignments", "{board}");

    // Declaring places redraws the same run on a map; nothing is solved again.
    std::fs::write(&app, &declared).unwrap();
    let (_, build) = wb.register(json!({"path": root.to_str().unwrap()}));
    assert_eq!(build["status"], "done", "{build}");
    let model = wb.call("workbench.model", json!({"model": "delivery-rounds"}))["model"].clone();
    assert_eq!(model["view"], "routes", "{model}");
    let after = wb.call("workbench.run", json!({"run": run["id"]}))["run"].clone();
    assert_eq!(
        (&after["score"], &after["plan_digest"]),
        (&run["score"], &run["plan_digest"])
    );
    let map = wb.call("workbench.view", json!({"run": run["id"]}));
    assert_ne!(map["revision"], board["revision"]);
    let view = &map["view"];
    assert_eq!(view["kind"], "routes", "{map}");
    let vans = view["vehicles"].as_array().unwrap();
    assert_eq!(
        vans.iter().map(|v| &v["label"]).collect::<Vec<_>>(),
        ["Van 1", "Van 2", "Van 3"]
    );
    for van in vans {
        assert_eq!(van["start"]["label"], "Start");
        assert_eq!(
            (van["start"]["lat"].as_f64(), van["end"]["lon"].as_f64()),
            (Some(45.062), Some(7.678))
        );
    }
    let stops: usize = vans
        .iter()
        .map(|v| v["stops"].as_array().unwrap().len())
        .sum();
    assert_eq!(stops, 10);
    // Arrivals are the model's cascading shadow, refreshed on the drawn plan.
    assert!(
        vans.iter()
            .flat_map(|v| v["stops"].as_array().unwrap())
            .all(|s| s["arrival"]
                .as_str()
                .is_some_and(|a| a.starts_with("Day 1 0"))),
        "{view}"
    );
    // A stop is late exactly when the model's late constraint names it.
    let analysed = wb.call(
        "workbench.run",
        json!({"run": run["id"], "max_matches": 50}),
    );
    let late_matches = analysed["run"]["analysis"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "late_visit")
        .map_or(0, |c| c["match_count"].as_u64().unwrap());
    let late_stops = vans
        .iter()
        .flat_map(|v| v["stops"].as_array().unwrap())
        .filter(|s| s["late"] == true)
        .count() as u64;
    assert!(
        late_matches >= 7,
        "ten stops on three vans keep at most three promises: {analysed}"
    );
    assert_eq!(late_stops, late_matches, "{analysed}");
    // Places with times draw the same plan as a timeline, one lane per van.
    let lanes = view["timeline"]["model"]["lanes"].as_array().unwrap();
    assert_eq!(
        lanes.iter().map(|l| &l["label"]).collect::<Vec<_>>(),
        ["Van 1", "Van 2", "Van 3"]
    );
    let amber = lanes
        .iter()
        .flat_map(|l| l["items"].as_array().unwrap())
        .filter(|i| i["tone"] == "amber")
        .count() as u64;
    assert_eq!(amber, late_matches);

    // A model with times and no places is a timeline, one lane per press.
    let root = wb.project("press-line");
    let (_, build) = wb.register(json!({"path": root.to_str().unwrap()}));
    assert_eq!(build["status"], "done", "{build}");
    let dataset = wb.call(
        "workbench.dataset_create",
        json!({"model": "press-line", "demo": "SMALL"}),
    )["dataset"]
        .clone();
    let run = wb.solve(&dataset);
    let drawn = wb.call("workbench.view", json!({"run": run["id"]}));
    let view = &drawn["view"];
    assert_eq!(view["kind"], "timeline", "{drawn}");
    let lanes = view["model"]["lanes"].as_array().unwrap();
    assert_eq!(
        lanes.iter().map(|l| &l["label"]).collect::<Vec<_>>(),
        ["Press 1", "Press 2", "Press 3"]
    );
    let mut starts: Vec<i64> = lanes
        .iter()
        .flat_map(|l| l["items"].as_array().unwrap())
        .map(|i| i["startMinute"].as_i64().unwrap())
        .collect();
    starts.sort_unstable();
    // Batch n begins at 06:00 + 45 n minutes on the plan's first day.
    assert_eq!(starts, (0..10).map(|n| 360 + 45 * n).collect::<Vec<_>>());
}

#[test]
#[ignore = "builds a custom engine with cargo; make acceptance runs it"]
fn a_scalar_model_with_times_draws_one_lane_per_value() {
    let mut wb = bench("scalar-timeline");
    let root = wb.project("crew-tasks");
    let edit = |path: &str, from: &str, to: &str| {
        let path = root.join(path);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "{from}");
        std::fs::write(&path, text.replacen(from, to, 1)).unwrap();
    };
    edit(
        "src/domain/task.rs",
        "    pub hours: i64,\n",
        "    pub hours: i64,\n    /// Start and end, in minutes from the start of the day.\n    pub start: i64,\n    pub end: i64,\n",
    );
    edit(
        "src/domain/task.rs",
        "            hours: 1,\n",
        "            hours: 1,\n            start: 0,\n            end: 60,\n",
    );
    edit(
        "src/data/data_seed.rs",
        "                hours: 1 + (idx as i64 * 5) % 4,\n",
        "                hours: 1 + (idx as i64 * 5) % 4,\n                start: 7 * 60 + idx as i64 * 30,\n                end: 7 * 60 + idx as i64 * 30 + (1 + (idx as i64 * 5) % 4) * 60,\n",
    );
    let app = root.join("solverforge.app.toml");
    let text = std::fs::read_to_string(&app).unwrap();
    std::fs::write(
        &app,
        text + "\n[semantics.tasks.time]\nstart = \"start\"\nend = \"end\"\nunit = \"minutes\"\n",
    )
    .unwrap();
    let (_, build) = wb.register(json!({"path": root.to_str().unwrap()}));
    assert_eq!(build["status"], "done", "{build}");
    let dataset = wb.call(
        "workbench.dataset_create",
        json!({"model": "crew-tasks", "demo": "SMALL"}),
    )["dataset"]
        .clone();
    // The unsolved plan: every task is open, every crew member has a lane.
    let drawn = wb.call("workbench.view", json!({"dataset": dataset["id"]}));
    let view = &drawn["view"];
    assert_eq!(view["kind"], "timeline", "{drawn}");
    let lanes = view["model"]["lanes"].as_array().unwrap();
    assert_eq!(lanes[0]["id"], "unplanned");
    let open = lanes[0]["items"].as_array().unwrap();
    assert_eq!(open[0]["startMinute"], 420);
    assert_eq!(open[0]["endMinute"], 480);
    assert!(
        lanes[1..]
            .iter()
            .all(|l| l["items"].as_array().unwrap().is_empty())
    );
    let run = wb.solve(&dataset);
    let solved = wb.call("workbench.view", json!({"run": run["id"]}));
    let lanes = solved["view"]["model"]["lanes"].as_array().unwrap();
    let held: usize = lanes
        .iter()
        .filter(|l| l["id"] != "unplanned")
        .map(|l| l["items"].as_array().unwrap().len())
        .sum();
    assert_eq!(held, open.len(), "{solved}");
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
    let mut source = dataset["id"].clone();
    for (visit, position) in [("visit-0", "route-1@0"), ("visit-1", "route-1@1")] {
        let fill = wb.call(
            "workbench.fill",
            json!({"dataset":source,"items":[visit],"top":20}),
        );
        let item = &fill["items"][0];
        if visit == "visit-0" {
            assert_eq!(item["label"], "Via Roma 1");
            assert_eq!(item["options"][0]["label"], "Van 1, first");
            assert_eq!(
                item["options"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|o| &o["id"])
                    .collect::<Vec<_>>(),
                ["route-0@0", "route-1@0", "route-2@0"]
            );
        }
        source = wb.call("workbench.fill_apply", json!({"dataset":source,"item":visit,"value":position,"expected_revision":fill["revision"]}))["dataset"]["id"].clone();
    }
    let after = wb.call(
        "workbench.dataset",
        json!({"dataset":source,"include_plan":true}),
    );
    assert_eq!(
        after["dataset"]["plan"]["routes"][1]["visits"],
        json!([0, 1])
    );
    let moved = wb.call(
        "workbench.fill",
        json!({"dataset":source,"items":["visit-0"],"top":20}),
    );
    let positions = moved["items"][0]["options"].as_array().unwrap();
    for (id, expected) in [
        ("route-1@0", true),
        ("route-1@1", true),
        ("route-1@2", false),
    ] {
        assert_eq!(positions.iter().any(|o| o["id"] == id), expected);
    }
    let run = wb.solve(&dataset);
    assert_eq!(run["status"], "completed", "{run}");
    // Ten visits on three vans of capacity 4, 5 and 6: the even split 4/3/3 costs 34.
    assert_eq!(run["score"], "0hard/-34soft");
    let view = wb.call("workbench.view", json!({"run":run["id"]}));
    let lanes = view["view"]["boards"][0]["lanes"].as_array().unwrap();
    assert_eq!(
        lanes.iter().map(|l| &l["label"]).collect::<Vec<_>>(),
        ["Van 1", "Van 2", "Van 3"]
    );
    let mut counts = lanes
        .iter()
        .map(|l| l["items"].as_array().unwrap().len())
        .collect::<Vec<_>>();
    counts.sort_unstable();
    assert_eq!(counts, [3, 3, 4]);

    // Removing only the engine leaves both source and finished evidence readable.
    let built = wb.dir.join("custom").join("route-visits");
    assert!(built.is_dir());
    let impact = wb.call(
        "workbench.impact",
        json!({"kind":"model","id":"route-visits"}),
    );
    wb.call("workbench.model_remove", json!({"model":"route-visits","confirmed":true,"keep_data":true,"impact_token":impact["impact_token"]}));
    assert!(!built.exists());
    assert_eq!(
        wb.call(
            "workbench.model",
            json!({"model":"route-visits","include_versions":true})
        )["model"]["version_choices"],
        json!([])
    );
    assert_eq!(
        wb.call(
            "workbench.dataset",
            json!({"dataset":source,"include_plan":true})
        )["dataset"]["plan"],
        after["dataset"]["plan"]
    );
    assert_eq!(
        wb.call("workbench.run", json!({"run":run["id"]}))["run"]["score"],
        run["score"]
    );
    assert_eq!(
        wb.refused(
            "workbench.model_remove",
            json!({"model":"route-visits","confirmed":true,"impact_token":impact["impact_token"]})
        ),
        "stale"
    );
    let (_, rebuilt) = wb.register(json!({"path": root.to_str().unwrap()}));
    assert_eq!(rebuilt["status"], "done", "{rebuilt}");
    assert!(built.is_dir());
    // Permanent removal still drops the model and its data but not the project.
    assert_eq!(
        wb.refused(
            "workbench.model_remove",
            json!({"model": "toy", "confirmed":true})
        ),
        "stock_model"
    );
    assert_eq!(
        wb.refused("workbench.model_remove", json!({"model":"route-visits"})),
        "confirm_required"
    );
    wb.call(
        "workbench.model_remove",
        json!({"model": "route-visits", "confirmed":true}),
    );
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
    assert_eq!(build.get("build_digest"), Some(&Value::Null));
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
fn review_is_bound_to_the_resolved_project_and_its_sources() {
    let mut wb = bench("review");
    let one = wb.project("crew-tasks").canonicalize().unwrap();
    let two = wb.project("route-visits");
    let review = wb.call(
        "workbench.model_preview",
        json!({"path":one.join("src/..")}),
    )["review"]
        .clone();
    assert_eq!(review["path"], json!(one));
    assert_eq!(
        wb.refused(
            "workbench.model_register",
            json!({"path":two,"review":review})
        ),
        "project_changed"
    );
    let plan = one.join("src/domain/plan.rs");
    let mut text = std::fs::read_to_string(&plan).unwrap();
    text.push('\n');
    std::fs::write(plan, text).unwrap();
    assert_eq!(
        wb.refused(
            "workbench.model_register",
            json!({"path":one,"review":review})
        ),
        "project_changed"
    );
    assert_eq!(
        wb.call("workbench.model_build", json!({}))["builds"],
        json!([])
    );
}

#[test]
fn pending_registration_cannot_be_reused_by_another_project() {
    let mut wb = bench("distinct");
    let one = wb.project("crew-tasks").canonicalize().unwrap();
    let two = wb.project("route-visits");
    let db = rusqlite::Connection::open(wb.dir.join("service.db")).unwrap();
    db.execute(
        "INSERT INTO wb_builds(id,model,name,path,status,phase,created_at)
        VALUES ('first','crew','Crew',?1,'building','Compiling','1')",
        [one.to_str().unwrap()],
    )
    .unwrap();
    let same = wb.call(
        "workbench.model_register",
        json!({"path":one.join("src/.."),"model":"crew"}),
    );
    assert_eq!(same["build"]["id"], "first");
    assert_eq!(
        wb.refused(
            "workbench.model_register",
            json!({"path":two,"model":"crew"})
        ),
        "id_taken"
    );
}

#[test]
fn a_project_is_refused_before_any_build() {
    let mut wb = bench("refused");
    let root = wb.project("crew-tasks");
    let cargo = root.join("Cargo.toml");
    let text = std::fs::read_to_string(&cargo)
        .unwrap()
        .replace("version = \"0.32.2\"", "version = \"0.26.1\"");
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
