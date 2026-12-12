//! S02 exit evidence (PLAN §9): seed the fault in the candidate only; detect
//! one false acceptance; a corrected build agrees on all four; confirm the
//! equal-optimum control and the failed pinned plan. Everything runs through
//! the real HiGHS worker and the independent judge — no fixture scores.

use studio_validation::{Candidate, CandidateScorer, Instance, judge};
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
    c.assign("C-100", if with_van2[0] { "van-2" } else { "van-3" });
    c.assign("C-101", if with_van2[1] { "van-2" } else { "van-3" });
    c
}

#[test]
fn all_four_pinned_assignments_agree_with_the_judge() {
    let instance = Instance::load_case();
    let expected_minutes =
        |with_van2: [bool; 2]| -> u32 { u32::from(with_van2[0]) * 9 + u32::from(with_van2[1]) * 6 };
    for a in [true, false] {
        for b in [true, false] {
            let pins = [a, b];
            let candidate = candidate(pins);
            let report = judge(&instance, &candidate);
            // The LP without the fault returns optimal exactly when the
            // judge passes the candidate, and the same minutes.
            match solve_pinned(pins) {
                Ok(Outcome::Optimal { objective, .. }) => {
                    assert_eq!(report.violations.len(), 0, "judge must pass {pins:?}");
                    assert_eq!(objective as u32, expected_minutes(pins));
                    assert_eq!(
                        Some(expected_minutes(pins)),
                        CandidateScorer::corrected().score(&instance, &candidate)
                    );
                }
                Ok(Outcome::Infeasible) => {
                    assert_eq!(report.violations.len(), 1, "judge must flag {pins:?}");
                    assert!(
                        CandidateScorer::corrected()
                            .score(&instance, &candidate)
                            .is_none()
                    );
                }
                other => panic!("unexpected outcome for {pins:?}: {other:?}"),
            }
        }
    }
}

#[test]
fn the_fault_is_seeded_in_the_candidate_only_and_is_caught() {
    let instance = Instance::load_case();
    let faulty = CandidateScorer::faulty();

    // The trap: the only assignment where fault and contract disagree.
    let bad = candidate([false, false]); // both crates to Van 3
    assert_eq!(
        faulty.score(&instance, &bad),
        Some(0),
        "faulty build accepts at 0 min"
    );
    let report = judge(&instance, &bad);
    assert_eq!(
        report.violations.len(),
        1,
        "judge flags the false acceptance"
    );
    let violation = &report.violations[0];
    assert_eq!(
        violation.implicated.len(),
        2,
        "no unique guilty crate: both are named"
    );
    assert!(
        violation.constraint.contains("101 > 100"),
        "in the practitioner's terms: {}",
        violation.constraint
    );

    // Benchmark-only control: every pin that agrees on both sides hides the
    // fault — this is exactly what a regression over optima alone misses.
    for pins in [[true, true], [true, false], [false, true]] {
        let c = candidate(pins);
        assert_eq!(
            faulty.score(&instance, &c),
            CandidateScorer::corrected().score(&instance, &c),
            "fault is invisible under {pins:?}"
        );
    }

    // The corrected build agrees with the judge on all four.
    let corrected = CandidateScorer::corrected();
    for a in [true, false] {
        for b in [true, false] {
            let c = candidate([a, b]);
            let judged_feasible = judge(&instance, &c).violations.is_empty();
            assert_eq!(corrected.score(&instance, &c).is_some(), judged_feasible);
        }
    }
}

#[test]
fn equal_optimum_control_and_the_failed_pinned_plan() {
    // Equal-optimum control: the bad plan (both crates to Van 3) under the
    // honest row is infeasible; seeding the faulty row (van3 <= 2) makes it
    // "optimal at 0 min" — the optimum a benchmark-only pin would show.
    let mut job = fresh_job();
    let a2 = job.col_index("a2").unwrap();
    let a3 = job.col_index("a3").unwrap();
    let b2 = job.col_index("b2").unwrap();
    let b3 = job.col_index("b3").unwrap();
    job.pin_col(a2, 0.0).unwrap();
    job.pin_col(a3, 1.0).unwrap();
    job.pin_col(b2, 0.0).unwrap();
    job.pin_col(b3, 1.0).unwrap();
    let van3 = job.row_index("van3").unwrap();
    let inf = 1e30;
    // Original row: infeasible.
    job.change_row_bounds(van3, -inf, 1.0).unwrap();
    assert_eq!(job.run().unwrap(), Outcome::Infeasible);
    // Mutant row (the faulty side's bound): optimum 0 with proof.
    job.change_row_bounds(van3, -inf, 2.0).unwrap();
    let mutant = job.run().unwrap();
    let Outcome::Optimal {
        objective, bound, ..
    } = mutant
    else {
        panic!("mutant should solve");
    };
    assert_eq!(objective as u32, 0);
    assert!((bound - objective).abs() < 1e-8);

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
    assert_eq!(objective as u32, 6);
    assert!(
        (bound - objective).abs() < 1e-8,
        "restricted bound, not a global one"
    );
    let b2 = repair.col_index("b2").unwrap();
    assert!((values[b2] - 1.0).abs() < 1e-8, "C-101 moved to Van 2");
    let mut repaired = Candidate::default();
    repaired.assign("C-100", "van-3");
    repaired.assign("C-101", "van-2");
    assert!(
        judge(&Instance::load_case(), &repaired)
            .violations
            .is_empty()
    );
}
