//! Differential fixture: real SolverForge, untouched HiGHS formulation and independent recount.
use serde_json::{Value, json};
use studio_validation::check::inspect;
use worker_highs::{HighsJob, Outcome};

fn fresh_job() -> HighsJob {
    let job = HighsJob::new().expect("create HiGHS job");
    job.set_int_option("threads", 1).unwrap();
    job.set_double_option("mip_rel_gap", 0.0).unwrap();
    job.set_double_option("mip_abs_gap", 0.0).unwrap();
    let lp = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples/van-loading/load.lp");
    job.read_model(&lp).expect("read load.lp");
    job
}

/// Solve the LP with both crate decisions pinned: (van-2|van-3) per crate.
fn solve_pinned(with_van2: [bool; 2]) -> Result<Outcome, worker_highs::HighsError> {
    let mut job = fresh_job();
    for (name, on_van2) in [("a2", with_van2[0]), ("b2", with_van2[1])] {
        let col = job.col_index(name)?;
        let mate = job.col_index(if name == "a2" { "a3" } else { "b3" })?;
        if on_van2 {
            job.pin_col(col, 1.0)?;
            job.pin_col(mate, 0.0)?;
        } else {
            job.pin_col(col, 0.0)?;
            job.pin_col(mate, 1.0)?;
        }
    }
    job.run()
}

fn check(request: Value) -> Result<Value, Box<dyn std::error::Error>> {
    inspect(
        std::path::Path::new("../../samples/van-loading/load.lp"),
        include_bytes!("../../../samples/van-loading/load.lp.mapping.json"),
        &request,
    )
}

fn decisions(pins: [bool; 2]) -> Value {
    let [a, b] = pins.map(|two| if two { "van-2" } else { "van-3" });
    json!([{"id":"C-100","value":a},{"id":"C-101","value":b}])
}

#[test]
fn rejects_missing_unknown_and_broken_pins() {
    let mut request = json!({"assignments":decisions([false,true])});
    assert_eq!(
        check(request.clone()).unwrap()["parent"]["domain_feasibility"],
        "pass"
    );
    request["pins"] = json!({"C-100":"van-2"});
    assert!(
        check(request.clone())
            .unwrap_err()
            .to_string()
            .contains("conflicting pin")
    );
    request["pins"] = json!({});
    request["assignments"][0]["value"] = json!("van-4");
    assert!(
        check(request.clone())
            .unwrap_err()
            .to_string()
            .contains("Unknown value")
    );
    request["assignments"].as_array_mut().unwrap().remove(0);
    assert!(
        check(request)
            .unwrap_err()
            .to_string()
            .contains("every decision")
    );
}

