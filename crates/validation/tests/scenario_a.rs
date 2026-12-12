//! Differential fixture: real SolverForge, untouched HiGHS formulation and independent recount.
use studio_project::{Assignment, DecisionId, Verdict};
use studio_validation::{Candidate, Instance, judge};
use worker_highs::{HighsJob, Outcome};

fn fresh_job() -> HighsJob {
    let job = HighsJob::new().expect("create HiGHS job");
    job.set_int_option("threads", 1).unwrap();
    job.set_double_option("mip_rel_gap", 0.0).unwrap();
    job.set_double_option("mip_abs_gap", 0.0).unwrap();
    let lp =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/studio/case/load.lp");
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

fn candidate(with_van2: [bool; 2]) -> Candidate {
    let mut c = Candidate::default();
    for (id, on_two) in ["C-100", "C-101"].into_iter().zip(with_van2) {
        let van = if on_two { "van-2" } else { "van-3" };
        c.assignments.insert(
            DecisionId(id.into()),
            Assignment {
                original: van.into(),
                normalized: van.into(),
                unit: "vehicle_id".into(),
            },
        );
    }
    c
}

#[test]
fn rejects_missing_unknown_and_broken_pins() {
    let instance = Instance::load_case();
    let mut c = candidate([false, true]);
    let report = judge(&instance, &c);
    assert_eq!(report.domain_feasibility, Verdict::Pass);
    assert_eq!(report.original_feasibility, Verdict::Unknown);
    assert_eq!(report.implementation_agreement, Verdict::Unknown);
    let id = DecisionId("C-100".into());
    c.pins.insert(DecisionId("C-100".into()), "van-2".into());
    assert_eq!(judge(&instance, &c).domain_feasibility, Verdict::Fail);
    c.pins.clear();
    c.assignments.get_mut(&id).unwrap().normalized = "van-4".into();
    assert_eq!(judge(&instance, &c).domain_feasibility, Verdict::Fail);
    c.assignments.remove(&id);
    assert_eq!(judge(&instance, &c).domain_feasibility, Verdict::Fail);
}

#[test]
fn pinned_lp_and_business_contract() {
    let instance = Instance::load_case();
    let mut mismatches = 0;
    for (pins, cost) in [
        ([true, true], Some(15.)),
        ([true, false], Some(9.)),
        ([false, true], Some(6.)),
        ([false, false], None),
    ] {
        let plan = candidate(pins);
        let report = judge(&instance, &plan);
        let assignments: Vec<_> = plan
            .assignments
            .iter()
            .map(|(id, assignment)| (id.0.as_str(), assignment.normalized.as_str().unwrap()))
            .collect();
        let score = dispatch::assignment::evaluate(&assignments).unwrap();
        let accepted = score.hard() == 0;
        let agrees = accepted == (report.domain_feasibility == Verdict::Pass);
        eprintln!(
            "{assignments:?}: SolverForge {score}; judge {:?}",
            report.domain_feasibility
        );
        if !agrees {
            mismatches += 1;
            assert!(accepted && pins == [false, false]);
        }
        match (solve_pinned(pins).unwrap(), cost) {
            (Outcome::Optimal { objective, .. }, Some(expected)) => {
                assert_eq!(report.domain_feasibility, Verdict::Pass);
                assert_eq!(score.hard(), 0);
                assert_eq!(-score.soft() as f64, objective);
                assert!((objective - expected).abs() < 1e-8);
            }
            (Outcome::Infeasible, None) => {
                assert_eq!(report.domain_feasibility, Verdict::Fail);
                assert_eq!(score.soft(), 0);
                assert_eq!(
                    score.hard(),
                    if cfg!(feature = "seed-capacity-fault") {
                        0
                    } else {
                        -1
                    }
                );
                assert_eq!(report.violations.len(), 1);
                assert!(report.violations[0].constraint.contains("101 > 100"));
                assert_eq!(report.violations[0].implicated.len(), 2);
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
    let repaired = candidate(pins);
    assert!(
        judge(&Instance::load_case(), &repaired)
            .violations
            .is_empty()
    );
}
