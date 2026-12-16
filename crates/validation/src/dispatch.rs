//! Independent business checks for the two-crate dispatch fixture.
pub mod solution;
use studio_project::{Candidate, DecisionId, Severity, ValidationReport, Verdict, Violation};

/// A van in the business contract: capacity in crates, straight from the
/// practitioner's document — not from any solver.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Van {
    pub id: &'static str,
    pub start_load: u32,
    pub capacity: u32,
}

/// The trusted formulation, as facts (PLAN §6: keep the model as written).
#[derive(Clone, Copy, Debug)]
pub struct Instance {
    pub vans: [Van; 2],
    /// Extra crates to dispatch: (business id, crate count, minutes if sent
    /// with van 2 — van 3 carries them free in this case).
    pub crates: [(&'static str, u32, u32); 2],
}

impl Instance {
    /// The S02 case: Van 2 starts with 98, Van 3 with 99; both hold 100.
    pub fn load_case() -> Self {
        Self {
            vans: [
                Van {
                    id: "van-2",
                    start_load: 98,
                    capacity: 100,
                },
                Van {
                    id: "van-3",
                    start_load: 99,
                    capacity: 100,
                },
            ],
            crates: [("C-100", 1, 9), ("C-101", 1, 6)],
        }
    }
}

/// The independent judge: recount every van against the business contract.
/// It knows nothing about HiGHS or the candidate scorer.
pub fn judge(instance: &Instance, candidate: &Candidate) -> ValidationReport {
    let mut violations = Vec::new();
    let valid = candidate.assignments.len() == instance.crates.len()
        && candidate.unassigned.is_empty()
        && candidate.ordered.is_empty()
        && instance.crates.iter().all(|(id, _, _)| {
            candidate
                .assignments
                .get(&DecisionId((*id).into()))
                .is_some_and(|a| {
                    a.unit == "vehicle_id" && instance.vans.iter().any(|v| a.normalized == v.id)
                })
        })
        && candidate.pins.iter().all(|(id, value)| {
            candidate
                .assignments
                .get(id)
                .is_some_and(|a| &a.normalized == value)
        });
    if !valid {
        violations.push(Violation {
            constraint: "dispatch100 / dispatch101".into(),
            detail: "Assign each required crate to one known van and respect every pin".into(),
            implicated: Vec::new(),
            severity: Severity::Error,
        });
    }
    for van in &instance.vans {
        let mut load = van.start_load;
        let mut implicated = Vec::new();
        for (crate_id, extra, _) in &instance.crates {
            if candidate
                .assignments
                .get(&DecisionId((*crate_id).into()))
                .is_some_and(|a| a.normalized == van.id)
            {
                load += extra;
                implicated.push(DecisionId((*crate_id).to_owned()));
            }
        }
        if load > van.capacity {
            // With several contributors no unique guilty crate is claimed
            // (PLAN §2): both movers are named.
            violations.push(Violation {
                constraint: format!("{}: {} > {} crates", van.id, load, van.capacity),
                detail: format!(
                    "load {} exceeds capacity {}; contributors counted from the contract",
                    load, van.capacity
                ),
                implicated,
                severity: Severity::Error,
            });
        }
    }
    let verdict = if violations.is_empty() {
        Verdict::Pass
    } else {
        Verdict::Fail
    };
    ValidationReport {
        implementation_agreement: Verdict::Unknown,
        original_feasibility: Verdict::Unknown,
        domain_feasibility: verdict,
        violations,
    }
}
