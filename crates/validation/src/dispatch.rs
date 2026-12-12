//! The dispatch instance in the practitioner's terms, the independent judge,
//! and the candidate side with the seeded capacity fault.

use std::collections::BTreeMap;
use studio_project::{Assignment, DecisionId, Severity, ValidationReport, Verdict, Violation};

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

    /// The candidate's claimed cost in the business's own units.
    pub fn claimed_minutes(&self, candidate: &Candidate) -> u32 {
        self.crates
            .iter()
            .filter(|(id, _, _)| candidate.van_for(id) == Some("van-2"))
            .map(|(_, crates, minutes)| crates * minutes)
            .sum()
    }
}

/// A dispatch candidate: where each crate goes. Stable business IDs, never
/// row indexes (PLAN §4).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Candidate {
    pub assignment: BTreeMap<String, String>,
}

impl Candidate {
    pub fn assign(&mut self, crate_id: &str, van_id: &str) {
        self.assignment
            .insert(crate_id.to_owned(), van_id.to_owned());
    }

    fn van_for(&self, crate_id: &str) -> Option<&str> {
        self.assignment.get(crate_id).map(String::as_str)
    }

    /// Project into the shared record type with original and normalized
    /// values preserved.
    pub fn to_record(&self) -> studio_project::Candidate {
        let mut record = studio_project::Candidate::default();
        for (crate_id, van_id) in &self.assignment {
            record.assignments.insert(
                DecisionId(crate_id.clone()),
                Assignment {
                    original: serde_json::json!(van_id),
                    normalized: serde_json::json!(van_id),
                    unit: "vehicle_id".into(),
                },
            );
        }
        record
    }
}

/// The candidate-side scorer. `van3_capacity` is the seeded fault: the S02
/// faulty implementation permits two extra crates on Van 3 while every
/// benchmark agreeable pin hides it (PLAN §2).
#[derive(Clone, Copy, Debug)]
pub struct CandidateScorer {
    pub van3_capacity: u32,
}

impl CandidateScorer {
    /// The implementation as shipped before the fix.
    pub fn faulty() -> Self {
        Self { van3_capacity: 2 }
    }

    /// The corrected implementation.
    pub fn corrected() -> Self {
        Self { van3_capacity: 1 }
    }

    /// Score a candidate. Returns None when the scorer deems it infeasible.
    /// Van 2 follows the contract exactly; Van 3 carries the seeded slack
    /// (`van3_capacity` extra crates permitted beyond the contract).
    pub fn score(&self, instance: &Instance, candidate: &Candidate) -> Option<u32> {
        let mut loads: BTreeMap<&str, u32> =
            instance.vans.iter().map(|v| (v.id, v.start_load)).collect();
        for (id, van) in &candidate.assignment {
            let add = instance
                .crates
                .iter()
                .find(|(cid, _, _)| cid == id)
                .map(|(_, c, _)| *c)
                .unwrap_or(0);
            *loads.get_mut(van.as_str())? += add;
        }
        let [van2, van3] = instance.vans;
        if loads["van-2"] > van2.capacity {
            return None;
        }
        if loads["van-3"] > van3.start_load + self.van3_capacity {
            return None;
        }
        Some(instance.claimed_minutes(candidate))
    }
}

/// The independent judge: recount every van against the business contract.
/// It knows nothing about HiGHS or the candidate scorer.
pub fn judge(instance: &Instance, candidate: &Candidate) -> ValidationReport {
    let mut violations = Vec::new();
    for van in &instance.vans {
        let mut load = van.start_load;
        let mut implicated = Vec::new();
        for (crate_id, extra, _) in &instance.crates {
            if candidate.van_for(crate_id) == Some(van.id) {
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
        implementation_agreement: verdict,
        original_feasibility: verdict,
        domain_feasibility: verdict,
        violations,
    }
}