#[test]
fn every_decision_and_row_is_mapped() {
    let result = check(json!({})).unwrap();
    let parent = &result["parent"];
    assert_eq!(parent["unmapped"], json!([]));
    let entries = parent["mapping"]["decisions"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    for (entry, (id, line, row)) in entries
        .iter()
        .zip([("C-100", 4, "dispatch100"), ("C-101", 5, "dispatch101")])
    {
        assert_eq!(entry["id"], id);
        assert_eq!(entry["line"], line);
        assert_eq!(
            result["original"]["rows"][entry["row"].as_u64().unwrap() as usize]["name"],
            row
        );
        assert_eq!(entry["round_trip"], true);
    }
    let resources = &parent["capacity_check"]["resources"];
    assert_eq!(resources[0]["id"], "van-2");
    assert_eq!(resources[1]["id"], "van-3");
}

#[test]
fn pinned_lp_and_business_contract() {
    let mut mismatches = 0;
    for (pins, cost) in [
        ([true, true], Some(15.)),
        ([true, false], Some(9.)),
        ([false, true], Some(6.)),
        ([false, false], None),
    ] {
        let plan = decisions(pins);
        let result = check(json!({"assignments":plan})).unwrap();
        let report = &result["parent"];
        let assignments: Vec<_> = plan
            .as_array()
            .unwrap()
            .iter()
            .map(|d| (d["id"].as_str().unwrap(), d["value"].as_str().unwrap()))
            .collect();
        let score = dispatch::assignment::evaluate(&assignments).unwrap();
        let accepted = score.hard() == 0;
        let agrees = accepted == (report["domain_feasibility"] == "pass");
        eprintln!(
            "{assignments:?}: SolverForge {score}; judge {:?}",
            report["domain_feasibility"]
        );
        if !agrees {
            mismatches += 1;
            assert!(accepted && pins == [false, false]);
        }
        match (solve_pinned(pins).unwrap(), cost) {
            (Outcome::Optimal { objective, .. }, Some(expected)) => {
                assert_eq!(report["domain_feasibility"], "pass");
                assert_eq!(score.hard(), 0);
                assert_eq!(-score.soft() as f64, objective);
                assert!((objective - expected).abs() < 1e-8);
            }
            (Outcome::Infeasible, None) => {
                assert_eq!(report["domain_feasibility"], "fail");
                assert_eq!(score.soft(), 0);
                assert_eq!(
                    score.hard(),
                    if cfg!(feature = "seed-capacity-fault") {
                        0
                    } else {
                        -1
                    }
                );
                assert_eq!(report["original_feasibility"], "fail");
                let failures = report["violations"].as_array().unwrap();
                let capacity: Vec<_> = failures
                    .iter()
                    .filter(|v| v["constraint"] == "capacity")
                    .collect();
                assert_eq!(capacity.len(), 1);
                assert_eq!(capacity[0]["quantity"], 101);
                assert_eq!(capacity[0]["limit"], 100);
                assert_eq!(capacity[0]["contributors"], json!(["C-100", "C-101"]));
            }
            other => panic!("{pins:?}: {other:?}"),
        }
    }
    assert_eq!(
        mismatches,
        usize::from(cfg!(feature = "seed-capacity-fault"))
    );
}

#[test]
fn benchmark_pin_and_restricted_repair() {
    let mut benchmark = fresh_job();
    benchmark
        .pin_col(benchmark.col_index("b2").unwrap(), 1.)
        .unwrap();
    assert!(
        matches!(benchmark.run().unwrap(),Outcome::Optimal{objective,..} if (objective-6.).abs()<1e-8)
    );
    // Repair, honestly: freeze C-100 → Van 3, leave C-101 free. HiGHS
    // returns the restricted optimum, 6 minutes, and the judge confirms it.
    let mut repair = fresh_job();
    let a3 = repair.col_index("a3").unwrap();
    let a2 = repair.col_index("a2").unwrap();
    repair.pin_col(a3, 1.0).unwrap();
    repair.pin_col(a2, 0.0).unwrap();
    let Outcome::Optimal {
        objective,
        bound,
        values,
    } = repair.run().unwrap()
    else {
        panic!("repair should solve");
    };
    assert!((objective - 6.).abs() < 1e-8);
    assert!(
        (bound - objective).abs() < 1e-8,
        "restricted bound, not a global one"
    );
    let b2 = repair.col_index("b2").unwrap();
    assert!((values[b2] - 1.0).abs() < 1e-8, "C-101 moved to Van 2");
    let mut pins = [false; 2];
    for (i, (two, three)) in [("a2", "a3"), ("b2", "b3")].into_iter().enumerate() {
        let x = values[repair.col_index(two).unwrap()];
        let y = values[repair.col_index(three).unwrap()];
        assert!((x + y - 1.).abs() < 1e-8 && (x.abs() < 1e-8 || (x - 1.).abs() < 1e-8));
        pins[i] = x > 0.5;
    }
    assert_eq!(pins, [false, true]);
    let result = check(json!({"assignments":decisions(pins)})).unwrap();
    assert_eq!(result["parent"]["violations"], json!([]));
    assert_eq!(result["parent"]["objective"], objective);
}
