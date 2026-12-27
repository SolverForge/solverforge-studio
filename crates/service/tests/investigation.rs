//! Investigation lifecycle: inspect, preview, apply, discard, stale writes,
//! expiry and artifact integrity. The worker is the real studio-check
//! process; these tests exercise the same path the desktop uses.

#[path = "investigation/receipts.rs"]
mod receipts;

use studio_project::id::ProjectId;
use studio_service::dispatch::{Command, Service};

const LP: &[u8] = include_bytes!("../../../samples/van-loading/load.lp");
#[path = "support/worker.rs"]
mod worker;

struct Fixture {
    dir: std::path::PathBuf,
    service: Service,
    project: ProjectId,
    revision: String,
    active: String,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

fn fixture(name: &str) -> Fixture {
    // SAFETY: single-threaded test setup; the variable is only read by the
    // service's worker lookup.
    unsafe { std::env::set_var("STUDIO_DISPATCH_WORKER", worker::dispatch()) };
    let dir = std::env::temp_dir().join(format!(
        "studio-investigation-{name}-{}",
        std::process::id()
    ));
    std::fs::remove_dir_all(&dir).ok();
    let mut service = Service::open(&dir).unwrap();
    let made = service.dispatch(&cmd(
        "mk",
        "project.create",
        None,
        serde_json::json!({
            "name": name, "data_dir": dir.join("p")
        }),
    ));
    assert_eq!(made["ok"], true, "{made}");
    let opened = service.dispatch(&cmd(
        "op",
        "project.open",
        None,
        serde_json::json!({
            "path": dir.join("src"), "files": {"load.lp": String::from_utf8_lossy(LP), "load.lp.mapping.json":include_str!("../../../samples/van-loading/load.lp.mapping.json")}
        }),
    ));
    assert_eq!(opened["ok"], true, "{opened}");
    let project = ProjectId(opened["project"]["id"].as_str().unwrap().into());
    let revision = studio_project::RevisionId(opened["revision"]["id"].as_str().unwrap().into());
    let mut f = Fixture {
        dir: dir.clone(),
        service,
        project,
        revision: revision.0.clone(),
        active: String::new(),
    };
    let inspected = f.call("insp", "check.inspect", serde_json::json!({}));
    assert_eq!(inspected["ok"], true, "{inspected}");
    f.active = inspected["active"].as_str().unwrap().into();
    f
}

fn cmd(id: &str, op: &str, project: Option<ProjectId>, args: serde_json::Value) -> Command {
    Command {
        v: 1,
        id: id.into(),
        project,
        expected_revision: None,
        op: op.into(),
        args,
        actor: "ui".into(),
    }
}

impl Fixture {
    fn with_revision(&self, mut c: Command) -> Command {
        c.project = Some(self.project.clone());
        c.expected_revision = Some(studio_project::RevisionId(self.revision.clone()));
        c
    }
    fn call(&mut self, id: &str, op: &str, args: serde_json::Value) -> serde_json::Value {
        self.service
            .dispatch(&self.with_revision(cmd(id, op, None, args)))
    }
    fn preview(&mut self, id: &str, pins: serde_json::Value) -> serde_json::Value {
        self.call(
            id,
            "check.preview",
            serde_json::json!({
                "parent": self.active,
                "item": "C-101",
                "destination": "van-2",
                "pins": pins
            }),
        )
    }
}

fn code(out: &serde_json::Value) -> &str {
    out["code"].as_str().unwrap_or("ok")
}

#[test]
fn imported_dispatch_plan_is_rechecked_and_never_replaces_the_active_plan() {
    use serde_json::json;
    let mut f = fixture("dispatch-import");
    let file = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("dispatch-{}.json", std::process::id()));
    let args = json!({"path":file});
    std::fs::write(
        &file,
        json!({"assignments":[{"id":"C-100","value":"van-3"},{"id":"C-101","value":"van-2"}]})
            .to_string(),
    )
    .unwrap();
    let legacy = f.call("legacy", "check.import", json!({"path":file,"pinned":true}));
    assert_eq!(code(&legacy), "invalid_plan");
    let mut request: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    request["pins"] = json!({"C-101":"van-3"});
    std::fs::write(&file, request.to_string()).unwrap();
    assert_eq!(
        code(&f.call("conflict", "check.import", args.clone())),
        "invalid_plan"
    );
    request["pins"] = json!({"C-101":"van-2"});
    std::fs::write(&file, request.to_string()).unwrap();
    let good = f.call("fresh", "check.import", args.clone());
    assert_eq!(
        good["imported"]["candidate"]["pins"], request["pins"],
        "{good}"
    );
    assert_eq!(good["ok"], true, "{good}");
    let check = &good["imported"];
    assert_eq!(check["objective"], 6.);
    assert_eq!(
        check["report"]["capacity_check"]["resources"][1]["load"],
        100
    );
    for field in ["domain_feasibility", "original_feasibility"] {
        assert_eq!(check["report"][field], "pass");
    }
    std::fs::write(
        &file,
        json!({"assignments":[{"id":"C-100","value":"van-3"},{"id":"C-101","value":"van-3"}]})
            .to_string(),
    )
    .unwrap();
    assert_eq!(f.call("fresh", "check.import", args.clone()), good);
    let bad = f.call("over", "check.import", args.clone());
    assert_eq!(code(&bad), "invalid_plan", "{bad}");
    assert!(bad["error"].as_str().unwrap().contains("\"quantity\":101"));
    std::fs::write(&file, "{}").unwrap();
    assert_eq!(code(&f.call("empty", "check.import", args)), "invalid_plan");
    std::fs::remove_file(file).unwrap();
    f.service = Service::open(&f.dir).unwrap();
    let current = f.call("read", "check.current", json!({}));
    assert_eq!(current["active"], f.active);
    assert_eq!(current["imported"], *check);
}

