use serde_json::{Value, json};
use std::{path::Path, process::Command};
use studio_validation::check::inspect;

#[test]
fn experiment_worker_preserves_decisions_and_completes_only_auxiliaries() {
    use std::process::Stdio;
    let run = |file: &str, assignments: Value| {
        let path = format!("../../docs/studio/case/{file}.lp");
        let mapping: Value =
            serde_json::from_slice(&std::fs::read(format!("{path}.mapping.json")).unwrap())
                .unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_studio-check"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        serde_json::to_writer(child.stdin.take().unwrap(),&json!({"snapshot":path,"mapping":mapping,"assignments":assignments,"variable":"resource_idx"})).unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    let plan = json!([{"id":"wire","value":"ben"},{"id":"pipe","value":"ada"}]);
    for (name, cost, aux) in [("crew", 10., false), ("crew-finish", 9., true)] {
        let result = run(name, plan.clone());
        assert_eq!(result["event"], "judged", "{result}");
        assert_eq!(result["report"]["objective"], cost);
        assert_eq!(result["report"]["sense"], "minimize");
        assert_eq!(result["report"]["auxiliary_completion"], aux);
        let conflict = run(
            name,
            json!([{"id":"wire","value":"ben"},{"id":"pipe","value":"ben"}]),
        );
        assert_eq!(
            conflict["report"]["original_feasibility"], "fail",
            "{conflict}"
        );
        let partial = run(name, json!([plan[0]]));
        assert_eq!(partial["error"]["code"], "validation_unknown");
    }
}

fn sample(request: Value) -> Result<Value, Box<dyn std::error::Error>> {
    inspect(
        Path::new("../../samples/van-loading/load.lp"),
        include_bytes!("../../../samples/van-loading/load.lp.mapping.json"),
        &request,
    )
}

#[test]
fn overloaded_assignment_reports_both_contributors_and_rechecks_repairs() {
    let result = sample(json!({"values":[0,0,1,1]})).unwrap();
    let parent = &result["parent"];
    assert_eq!(parent["original_feasibility"], "fail");
    assert_eq!(parent["domain_feasibility"], "fail");
    let violations = parent["violations"].as_array().unwrap();
    assert_eq!(violations.len(), 2);
    assert_eq!(violations[0]["constraint"], "van3");
    assert_eq!(violations[1]["quantity"], 101);
    assert_eq!(violations[1]["limit"], 100);
    for violation in violations {
        assert_eq!(violation["contributors"], json!(["C-100", "C-101"]));
    }
    for (id, cost) in [("C-100", 9.), ("C-101", 6.)] {
        let repair = &result["repairs"][id];
        assert_eq!(repair["destination"], "van-2");
        assert_eq!(repair["restricted_bound"], cost);
        assert_eq!(repair["check"]["objective"], cost);
        assert_eq!(repair["check"]["original_feasibility"], "pass");
        assert_eq!(repair["check"]["domain_feasibility"], "pass");
    }
}

#[test]
fn pins_are_checked_before_repair() {
    let result = sample(json!({"values":[0,0,1,1],"pins":{"C-100":"van-3"}})).unwrap();
    assert!(result["repairs"].get("C-100").is_none());
    assert_eq!(result["repairs"]["C-101"]["restricted_bound"], 6.);
    assert!(sample(json!({"values":[0,0,1,1],"pins":{"C-100":"van-2"}})).is_err());
    assert!(sample(json!({"pins":{"unknown":"van-2"}})).is_err());
}

#[test]
fn worker_rejects_mathematical_repairs_that_leave_an_overlap() {
    let output = Command::new(env!("CARGO_BIN_EXE_studio-check"))
        .args([
            "../../docs/studio/case/packing.lp",
            "../../docs/studio/case/packing.lp.mapping.json",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["parent"]["original_feasibility"], "pass");
    assert_eq!(result["parent"]["domain_feasibility"], "fail");
    assert_eq!(
        result["parent"]["violations"][0]["contributors"],
        json!(["A", "B"])
    );
    assert_eq!(result["repairs"]["C"]["status"], "infeasible");
    for (item, destination, bound) in [("A", "Rack Z", 4.), ("B", "Rack Y", 5.)] {
        assert_eq!(result["repairs"][item]["destination"], destination);
        assert_eq!(result["repairs"][item]["restricted_bound"], bound);
    }
}