#[test]
fn glpk_indices_bind_the_solution_to_named_columns_and_direction() {
    use serde_json::json;
    let mut f = fixture("glpk");
    let op = "formulation.review";
    let index = "p mip min 4 4 8\nn j 1 a3\nn j 2 b3\nn j 3 b2\nn j 4 a2\ne o f\n";
    let sol = "s mip 4 4 o 6\ni 1 1\ni 2 1\ni 3 1\ni 4 1\nj 1 1\nj 2 0\nj 3 1\nj 4 0\ne o f\n";
    for (i, (map, values, code)) in [
        (index.to_string(), sol.to_string(), None),
        (
            index.replace("min", "max"),
            sol.to_string(),
            Some("incompatible_sense"),
        ),
        (
            index.replace("4 a2", "1 a2"),
            sol.to_string(),
            Some("invalid_solution"),
        ),
        (
            index.to_string(),
            sol.replace("j 2 0", "j 1 0"),
            Some("invalid_solution"),
        ),
        (
            index.to_string(),
            sol.replace("j 4 0\n", ""),
            Some("invalid_solution"),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let files =
            json!({"load.lp":String::from_utf8_lossy(LP),"load.lp.sol":values,"load.lp.glp":map});
        let receipt = f.service.dispatch(&cmd(
            &format!("open-{i}"),
            "project.open",
            None,
            json!({"path":f.dir.join("src"),"files":files}),
        ));
        f.revision = receipt["revision"]["id"].as_str().unwrap().into();
        let info = f.call(
            &format!("inspect-{i}"),
            op,
            json!({"file":"load.lp","mode":"inspect"}),
        );
        let mut args =
            json!({"file":"load.lp","mode":"solution","solution_digest":info["solution_digest"]});
        assert_eq!(
            f.call(&format!("stale-{i}"), op, args.clone())["code"],
            "stale_preview"
        );
        args["index_digest"] = info["index_digest"].clone();
        if code == Some("incompatible_sense") {
            assert!(info["index_error"].is_string());
            for mode in ["original", "relaxation"] {
                let blocked = f.call(mode, op, json!({"file":"load.lp","mode":mode}));
                assert_eq!(blocked["code"], "incompatible_sense");
            }
        }
        let result = f.call(&format!("check-{i}"), op, args);
        if let Some(code) = code {
            assert_eq!(result["code"], code, "{result}");
        } else {
            assert_eq!(result["report"]["status"], "feasible", "{result}");
            assert_eq!(result["report"]["values"], json!([0., 1., 1., 0.]));
        }
    }
}

#[test]
fn values_only_solutions_recount_the_objective_and_require_a_complete_vector() {
    use serde_json::json;
    let mut f = fixture("values-only");
    let values = "b3 0\na3 1\nb2 1\na2 0";
    for (i, header) in [
        "",
        "# Columns 4\n",
        "# Primal solution values\nFeasible\nObjective 6\n# Columns 4\n",
    ]
    .iter()
    .enumerate()
    {
        let receipt = f.service.dispatch(&cmd(&format!("open-{i}"),"project.open",None,json!({"path":f.dir.join("src"),"files":{"load.lp":String::from_utf8_lossy(LP),"load.lp.sol":format!("{header}{values}\n")}})));
        f.revision = receipt["revision"]["id"].as_str().unwrap().into();
        let inspected = f.call(
            &format!("inspect-{i}"),
            "formulation.review",
            json!({"file":"load.lp","mode":"inspect"}),
        );
        let checked = f.call(&format!("check-{i}"), "formulation.review", json!({"file":"load.lp","mode":"solution","solution_digest":inspected["solution_digest"]}));
        assert_eq!(checked["report"]["status"], "feasible", "{checked}");
        assert_eq!(checked["report"]["objective"], 6.);
        assert_eq!(checked["report"]["claimed"].is_null(), i < 2);
    }
}

#[test]
fn saved_solution_checks_named_columns_and_ignores_reported_feasibility() {
    use serde_json::json;
    let mut f = fixture("saved-solution");
    let op = "formulation.review";
    let mut previous = json!(null);
    for (i, (values, status)) in [
        ("b3 0\na3 1\nb2 1\na2 0", "feasible"),
        ("b3 0\na3 0\nb2 1\na2 1", "objective_mismatch"),
        ("b3 1\na3 1\nb2 0\na2 0", "infeasible"),
        ("b3 0\na3 1\nb2 1\nb2 0", "invalid_solution"),
        ("b3 0\na3 1\nb2 NaN\na2 0", "invalid_solution"),
        ("b3 0\na3 1\nb2 1", "invalid_solution"),
    ]
    .into_iter()
    .enumerate()
    {
        let sol = format!(
            "Model status\nOptimal\n\n# Primal solution values\nFeasible\nObjective 6\n# Columns 4\n{values}\n# Rows 4\n"
        );
        let receipt = f.service.dispatch(&cmd(&format!("open-{i}"),"project.open",None,json!({"path":f.dir.join("src"),"files":{"load.lp":String::from_utf8_lossy(LP),"load.lp.sol":sol}})));
        f.revision = receipt["revision"]["id"].as_str().unwrap().into();
        let inspected = f.call(
            &format!("inspect-{i}"),
            op,
            json!({"file":"load.lp","mode":"inspect"}),
        );
        let check = |digest: &serde_json::Value| json!({"file":"load.lp","mode":"solution","solution_digest":digest});
        assert_eq!(
            f.call(&format!("old-{i}"), op, check(&previous))["ok"],
            false
        );
        previous = inspected["solution_digest"].clone();
        let result = f.call(&format!("check-{i}"), op, check(&previous));
        if status == "invalid_solution" {
            assert_eq!(result["code"], status, "{result}");
        } else {
            assert_eq!(result["report"]["status"], status, "{result}");
            assert_eq!(result["checked_solution"], true);
        }
    }
}

#[test]
fn export_evidence_tracks_input_drift_independently_of_assignment_replay() {
    use serde_json::json;
    let mut f = fixture("export-evidence");
    let source = f.call(
        "digest",
        "formulation.source",
        json!({"file":"load.lp","line":1}),
    );
    let mut export = json!({"schema":"studio-export/1","source_sha256":source["digest"],
        "generator":"fixture","arguments":["two words",""],"environment":"test","working_directory":".",
        "inputs":[{"name":"input.lp","sha256":source["digest"]},{"name":"external.csv","sha256":"a".repeat(64)}]});
    let open = |f: &mut Fixture, id: &str, decl: &serde_json::Value, input: &str| {
        let receipt = f.service.dispatch(&cmd(id,"project.open",None,json!({"path":f.dir.join("src"),"files":{"load.lp":String::from_utf8_lossy(LP),"load.lp.export.json":decl.to_string(),"input.lp":input}})));
        f.revision = receipt["revision"]["id"].as_str().unwrap().into();
    };
    open(&mut f, "declare", &export, std::str::from_utf8(LP).unwrap());
    let r = f.call(
        "run",
        "formulation.review",
        json!({"file":"load.lp","mode":"check","values":[0,0,1,1]}),
    );
    assert_eq!(r["export"]["arguments"], export["arguments"]);
    assert_eq!(r["export"]["inputs"][0]["status"], "matches");
    assert_eq!(r["export"]["inputs"][1]["status"], "not_captured");
    let mut page =
        json!({"file":"load.lp","line":4,"digest":r["digest"],"input":r["export"]["inputs"][0]});
    let read = f.call("input", "formulation.source", page.clone());
    assert_eq!(read["source_page"]["name"], "input.lp", "{read}");
    assert_eq!(
        read["source_page"]["lines"][3]["text"],
        std::str::from_utf8(LP).unwrap().lines().nth(3).unwrap()
    );
    page["input"]["name"] = json!("load.lp");
    assert_eq!(
        f.call("undeclared", "formulation.source", page.clone())["code"],
        "stale_preview"
    );
    page["input"]["name"] = json!("input.lp");
    let saved = json!({"file":"load.lp","artifact":r["artifact"]});
    assert_eq!(
        f.call("save", "formulation.capture", json!(saved))["ok"],
        true
    );
    open(&mut f, "drift", &export, "changed");
    assert_eq!(
        f.call("old-input", "formulation.source", page)["code"],
        "stale_preview"
    );
    let replay = f.call("repeat", "formulation.replay", saved);
    assert_eq!(replay["replay"]["reproduced"], true, "{replay}");
    assert_eq!(replay["replay"]["export_changed"], true);
    assert_eq!(replay["export"]["inputs"][0]["status"], "differs");
    export["source_sha256"] = json!("stale");
    open(&mut f, "stale-export", &export, "changed");
    let stale = f.call(
        "solve",
        "formulation.review",
        json!({"file":"load.lp","mode":"original"}),
    );
    assert!(stale["export_error"].is_string() && stale["export"].is_null());
    assert_eq!(stale["report"]["objective"], 6.);
}

#[test]
fn reopening_restores_the_last_result_only_for_the_exact_revision_and_file() {
    use serde_json::json;
    let mut f = fixture("restore-result");
    let current =
        |f: &mut Fixture| f.call("same", "formulation.current", json!({"file":"load.lp"}));
    assert_eq!(current(&mut f)["restored"], false);
    let solved = f.call(
        "same",
        "formulation.review",
        json!({"file":"load.lp","mode":"original"}),
    );
    assert_eq!(solved["report"]["status"], "optimal");
    f.call(
        "inspect-again",
        "formulation.review",
        json!({"file":"load.lp","mode":"inspect"}),
    );
    f.service = Service::open(&f.dir).unwrap();
    let restored = current(&mut f);
    assert_eq!(restored["restored"], true, "{restored}");
    assert_eq!(restored["artifact"], solved["artifact"]);
    assert_eq!(restored["report"], solved["report"]);
    let next = f.call(
        "next",
        "formulation.review",
        json!({"file":"load.lp","mode":"relaxation"}),
    );
    assert_eq!(current(&mut f)["artifact"], next["artifact"]);
    let history = f.call("history", "workbench.runs", json!({}));
    assert_eq!(history["executions"].as_array().unwrap().len(), 2);
    let first = &history["executions"][1];
    assert_eq!(first["kind"], "original");
    assert_eq!(first["artifact"], solved["artifact"]);
    assert!(first.get("dataset").is_none());
    assert_eq!(first["version"], 1);
    // A directory is not a Problem.
    assert!(first["problem"].is_null(), "{first}");
    let stored = f.call("stored", "workbench.run", json!({"run":first["id"]}));
    assert_eq!(stored["execution"]["result"]["report"], solved["report"]);
    assert!(stored["execution"]["checked"].is_null());
    let opened = f.service.dispatch(&cmd("new", "project.open", None,
        json!({"path":f.dir.join("src"),"files":{"load.lp":String::from_utf8_lossy(LP),"other.lp":String::from_utf8_lossy(LP)}})));
    f.revision = opened["revision"]["id"].as_str().unwrap().into();
    assert_eq!(current(&mut f)["restored"], false);
    let other = f.call(
        "other",
        "formulation.review",
        json!({"file":"other.lp","mode":"original"}),
    );
    assert_eq!(other["ok"], true);
    assert_eq!(current(&mut f)["restored"], false);
}

#[test]
fn source_pages_read_verified_snapshot_lines_without_reusing_a_receipt() {
    use serde_json::json;
    let mut f = fixture("source-pages");
    let op = "formulation.source";
    let first = f.call("page", op, json!({"file":"load.lp","line":4}));
    assert_eq!(
        first["source_page"]["lines"][3]["text"], " dispatch100: a2 + a3 = 1",
        "{first}"
    );
    assert_eq!(first["revision"], f.revision);
    let next = f.call(
        "page",
        op,
        json!({"file":"load.lp","line":5,"digest":first["digest"]}),
    );
    assert_eq!(next["source_page"]["target"], 5);
    assert_eq!(
        f.call(
            "page",
            op,
            json!({"file":"load.lp","line":1,"digest":"changed"})
        )["code"],
        "stale_preview"
    );
    let raw = format!(
        "{}{}é\r\nEnd\r\n",
        "* comment\r\n".repeat(100),
        "x".repeat(2047)
    );
    let opened = f.service.dispatch(&cmd(
        "new-source",
        "project.open",
        None,
        json!({"path":f.dir.join("src"),"files":{"model.MPS":raw}}),
    ));
    assert_eq!(
        f.call("page", op, json!({"file":"load.lp","line":4}))["code"],
        "stale_preview"
    );
    f.revision = opened["revision"]["id"].as_str().unwrap().into();
    let page = f.call("page", op, json!({"file":"model.MPS","line":101}));
    assert_eq!(page["source_page"]["first"], 101);
    assert_eq!(page["source_page"]["total"], 102);
    assert_eq!(
        page["source_page"]["lines"],
        json!([{"text":"x".repeat(2047),"truncated":true},{"text":"End","truncated":false}])
    );
    let rest = f.call("page", op, json!({"file":"model.MPS","line":101,"part":1}));
    assert_eq!(
        rest["source_page"]["lines"][0],
        json!({"text":"é","truncated":false})
    );
    for line in [0, 103] {
        assert_eq!(
            f.call("page", op, json!({"file":"model.MPS","line":line}))["code"],
            "invalid_argument"
        );
    }
}

#[test]
fn inspect_parent_dossier_and_restricted_repairs() {
    let mut f = fixture("dossier");
    let current = f.call("cur", "check.current", serde_json::json!({}));
    let parent = &current["dossier"]["parent"];
    // The counterexample: both crates forced onto Van 3, 101 > 100.
    assert_eq!(
        parent["report"]["capacity_check"]["resources"][1]["load"],
        101
    );
    assert_eq!(parent["report"]["domain_feasibility"], "fail");
    assert_eq!(parent["report"]["original_feasibility"], "fail");

    // Restricted repairs against the real solvers, with and without the pin.
    assert_eq!(
        current["dossier"]["repairs"]["C-101"]["restricted_bound"],
        6.
    );
    assert_eq!(
        current["dossier"]["repairs"]["C-100"]["restricted_bound"],
        9.
    );
    assert_eq!(
        current["dossier"]["repairs"]["C-101"]["check"]["mapping"]["decisions"][0]["decoded"],
        "van-3"
    );
    assert_eq!(current["dossier"]["highs"], "1.12.0");
}

#[test]
fn preview_apply_then_stale_writes_are_refused() {
    let mut f = fixture("check.apply");
    let p = f.preview("pv", serde_json::json!(["C-100"]));
    assert_eq!(p["ok"], true, "{p}");
    assert_eq!(p["diff"]["plan"]["objective"], 6.);
    assert_eq!(
        p["diff"]["plan"]["report"]["capacity_check"]["resources"][0]["load"],
        99
    );
    let changes = &p["diff"]["changes"];
    assert_eq!(
        changes["columns"],
        serde_json::json!([
            {"symbol":"b2","before":0.0,"after":1.0},
            {"symbol":"b3","before":1.0,"after":0.0}
        ])
    );
    assert_eq!(
        changes["rows"],
        serde_json::json!([
            {"id":"van2","index":2,"line":6,"before":0.0,"after":1.0},
            {"id":"van3","index":3,"line":7,"before":2.0,"after":1.0}
        ])
    );

    // A digest from somewhere else cannot confirm this preview.
    let wrong = f.service.dispatch(&f.with_revision(cmd(
        "w",
        "check.apply",
        None,
        serde_json::json!({"preview": p["preview"], "digest": "deadbeef"}),
    )));
    assert_eq!(code(&wrong), "stale_preview");

    // A parent that is no longer active cannot open a new preview.
    let stale_parent = f.service.dispatch(&f.with_revision(cmd(
        "sp",
        "check.preview",
        None,
        serde_json::json!({"parent": "old", "item": "C-101", "destination": "van-2", "pins": ["C-100"]}),
    )));
    assert_eq!(code(&stale_parent), "stale_preview");

    let applied = f.call(
        "ap",
        "check.apply",
        serde_json::json!({"preview": p["preview"], "digest": p["digest"]}),
    );
    assert_eq!(applied["applied"], true, "{applied}");
    assert_eq!(applied["parent"], f.active);
    assert_ne!(applied["digest"], f.active);

    let current = f.call("cur", "check.current", serde_json::json!({}));
    assert_eq!(current["active"], applied["digest"]);
    assert_eq!(current["child"]["plan"]["objective"], 6.);
    assert_eq!(&current["child"]["changes"], changes);
    assert_eq!(current["child"]["cause"][0]["contributors"][0], "C-100");

    // The consumed preview cannot be applied or discarded twice, and no
    // second child can replace the applied one.
    let replay = f.call(
        "rp",
        "check.apply",
        serde_json::json!({"preview": p["preview"], "digest": p["digest"]}),
    );
    assert_eq!(code(&replay), "stale_preview");
    let second = f.preview("pv2", serde_json::json!(["C-100"]));
    assert_eq!(code(&second), "stale_preview");
}

#[test]
#[ignore = "make acceptance: builds both sample optimizers and runs the independent checker"]
fn replay_saved_parent_after_repair() {
    use serde_json::json;
    use studio_service::optimizer::replay::compare;
    let mut f = fixture("model-correction");
    assert!(compare(&f.call("empty", "check.current", json!({}))).is_err());
    let saved = f.call("capture", "check.capture", json!({}));
    let p = f.preview("preview", json!(["C-100"]));
    let receipt = json!({"preview":p["preview"],"digest":p["digest"]});
    let applied = f.call("apply", "check.apply", receipt);
    assert_eq!(applied["applied"], true);
    let current = f.call("read", "check.current", json!({}));
    let result = compare(&current).unwrap();
    assert_eq!(result["regression"], saved["regression"]);
    assert_eq!(result["before"]["replay"]["hard"], 0);
    assert_eq!(result["after"]["replay"]["hard"], -1);
    assert_eq!(result["after"]["free"]["check"]["minutes"], 6);
    assert_eq!(
        f.call("again", "check.current", json!({}))["active"],
        applied["digest"]
    );
}

#[test]
fn reopened_transfer_checks_lineage_and_saved_regression() {
    use serde_json::json;
    let mut f = fixture("reopen-transfer");
    let saved = f.call("capture", "check.capture", json!({}));
    let p = f.preview("preview", json!(["C-100"]));
    let receipt = json!({"preview":p["preview"],"digest":p["digest"]});
    let applied = f.call("check.apply", "check.apply", receipt.clone());
    assert_eq!(applied["applied"], true, "{applied}");
    f.service = Service::open(&f.dir).unwrap();
    let current = f.call("read", "check.current", json!({}));
    assert_eq!(current["child"], p["diff"]);
    assert_eq!(current["child"]["parent"], f.active);
    assert_eq!(current["active"], applied["digest"]);
    assert_eq!(current["regression"], saved["regression"]);
    assert_eq!(
        code(&f.call("retry", "check.apply", receipt)),
        "stale_preview"
    );

    let db = rusqlite::Connection::open(f.dir.join("service.db")).unwrap();
    db.execute("UPDATE investigations SET active_digest=?1", [&f.active])
        .unwrap();
    assert_eq!(
        code(&f.call("mixed", "check.current", json!({}))),
        "invalid_artifact"
    );
    db.execute(
        "UPDATE investigations SET active_digest=?1",
        [applied["digest"].as_str().unwrap()],
    )
    .unwrap();
    std::fs::write(
        f.dir
            .join("artifacts")
            .join(saved["regression"].as_str().unwrap()),
        b"{}",
    )
    .unwrap();
    assert_eq!(
        code(&f.call("lost", "check.inspect", json!({}))),
        "invalid_artifact"
    );
}

#[test]
fn discard_keeps_the_active_plan_and_closes_the_proposal() {
    let mut f = fixture("check.discard");
    let p = f.preview("pv", serde_json::json!(["C-100"]));
    assert_eq!(p["ok"], true);
    let dropped = f.call(
        "dr",
        "check.discard",
        serde_json::json!({"preview": p["preview"], "digest": p["digest"]}),
    );
    assert_eq!(dropped["applied"], false);
    assert_eq!(dropped["digest"], f.active);
    let current = f.call("cur", "check.current", serde_json::json!({}));
    assert_eq!(current["active"], f.active);
    assert!(current["child"].is_null());
    // A fresh preview on the unchanged parent succeeds after the discard.
    let again = f.preview("pv2", serde_json::json!(["C-100"]));
    assert_eq!(again["ok"], true, "{again}");
}

#[test]
fn unlocked_preview_recomputes_the_restricted_optimum_without_pins() {
    let mut f = fixture("unlocked");
    let p = f.preview("pv", serde_json::json!([]));
    assert_eq!(p["ok"], true, "{p}");
    // The engine still had to move C-100 (the dossier's repair keeps it
    // fixed); the proposal records the plan as the operator sees it: no pins.
    assert_eq!(
        p["diff"]["plan"]["candidate"]["pins"],
        serde_json::json!({})
    );
    assert_eq!(p["diff"]["plan"]["objective"], 6.);
    let applied = f.call(
        "ap",
        "check.apply",
        serde_json::json!({"preview": p["preview"], "digest": p["digest"]}),
    );
    assert_eq!(applied["applied"], true, "{applied}");
}

#[test]
fn checked_placements_distinguish_contact_overlap_and_bounds() {
    use serde_json::{Value, json};
    let mut f = fixture("rack-fit");
    let mut map: Value = serde_json::from_str(include_str!(
        "../../../docs/studio/case/packing.lp.mapping.json"
    ))
    .unwrap();
    let check = |f: &mut Fixture, id: &str, map: &Value| {
        let files = json!({"packing.lp":include_str!("../../../docs/studio/case/packing.lp"),"packing.lp.mapping.json":map.to_string()});
        let opened = f.service.dispatch(&cmd(
            id,
            "project.open",
            None,
            json!({"path":f.dir.join("racks"),"files":files}),
        ));
        f.project = ProjectId(opened["project"]["id"].as_str().unwrap().into());
        f.revision = opened["revision"]["id"].as_str().unwrap().into();
        let mut args = json!({"file":"packing.lp","mode":"check","values":[1,1,1,0,0,0,0,0,0]});
        let plain = f.call(&format!("plain-{id}"), "formulation.review", json!(args));
        assert_eq!(plain["capacity_check"]["verdict"], "unknown", "{plain}");
        args["reviewed_capacity"] = json!(plain["mapping_digest"]);
        f.call(&format!("check-{id}"), "formulation.review", args)
    };
    let result = check(&mut f, "overlap", &map);
    assert_eq!(result["report"]["status"], "feasible");
    assert_eq!(result["capacity_check"]["verdict"], "pass", "{result}");
    assert_eq!(result["report"]["domain_verdict"], "fail");
    assert_eq!(
        result["capacity_check"]["geometry"]["issues"],
        json!([{"bin":"Rack X","overlap":["A","B"]}])
    );
    let args = json!({"file":"packing.lp","artifact":result["artifact"]});
    let reduced = &result["reduced_load"];
    assert_eq!(reduced["rule"], "geometry");
    assert_eq!(reduced["input"]["decisions"].as_array().unwrap().len(), 2);
    assert_eq!(
        reduced["input"]["capacity"]["geometry"]["bins"],
        json!({"Rack X":[120,80,60]})
    );
    assert!(
        reduced["input"]["capacity"]["geometry"]["boxes"]
            .get("C")
            .is_none()
    );
    assert_eq!(
        reduced["replay"]["geometry"],
        result["capacity_check"]["geometry"]
    );
    let separated = f.call(
        "separate-racks",
        "formulation.review",
        json!({"file":"packing.lp","mode":"check","values":[1,0,1,0,1,0,0,0,0],"reviewed_capacity":result["mapping_digest"]}),
    );
    assert_eq!(separated["report"]["status"], "feasible");
    assert_eq!(separated["capacity_check"]["geometry"]["verdict"], "pass");
    assert!(separated["reduced_load"].is_null());
    assert_eq!(
        f.call("save-fit", "formulation.capture", json!(args))["regressions"][0]["severity"],
        "geometry"
    );
    assert_eq!(
        f.call("replay-fit", "formulation.replay", args)["replay"]["reproduced"],
        true
    );
    for (x, id, verdict) in [
        (60, "contact", "pass"),
        (61, "outside", "fail"),
        (-1, "negative", "fail"),
    ] {
        map["capacity"]["geometry"]["boxes"]["B"]["origin"][0] = json!(x);
        let checked = check(&mut f, id, &map);
        let geometry = &checked["capacity_check"]["geometry"];
        assert_eq!(geometry["verdict"], verdict);
        if x != 60 {
            assert_eq!(geometry["issues"][0]["outside"], "B");
            assert_eq!(
                checked["reduced_load"]["input"]["decisions"]
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
            assert_eq!(
                checked["reduced_load"]["replay"]["geometry"]["issues"][0],
                geometry["issues"][0]
            );
        }
    }
    map["capacity"]["geometry"]["boxes"]["B"]["orientation"] = json!("xxx");
    assert_eq!(
        check(&mut f, "invalid", &map)["capacity_check"]["verdict"],
        "unknown"
    );
    map["capacity"]["geometry"]["boxes"]["B"]["orientation"] = json!("yxz");
    map["capacity"]["geometry"]["boxes"]["B"]["origin"][0] = json!(60);
    map["capacity"]["forbidden_pairs"] = json!([["A", "B"]]);
    let together = check(&mut f, "pair", &map);
    assert_eq!(together["report"]["status"], "feasible");
    assert_eq!(together["capacity_check"]["verdict"], "pass");
    assert_eq!(together["capacity_check"]["geometry"]["verdict"], "pass");
    assert_eq!(together["report"]["domain_verdict"], "fail");
    assert_eq!(
        together["capacity_check"]["separation"],
        json!({"verdict":"fail","issues":[{"resource":"Rack X","pair":["A","B"]}]})
    );
    let evidence = json!({"file":"packing.lp","artifact":together["artifact"]});
    assert_eq!(together["reduced_load"]["rule"], "separation");
    assert_eq!(
        together["reduced_load"]["replay"]["separation"],
        together["capacity_check"]["separation"]
    );
    assert!(
        together["reduced_load"]["input"]["capacity"]
            .get("geometry")
            .is_none()
    );
    assert_eq!(
        f.call("save-pair", "formulation.capture", json!(evidence))["regressions"][0]["severity"],
        "separation"
    );
    assert_eq!(
        f.call("repeat-pair", "formulation.replay", evidence)["replay"]["reproduced"],
        true
    );
    let apart = f.call("apart","formulation.review",json!({"file":"packing.lp","mode":"check","values":[1,0,1,0,1,0,0,0,0],"reviewed_capacity":together["mapping_digest"]}));
    assert_eq!(apart["capacity_check"]["separation"]["verdict"], "pass");
    assert_eq!(apart["report"]["domain_verdict"], "unknown");
    for (id, pairs) in [
        ("same", json!([["A", "A"]])),
        ("unknown", json!([["B", "Z"]])),
        ("twice", json!([["B", "A"], ["A", "B"]])),
        ("short", json!([["A"]])),
    ] {
        map["capacity"]["forbidden_pairs"] = pairs;
        let invalid = check(&mut f, id, &map);
        assert_eq!(invalid["capacity_check"]["verdict"], "unknown");
        assert!(invalid["capacity_check"]["reason"].is_string());
    }
}

#[test]
fn reviewed_capacity_exposes_a_missing_constraint_without_changing_math() {
    use serde_json::{Value, json};
    let mut f = fixture("capacity-contract");
    let mut mapping: Value = serde_json::from_str(include_str!(
        "../../../samples/van-loading/load.lp.mapping.json"
    ))
    .unwrap();
    let open = |f: &mut Fixture, id: &str, map: &Value| {
        let opened=f.service.dispatch(&cmd(id,"project.open",None,json!({"path":f.dir.join("counts"),"files":{"load.lp":String::from_utf8_lossy(LP),"load.lp.mapping.json":map.to_string()}})));
        f.project = ProjectId(opened["project"]["id"].as_str().unwrap().into());
        f.revision = opened["revision"]["id"].as_str().unwrap().into();
    };
    mapping["capacity"]["resources"][1]["initial"] = json!(100);
    open(&mut f, "count-open", &mapping);
    let mut request = json!({"file":"load.lp","mode":"check","values":[0,1,1,0]});
    let plain = f.call("plain", "formulation.review", request.clone());
    assert_eq!(plain["capacity_check"]["verdict"], "unknown");
    request["reviewed_capacity"] = json!(plain["mapping_digest"]);
    let fail = f.call("count", "formulation.review", request.clone());
    assert_eq!(fail["report"]["status"], "feasible");
    assert_eq!(fail["report"]["domain_verdict"], "fail");
    assert_eq!(fail["capacity_check"]["verdict"], "fail");
    let reduction = &fail["reduced_load"];
    assert_eq!(reduction["rule"], "capacity");
    assert_eq!(
        reduction["input"]["capacity"]["demands"],
        json!([{"id":"C-100","quantity":1}])
    );
    assert_eq!(
        reduction["replay"]["resources"],
        json!([fail["capacity_check"]["resources"][1]])
    );
    assert_eq!(
        fail["capacity_check"]["resources"][1],
        json!({"id":"van-3","load":101,"capacity":100,"contributors":["C-100"]})
    );
    let saved = json!({"file":"load.lp","artifact":fail["artifact"]});
    assert_eq!(
        f.call("capture-count", "formulation.capture", saved.clone())["ok"],
        true
    );
    assert_eq!(
        f.call("replay-count", "formulation.replay", saved.clone())["replay"]["reproduced"],
        true
    );
    request["values"] = json!([1, 1, 0, 0]);
    assert_eq!(
        f.call("exact", "formulation.review", request.clone())["capacity_check"]["verdict"],
        "pass"
    );
    request["values"] = json!([0.5, 1, 0.5, 0]);
    assert_eq!(
        f.call("fraction-count", "formulation.review", request.clone())["capacity_check"]["verdict"],
        "unknown"
    );
    mapping["capacity"]["demands"][1]["id"] = json!("C-100");
    open(&mut f, "changed-count", &mapping);
    assert_eq!(
        f.call("old-approval", "formulation.review", request)["code"],
        "stale_preview"
    );
    let changed = f.call("replay-changed", "formulation.replay", saved);
    assert_eq!(changed["replay"]["reproduced"], false, "{changed}");
    assert_eq!(changed["capacity_check"]["verdict"], "unknown");
    assert_eq!(
        changed["capacity_check"]["reason"],
        "Missing or duplicate demand"
    );
}

#[test]
fn continuous_choices_require_opt_in_and_never_round_fractional_assignments() {
    use serde_json::json;
    let mut f = fixture("continuous");
    let lp = "Minimize\n cost: x + y\nSubject To\n task: x + y = 1\nEnd\n";
    let open = |f: &mut Fixture, id: &str, map: &serde_json::Value| {
        let opened = f.service.dispatch(&cmd(id, "project.open", None,
            json!({"path":f.dir.join("assignment"),"files":{"task.lp":lp,"task.lp.mapping.json":map.to_string()}})));
        f.project = ProjectId(opened["project"]["id"].as_str().unwrap().into());
        f.revision = opened["revision"]["id"].as_str().unwrap().into();
    };
    open(&mut f, "source", &json!({}));
    let digest = f.call(
        "digest",
        "formulation.source",
        json!({"file":"task.lp","line":1}),
    );
    let mut map = json!({"schema":"studio-one-hot/1","source_sha256":digest["digest"],"decisions":[{
        "id":"task","entity":"Task","variable":"agent","rule":"assign","row":"task","line":4,
        "choices":[{"value":"A","column":"x"},{"value":"B","column":"y"}]}]});
    let check = |f: &mut Fixture, id: &str, values: serde_json::Value| {
        f.call(
            id,
            "formulation.review",
            json!({"file":"task.lp","mode":"check","values":values}),
        )
    };
    open(&mut f, "implicit", &map);
    assert!(check(&mut f, "strict", json!([1, 0]))["mapping_error"].is_string());
    map["decisions"][0]["continuous"] = json!(true);
    open(&mut f, "explicit", &map);
    let exact = check(&mut f, "exact", json!([1, 0]));
    assert_eq!(exact["mapping"]["decisions"][0]["decoded"], "A", "{exact}");
    assert_eq!(exact["report"]["columns"][0]["integer"], false);
    let split = check(&mut f, "split", json!([0.99999999, 0.00000001]));
    assert_eq!(split["report"]["status"], "feasible");
    assert_eq!(split["mapping"]["decisions"][0]["round_trip"], false);
    assert!(split["mapping"]["decisions"][0]["decoded"].is_null());
}

#[test]
fn one_hot_maps_only_explicit_verified_choices_and_preserves_partial_coverage() {
    use serde_json::{Value, json};
    let mut f = fixture("one-hot");
    let mut mapping: Value = serde_json::from_str(include_str!(
        "../../../samples/van-loading/load.lp.mapping.json"
    ))
    .unwrap();
    let review = |f: &mut Fixture, id: &str, map: &Value, values: Value| {
        let opened=f.service.dispatch(&cmd(&format!("open-{id}"),"project.open",None,json!({"path":f.dir.join(id),"files":{"load.lp":String::from_utf8_lossy(LP),"load.lp.mapping.json":map.to_string()}})));
        f.project = ProjectId(opened["project"]["id"].as_str().unwrap().into());
        f.revision = opened["revision"]["id"].as_str().unwrap().into();
        f.call(
            id,
            "formulation.review",
            json!({"file":"load.lp","mode":"check","values":values}),
        )
    };
    let full = review(&mut f, "full", &mapping, json!([0, 1, 1, 0]));
    assert_eq!(full["mapping"]["unmapped"], json!([]), "{full}");
    assert_eq!(full["mapping"]["decisions"][0]["decoded"], "van-3");
    assert_eq!(full["mapping"]["decisions"][1]["decoded"], "van-2");
    assert_eq!(full["mapping"]["decisions"][1]["round_trip"], true);
    assert_eq!(full["report"]["domain_verdict"], "unknown");
    for (id, v) in [
        ("fraction", json!([0.5, 1, 0.5, 0])),
        ("double", json!([1, 0, 1, 1])),
        ("missing", json!([0, 1, 0, 0])),
    ] {
        let invalid = review(&mut f, id, &mapping, v);
        assert_eq!(invalid["mapping"]["decisions"][0]["round_trip"], false);
        assert!(invalid["mapping"]["decisions"][0]["decoded"].is_null());
    }
    mapping["decisions"].as_array_mut().unwrap().pop();
    let partial = review(&mut f, "partial", &mapping, json!([1, 0, 0, 1]));
    assert_eq!(partial["mapping"]["unmapped"], json!([1, 3]));
    let choice = json!({"id":"C-100","value":"van-2"});
    let mut complete = |id: &str, decisions: Value| {
        f.call(
            id,
            "formulation.review",
            json!({"file":"load.lp","mode":"completion","decisions":decisions}),
        )
    };
    let restricted = complete("restricted", json!([choice]));
    assert_eq!(
        restricted["report"]["pins"],
        json!({"0":1,"2":0}),
        "{restricted}"
    );
    assert_eq!(restricted["report"]["objective"], 9.);
    assert_eq!(restricted["mapping"]["decisions"][0]["decoded"], "van-2");
    assert_eq!(
        complete("duplicate", json!([choice, choice]))["code"],
        "unmapped"
    );
    assert_eq!(
        complete("unknown", json!([{"id":"C-101","value":"van-2"}]))["code"],
        "unmapped"
    );
    mapping["decisions"][0]["choices"][1]["column"] = json!("b3");
    let wrong = review(&mut f, "wrong-row", &mapping, json!([1, 0, 0, 1]));
    assert_eq!(wrong["report"]["status"], "feasible");
    assert!(
        wrong["mapping_error"]
            .as_str()
            .unwrap()
            .contains("exactly one")
    );
    mapping["source_sha256"] = json!("stale");
    assert!(
        review(&mut f, "stale", &mapping, json!([1, 0, 0, 1]))["mapping_error"]
            .as_str()
            .unwrap()
            .contains("digest")
    );
}

#[test]
fn changed_source_checks_by_column_name_without_claiming_replay() {
    use serde_json::json;
    let mut f = fixture("impact");
    let old = f.call(
        "baseline",
        "formulation.review",
        json!({"file":"load.lp","mode":"check","values":[0,1,1,0],"claimed":7}),
    );
    let saved = json!({"file":"load.lp","artifact":old["artifact"]});
    assert_eq!(
        f.call("save", "formulation.capture", json!(saved))["ok"],
        true
    );
    let open = |f: &mut Fixture, id: &str, text: &str| {
        let opened = f.service.dispatch(&cmd(
            id,
            "project.open",
            None,
            json!({"path":f.dir.join("src"),"files":{"load.lp":text}}),
        ));
        f.revision = opened["revision"]["id"].as_str().unwrap().into();
        f.call(
            &format!("inspect-{id}"),
            "formulation.review",
            json!({"file":"load.lp","mode":"inspect"}),
        )
    };
    let changed = std::str::from_utf8(LP)
        .unwrap()
        .replace("9 a2 + 6 b2", "7 b2 + 9 a2");
    let now = open(&mut f, "reorder", &changed);
    assert_eq!(now["regressions"], json!([]));
    assert_eq!((&old["version"], &now["version"]), (&json!(1), &json!(2)));
    assert_eq!(now["prior_checks"][0]["artifact"], old["artifact"]);
    assert_eq!(
        f.call("no-replay", "formulation.replay", saved)["code"],
        "unknown_check"
    );
    let mut args = json!({"file":"load.lp","artifact":old["artifact"],"source":old["digest"],"target":now["digest"]});
    let result = f.call("compare", "formulation.compare", json!(args));
    assert_eq!(result["impact"]["before"], "objective_mismatch", "{result}");
    assert_eq!(result["impact"]["after"], "feasible");
    assert_eq!(result["impact"]["reordered"], true);
    assert_eq!(result["report"]["values"], json!([1., 0., 1., 0.]));
    assert_eq!(result["report"]["objective"], 7.);
    assert_eq!(result["report"]["domain_verdict"], "unknown");
    assert!(result.get("replay").is_none());
    let renamed = open(&mut f, "rename", &changed.replace("b2", "other"));
    assert_eq!(
        f.call("obsolete", "formulation.compare", json!(args))["code"],
        "stale_preview"
    );
    args["target"] = json!(renamed["digest"]);
    assert_eq!(
        f.call("renamed", "formulation.compare", args)["code"],
        "incompatible_columns"
    );
}

#[test]
fn saved_discrepancies_replay_after_reopen_without_accepting_unverified_reports() {
    use serde_json::json;
    let mut f = fixture("regression");
    let original = f.call(
        "wrong",
        "formulation.review",
        json!({"file":"load.lp","mode":"check","values":[0,1,1,0],"claimed":-6}),
    );
    assert_eq!(original["regressions"], json!([]), "{original}");
    let args = json!({"file":"load.lp","artifact":original["artifact"]});
    assert_eq!(
        f.call("early", "formulation.replay", args.to_owned())["ok"],
        false
    );
    assert_eq!(
        f.call(
            "forged",
            "formulation.capture",
            json!({"file":"load.lp","artifact":original["digest"]})
        )["ok"],
        false
    );
    let saved = f.call("save", "formulation.capture", args.to_owned());
    assert_eq!(saved["captured"], original["artifact"], "{saved}");
    assert_eq!(
        f.call("again", "formulation.capture", args.to_owned()),
        saved
    );
    f.service = Service::open(&f.dir).unwrap();
    let open = f.call(
        "open-again",
        "formulation.review",
        json!({"file":"load.lp","mode":"inspect"}),
    );
    assert_eq!(
        open["regressions"],
        json!([{"artifact":original["artifact"],"severity":"objective_mismatch","revision":f.revision}])
    );
    let replay = f.call("rerun", "formulation.replay", args.to_owned());
    assert_eq!(replay["replay"]["reproduced"], true, "{replay}");
    assert_ne!(replay["artifact"], original["artifact"]);
    assert_eq!(replay["report"], original["report"]);
    let other = f.service.dispatch(&cmd(
        "other",
        "project.open",
        None,
        json!({"path":f.dir.join("other"),"files":{"load.lp":String::from_utf8_lossy(LP)}}),
    ));
    let mut cross = cmd(
        "cross",
        "formulation.replay",
        Some(ProjectId(other["project"]["id"].as_str().unwrap().into())),
        args.to_owned(),
    );
    cross.expected_revision = Some(studio_project::RevisionId(
        other["revision"]["id"].as_str().unwrap().into(),
    ));
    assert_eq!(f.service.dispatch(&cross)["code"], "unknown_check");
    std::fs::write(
        f.dir
            .join("artifacts")
            .join(original["artifact"].as_str().unwrap()),
        b"{}",
    )
    .unwrap();
    assert_eq!(
        f.call("tampered", "formulation.replay", args)["code"],
        "invalid_artifact"
    );
}

#[test]
fn check_assignment_never_repairs_missing_values_or_confuses_cost_with_feasibility() {
    use serde_json::json;
    let mut f = fixture("check-assignment");
    let mut check = |id: &str, values, claimed| {
        f.call(
            id,
            "formulation.review",
            json!({"file":"load.lp","mode":"check","values":values,"claimed":claimed}),
        )
    };
    let drift = check("drift", json!([0, 1, 1, 0]), -6.);
    assert_eq!(drift["report"]["status"], "objective_mismatch", "{drift}");
    assert_eq!(drift["report"]["check"]["feasible"], true);
    assert_eq!(drift["report"]["objective"], 6.);
    assert_eq!(drift["report"]["domain_verdict"], "unknown");
    let objective = &drift["report"]["reduced"];
    assert_eq!(objective["source_columns"], json!([0, 1]));
    assert_eq!(objective["replay"]["objective_agreement"], false);
    assert_eq!(objective["replay"]["reconstructed"], 6.);
    let overload = check("overload", json!([0, 0, 1, 1]), 0.);
    assert_eq!(
        overload["report"]["residuals"]["activity_and_violation"][3],
        json!([2., 1.])
    );
    assert_eq!(
        drift["report"]["residuals"]["activity_and_violation"][3],
        json!([1., 0.])
    );
    assert_eq!(
        overload["report"]["residuals"]["rows"],
        json!({"index":3,"value":1.0})
    );
    assert_eq!(
        overload["report"]["magnitudes"]["linear"],
        json!([6.0, 9.0])
    );
    assert_eq!(overload["report"]["magnitudes"]["rows"], json!([1.0, 2.0]));
    let tiny = check("tiny", json!([-1e-8, 1, 1, 0]), 6.);
    assert_eq!(tiny["report"]["status"], "feasible");
    for kind in ["bounds", "integrality"] {
        assert_eq!(
            tiny["report"]["residuals"][kind],
            json!({"index":0,"value":1e-8})
        );
    }
    assert_eq!(overload["report"]["check"]["objective_agreement"], true);
    assert_eq!(overload["report"]["status"], "infeasible");
    let reduced = &overload["report"]["reduced"];
    assert_eq!(reduced["source_columns"], json!([2, 3]));
    assert_eq!(reduced["values"], json!([1., 1.]));
    assert_eq!(reduced["source_row"], 3);
    assert_eq!(reduced["rows"][0]["terms"], json!([[0, 1.], [1, 1.]]));
    assert_eq!(
        reduced["replay"]["violations"],
        json!([{"row":0,"activity":2.,"residual":1.}])
    );
    assert_eq!(
        check("bound", json!([-1, 1, 2, 0]), -3.)["report"]["reduced"]["source_columns"],
        json!([0])
    );
    assert!(
        check("valid", json!([0, 1, 1, 0]), 6.)["report"]
            .get("reduced")
            .is_none()
    );
    assert_eq!(
        overload["report"]["check"]["violations"],
        json!([{"row":3,"activity":2.,"residual":1.}])
    );
    assert_eq!(check("short", json!([0, 1, 1]), 6.)["ok"], false);
    assert_eq!(check("null", json!([0, 1, 1, null]), 6.)["ok"], false);
    assert_eq!(check("extra", json!([0, 1, 1, 0, 0]), 6.)["ok"], false);
    assert_eq!(
        check("within", json!([0, 1, 1, 0]), 6.0000005)["report"]["status"],
        "feasible"
    );
    assert_eq!(
        check("outside", json!([0, 1, 1, 0]), 6.0000007)["report"]["status"],
        "objective_mismatch"
    );
    assert_eq!(
        check("fractional", json!([0.5, 0.5, 0.5, 0.5]), 7.5)["report"]["check"]["fractional"],
        json!([0, 1, 2, 3])
    );
}

#[test]
fn time_limit_preserves_a_checked_start_without_pinning_it() {
    use serde_json::json;
    let mut f = fixture("checked-start");
    let solve = |start: &serde_json::Value, ms| {
        json!({"file":"load.lp","mode":"original","start":start,
        "limits":{"presolve":false,"milliseconds":ms}})
    };
    let start = json!([1, 1, 0, 0]);
    let timed = f.call("timeout", "formulation.review", solve(&start, 0));
    let report = &timed["report"];
    assert_eq!(report["status"], "time_limit", "{timed}");
    assert_eq!(report["native_status"], 13);
    assert_eq!(report["objective"], 15.);
    assert_eq!(report["check"]["consistent"], true);
    assert_eq!(report["values"], json!([1., 1., 0., 0.]));
    let improved = f.call("improve", "formulation.review", solve(&start, 60_000));
    assert_eq!(improved["report"]["settings"]["seconds"], 60.);
    assert_eq!(improved["report"]["start"]["objective"], 15.);
    assert_eq!(improved["report"]["objective"], 6.);
    for bad in [
        json!([0, 0, 1, 1]),
        json!([1, 1]),
        json!([0.5, 0.5, 0.5, 0.5]),
    ] {
        assert_eq!(
            f.call(&bad.to_string(), "formulation.review", solve(&bad, 0))["ok"],
            false
        );
    }
}

#[test]
fn formulation_limits_keep_native_termination_and_never_invent_an_incumbent() {
    use serde_json::json;
    let mut f = fixture("solve-limits");
    for (mode, limits, status, native) in [
        (
            "original",
            json!({"presolve":false,"milliseconds":0}),
            "time_limit",
            13,
        ),
        (
            "original",
            json!({"presolve":false,"nodes":0}),
            "node_limit",
            16,
        ),
        (
            "relaxation",
            json!({"presolve":false,"iterations":0}),
            "iteration_limit",
            14,
        ),
    ] {
        let response = f.call(
            status,
            "formulation.review",
            json!({"file":"load.lp","mode":mode,"limits":limits}),
        );
        let report = &response["report"];
        assert_eq!(report["status"], status, "{response}");
        assert_eq!(report["native_status"], native);
        assert_eq!(report["settings"]["limits"], limits);
        assert!(report["values"].is_null() && report["objective"].is_null());
        if mode == "relaxation" {
            assert!(report["bound"].is_null());
        } else {
            assert_eq!(report["nodes"], 0);
        }
    }
    for ms in [1001, 60_000, 3_600_000] {
        let response = f.call(
            &format!("long-{ms}"),
            "formulation.review",
            json!({"file":"load.lp","mode":"original","limits":{"milliseconds":ms}}),
        );
        assert_eq!(
            response["report"]["settings"]["seconds"],
            f64::from(ms) / 1000.,
            "{response}"
        );
        assert_eq!(response["report"]["objective"], 6.);
    }
    for limits in [
        json!({"milliseconds":3_600_001}),
        json!({"milliseconds":-1}),
        json!({"iterations":0}),
        json!({"nodes":-1}),
        json!({"presolve":"off"}),
        json!({"typo":1}),
    ] {
        assert_eq!(
            f.call(
                &limits.to_string(),
                "formulation.review",
                json!({"file":"load.lp","mode":"original","limits":limits})
            )["ok"],
            false
        );
    }
    let solved = f.call(
        "unrestricted",
        "formulation.review",
        json!({"file":"load.lp","mode":"original"}),
    );
    assert_eq!(solved["report"]["native_gap"], 0.);
    assert_eq!(solved["report"]["objective"], 6.);
}

#[test]
fn formulation_review_distinguishes_completion_relaxation_and_business_truth() {
    use serde_json::json;
    let mut f = fixture("math-review");
    let op = "formulation.review";
    let args = json!({"file":"load.lp","mode":"completion","pins":{"0":1}});
    let completed = f.call("fixed", op, args.clone());
    assert_eq!(completed["report"]["objective"], 9., "{completed}");
    assert_eq!(completed["report"]["rows"][3]["name"], "van3");
    assert_eq!(completed["report"]["domain_verdict"], "unknown");
    assert!(completed["artifact"].is_string());
    assert_eq!(completed, f.call("fixed", op, args));
    let impossible = f.call(
        "over",
        op,
        json!({"file":"load.lp","mode":"completion","pins":{"2":1,"3":1}}),
    );
    assert_eq!(impossible["report"]["status"], "infeasible");
    assert_eq!(
        impossible["report"]["conflict"]["rows"],
        json!([[3, "upper"]])
    );
    assert_eq!(
        impossible["report"]["conflict"]["columns"],
        json!([[2, "lower"], [3, "lower"]])
    );
    let free = f.call("free", op, json!({"file":"load.lp","mode":"original"}));
    assert_eq!(free["report"]["objective"], 6.);
    assert_eq!(free["digest"], completed["digest"]);
    let opened=f.service.dispatch(&cmd("open-math","project.open",None,json!({"path":f.dir.join("math"),"files":{
        "gap.mps":"NAME          GAP\nOBJSENSE\n MAX\nROWS\n N  COST\n L  CAP\nCOLUMNS\n    X         COST      3   CAP       2\nRHS\n    RHS1      CAP       5\nBOUNDS\n UI BND1      X         5\nENDATA\n",
        "curve.lp":"Minimize\n cost: -4 x + [ 2 x ^ 2 ] / 2 + 5\nSubject To\n cap: x <= 4\nEnd\n",
        "mixed.lp":"Minimize\n cost: -4 x + [ 2 x ^ 2 ] / 2 + 5\nSubject To\n cap: x <= 4\nGeneral\n x\nEnd\n",
        "indef.lp":"Minimize\n cost: [ 2 x ^ 2 + 8 x * y + 2 y ^ 2 ] / 2\nSubject To\n cap: x + y <= 4\nEnd\n",
        "bad.lp":"Not a formulation\n",
        "odd.lp":"Minimize\n cost: x\nSubject To\n odd: 2 x = 1\nBinary\n x\nEnd\n",
        "free.lp":"Minimize\n cost: -1 x\nSubject To\n floor: x >= 1\nEnd\n"
    }})));
    f.project = ProjectId(opened["project"]["id"].as_str().unwrap().into());
    f.revision = opened["revision"]["id"].as_str().unwrap().into();
    let odd = f.call(
        "integer-only",
        op,
        json!({"file":"odd.lp","mode":"original"}),
    );
    assert_eq!(odd["report"]["status"], "infeasible", "{odd}");
    assert!(odd["report"]["conflict"].is_null());
    let isolated = f.call(
        "odd-probe",
        op,
        json!({"file":"odd.lp","mode":"original","without":{"row":0}}),
    );
    assert_eq!(isolated["report"]["probe"]["result"], "feasible_without");
    assert_eq!(isolated["report"]["probe"]["values"], json!([0.0]));
    assert_eq!(isolated["report"]["rows"], odd["report"]["rows"]);
    assert!(isolated["report"]["values"].is_null());
    let bad = f.call("bad-source", op, json!({"file":"bad.lp","mode":"original"}));
    assert_eq!(bad["code"], "bad_input", "{bad}");
    assert!(bad["report"].is_null());
    let relaxed = f.call("relax", op, json!({"file":"gap.mps","mode":"relaxation"}));
    assert_eq!(relaxed["report"]["bound"], 7.5, "{relaxed}");
    assert_eq!(relaxed["report"]["check"]["fractional"], json!([0]));
    let integer = f.call("mip", op, json!({"file":"gap.mps","mode":"original"}));
    assert_eq!(integer["report"]["sense"], "maximize");
    assert_eq!(integer["report"]["objective"], 6.);
    assert_eq!(integer["report"]["absolute_gap"], 0.);
    assert_eq!(integer["report"]["relative_gap"], 0.);
    let curve = f.call("qp", op, json!({"file":"curve.lp","mode":"original"}));
    assert_eq!(curve["report"]["offset"], 5.);
    assert_eq!(
        curve["report"]["magnitudes"]["quadratic"],
        json!([2.0, 2.0])
    );
    assert!(curve["report"]["magnitudes"]["bounds"].is_null());
    assert_eq!(curve["report"]["check"]["consistent"], true);
    assert!((curve["report"]["objective"].as_f64().unwrap() - 1.).abs() < 1e-8);
    assert_eq!(
        f.call("unbounded", op, json!({"file":"free.lp","mode":"original"}))["report"]["status"],
        "unbounded"
    );
    for file in ["mixed.lp", "indef.lp", "../load.lp"] {
        let result = f.call(file, op, json!({"file":file,"mode":"original"}));
        assert_eq!(result["ok"], false, "{result}");
    }
}

#[test]
fn removal_probes_keep_original_pins_and_witnesses_separate() {
    use serde_json::json;
    let mut f = fixture("removal-probes");
    let op = "formulation.review";
    let pins = json!({"2":1,"3":1});
    for (id, without, expected) in [
        ("release", json!({"pin":2}), "feasible_without"),
        ("remove", json!({"row":3}), "feasible_without"),
        ("unrelated", json!({"row":2}), "still_infeasible"),
    ] {
        let result = f.call(id,op,json!({"file":"load.lp","mode":"completion","pins":pins,"without":without,"limits":{"milliseconds":500}}));
        let r = &result["report"];
        assert_eq!(r["status"], "infeasible", "{result}");
        assert_eq!(r["pins"], pins);
        assert!(r["values"].is_null() && r["bound"].is_null());
        assert_eq!(r["probe"]["without"], without);
        assert_eq!(r["probe"]["result"], expected);
        assert_eq!(r["probe"]["settings"], r["settings"]);
        if expected == "feasible_without" {
            assert_eq!(r["probe"]["check"]["consistent"], true);
            assert_eq!(r["probe"]["values"][3], 1.);
        }
    }
    for (id, target) in [
        ("missing", json!({"pin":0})),
        ("outside", json!({"row":4})),
        ("both", json!({"pin":2,"row":3})),
    ] {
        let rejected = f.call(
            id,
            op,
            json!({"file":"load.lp","mode":"completion","pins":pins,"without":target}),
        );
        assert_eq!(rejected["ok"], false);
    }
    let feasible = f.call(
        "baseline",
        op,
        json!({"file":"load.lp","mode":"original","without":{"row":3}}),
    );
    assert_eq!(feasible["report"]["probe"]["result"], "unknown");
    assert_eq!(feasible["report"]["objective"], 6.);
}

#[test]
fn reviewed_move_can_be_applied_from_another_client() {
    use serde_json::json;
    let mut f = fixture("shared-preview");
    let p = f.preview("preview-ui", json!([]));
    let mut apply = f.with_revision(cmd(
        "apply-mcp",
        "check.apply",
        None,
        json!({"preview":p["preview"],"digest":p["digest"]}),
    ));
    apply.actor = "cli".into();
    let result = f.service.dispatch(&apply);
    assert_eq!(result["applied"], true, "{result}");
    assert_eq!(result["digest"], p["diff"]["plan"]["digest"]);
}

#[test]
fn stale_revision_and_foreign_actor_are_refused() {
    let mut f = fixture("stale");
    let mut foreign = f.with_revision(cmd("fx", "check.inspect", None, serde_json::json!({})));
    foreign.actor = "agent".into();
    assert_eq!(code(&f.service.dispatch(&foreign)), "denied");
    let mut old = f.with_revision(cmd("or", "check.current", None, serde_json::json!({})));
    old.expected_revision = Some(studio_project::RevisionId("rev-previous".into()));
    assert_eq!(code(&f.service.dispatch(&old)), "stale_preview");
    let unknown = f.call(
        "uk",
        "check.preview",
        serde_json::json!({
            "parent": f.active, "item": "C-999",
            "destination": "van-2", "pins": []
        }),
    );
    assert_eq!(code(&unknown), "unknown_item");
    let wrong_dest = f.call(
        "wd",
        "check.preview",
        serde_json::json!({
            "parent": f.active, "item": "C-101",
            "destination": "van-3", "pins": ["C-100"]
        }),
    );
    assert_eq!(code(&wrong_dest), "same_destination");
}

#[test]
fn expired_proposal_and_tampered_artifact_cannot_apply() {
    let mut f = fixture("expiry");
    let p = f.preview("pv", serde_json::json!(["C-100"]));
    assert_eq!(p["ok"], true);
    let sha = p["digest"].as_str().unwrap();

    // Force the proposal to expire: the clock is the service's own.
    let db = rusqlite::Connection::open(f.dir.join("service.db")).unwrap();
    db.execute("UPDATE proposals SET expires = expires - 3600", [])
        .unwrap();
    drop(db);
    let expired = f.call(
        "ex",
        "check.apply",
        serde_json::json!({"preview": p["preview"], "digest": sha}),
    );
    assert_eq!(code(&expired), "stale_preview");

    // Fresh preview, then tamper with the stored proposal: the digest no
    // longer matches the bytes, so the apply must refuse.
    let p2 = f.preview("pv2", serde_json::json!(["C-100"]));
    assert_eq!(p2["ok"], true);
    let sha2 = p2["digest"].as_str().unwrap();
    let artifact = f.dir.join("artifacts").join(sha2);
    let mut bytes = std::fs::read(&artifact).unwrap();
    bytes[0] ^= 0xff;
    std::fs::write(&artifact, bytes).unwrap();
    let tampered = f.call(
        "tp",
        "check.apply",
        serde_json::json!({"preview": p2["preview"], "digest": sha2}),
    );
    assert_ne!(code(&tampered), "ok");
    let current = f.call("cur", "check.current", serde_json::json!({}));
    assert_eq!(current["active"], f.active, "tampering must not apply");
}

#[test]
fn mps_preview_links_changed_activities_to_row_declarations() {
    use serde_json::json;
    use sha2::{Digest, Sha256};
    let mut f = fixture("mps-links");
    let source = "NAME          ASSIGN
* East also occurs here and in the column, RHS and bound sections.
ROWS
 N  COST
 E  pick
 L  East
 L  West
COLUMNS
    x         COST      1   pick      1
    x         East      1
    y         COST      2   pick      1
    y         West      1
RHS
    RHS1      pick      1   East      1
    RHS1      West      1
BOUNDS
 BV BND1      x
 BV BND1      y
ENDATA
";
    let map = json!({"schema":"studio-one-hot/1","source_sha256":format!("{:x}", Sha256::digest(source)),
        "capacity":{"unit":"jobs","demands":[{"id":"J","quantity":1}],
            "resources":[{"id":"East","initial":0,"capacity":1},{"id":"West","initial":0,"capacity":1}]},
        "decisions":[{"id":"J","entity":"Job","variable":"region","rule":"assign","row":"pick","line":5,
            "choices":[{"value":"East","column":"x"},{"value":"West","column":"y"}]}]});
    let opened = f.service.dispatch(&cmd("regions", "project.open", None,
        json!({"path":f.dir.join("regions"),"files":{"jobs.MPS":source,"jobs.MPS.mapping.json":map.to_string()}})));
    assert_eq!(opened["ok"], true, "{opened}");
    f.project = ProjectId(opened["project"]["id"].as_str().unwrap().into());
    f.revision = opened["revision"]["id"].as_str().unwrap().into();
    let check = f.call("inspect-mps", "check.inspect", json!({}));
    assert_eq!(check["ok"], true, "{check}");
    let preview = f.call(
        "move-west",
        "check.preview",
        json!({"parent":check["active"],"item":"J","destination":"West"}),
    );
    assert_eq!(preview["ok"], true, "{preview}");
    assert_eq!(
        preview["diff"]["changes"]["rows"],
        json!([
            {"id":"East","index":1,"line":6,"before":1.0,"after":0.0},
            {"id":"West","index":2,"line":7,"before":0.0,"after":1.0}
        ])
    );
}

#[test]
fn preview_moves_any_item_to_any_resource() {
    use serde_json::json;
    let mut f = fixture("mapped-moves");
    let opened=f.service.dispatch(&cmd("racks","project.open",None,json!({"path":f.dir.join("racks"),"files":{
        "packing.lp":include_str!("../../../docs/studio/case/packing.lp"),
        "packing.lp.mapping.json":include_str!("../../../docs/studio/case/packing.lp.mapping.json")
    }})));
    assert_eq!(opened["dispatch_case"], true);
    f.project = ProjectId(opened["project"]["id"].as_str().unwrap().into());
    f.revision = opened["revision"]["id"].as_str().unwrap().into();
    let inspected = f.call("racks-inspect", "check.inspect", json!({}));
    assert_eq!(inspected["ok"], true, "{inspected}");
    for item in ["A", "B", "C"] {
        for destination in ["Rack Y", "Rack Z"] {
            let id = format!("{item}-{destination}");
            let p = f.call(
                &id,
                "check.preview",
                json!({"item":item,"parent":inspected["active"],"destination":destination}),
            );
            assert_eq!(p["ok"], true, "{p}");
            let plan = &p["diff"]["plan"];
            assert_eq!(
                plan["candidate"]["assignments"][item]["normalized"],
                destination
            );
            let valid = item == "A" || (item == "B" && destination == "Rack Y");
            assert_eq!(
                plan["report"]["domain_feasibility"],
                if valid { "pass" } else { "fail" }
            );
            let receipt = json!({"preview":p["preview"],"digest":p["digest"]});
            if !valid {
                assert_ne!(
                    f.call(&format!("reject-{id}"), "check.apply", receipt.clone())["ok"],
                    true
                );
            }
            assert_eq!(
                f.call(&format!("discard-{id}"), "check.discard", receipt)["digest"],
                inspected["active"]
            );
        }
    }
}

#[test]
fn unknown_destination_is_refused_without_writing() {
    use serde_json::json;
    let mut f = fixture("bad-resource");
    let reply = f.call(
        "unknown",
        "check.preview",
        json!({"parent":f.active,"item":"C-101","destination":"absent"}),
    );
    assert_eq!(code(&reply), "unknown_destination");
    let db = rusqlite::Connection::open(f.dir.join("service.db")).unwrap();
    let count: i64 = db
        .query_row("SELECT count(*) FROM proposals", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 0);
    assert_eq!(
        f.call("current", "check.current", json!({}))["active"],
        f.active
    );
}
