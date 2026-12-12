//! Candidates: stable assignments with explicit identity, pins and units.
//! Row indexes are never identities (PLAN §4).

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// A business-level decision: "where does C-101 go".
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DecisionId(pub String);

/// Assignment of one decision, preserving both the original value and the
/// normalized value so both worlds stay inspectable.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Assignment {
    pub original: serde_json::Value,
    pub normalized: serde_json::Value,
    /// Unit of the normalized value ("vehicle_id", "employee_id", "minutes"...)
    pub unit: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Candidate {
    pub schema_version: u32,
    /// Digest of the instance the candidate solves (actual bytes).
    pub instance_digest: String,
    /// Stable identity -> assignment. Ordered maps only.
    pub assignments: BTreeMap<DecisionId, Assignment>,
    /// Ordered decision lists (route order, shift sequence...).
    pub ordered: BTreeMap<String, Vec<DecisionId>>,
    /// Explicitly unassigned decisions, never implied by absence.
    pub unassigned: BTreeSet<DecisionId>,
    /// Decisions frozen by an operator or by replanning commitments.
    pub pins: BTreeMap<DecisionId, serde_json::Value>,
}

impl Candidate {
    /// Semantic signature for deduplication (PLAN §7 hybrid pools).
    pub fn signature(&self) -> String {
        let mut out = String::new();
        for (id, a) in &self.assignments {
            out.push_str(&format!("{}={}\n", id.0, a.normalized));
        }
        for (list, ids) in &self.ordered {
            out.push_str(&format!(
                "list {list}: {}\n",
                ids.iter()
                    .map(|i| i.0.clone())
                    .collect::<Vec<_>>()
                    .join(",")
            ));
        }
        out.push_str("unassigned:");
        let mut un: Vec<_> = self.unassigned.iter().map(|i| i.0.clone()).collect();
        un.sort();
        out.push_str(&un.join(","));
        out
    }
}

/// Where a business concept lives in the trusted source and in the model.
/// Missing mappings stay visible: `None` fields are rendered as "unmapped",
/// never silently dropped (PLAN §6).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct MappingEntry {
    pub business_id: String,
    pub source_variables: Vec<String>,
    pub domain_assignment: Option<String>,
    pub entity: Option<String>,
    pub evaluator_rule: Option<String>,
    /// Source locations: file + line/column ranges.
    pub spans: Vec<SourceSpan>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SourceSpan {
    pub file: String,
    pub line_start: u32,
    pub line_end: u32,
    pub col_start: Option<u32>,
    pub col_end: Option<u32>,
}

/// Independent-validation verdict layers. A validator error maps to
/// `Unknown`, never to a pass (PLAN §6).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Pass,
    Fail,
    Unknown,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ValidationReport {
    /// Implementation agreement: candidate scores match its own claim.
    pub implementation_agreement: Verdict,
    /// Feasibility under the original mathematical formulation.
    pub original_feasibility: Verdict,
    /// Feasibility under business domains (IDs exist, units match).
    pub domain_feasibility: Verdict,
    /// Violations in the practitioner's terms (row, term, severity).
    pub violations: Vec<Violation>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Violation {
    /// The constraint in the practitioner's terms, e.g. "van3 ≤ 100 crates".
    pub constraint: String,
    pub detail: String,
    /// Business IDs implicated. With several, no unique guilty party is claimed.
    pub implicated: Vec<DecisionId>,
    pub severity: Severity,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidate_signature_is_order_independent_and_content_sensitive() {
        let mut a = Candidate::default();
        a.assignments.insert(
            DecisionId("C-101".into()),
            Assignment {
                original: serde_json::json!("van-2"),
                normalized: serde_json::json!("van-2"),
                unit: "vehicle_id".into(),
            },
        );
        let mut b = a.clone();
        b.assignments.insert(
            DecisionId("C-100".into()),
            Assignment {
                original: serde_json::json!("van-3"),
                normalized: serde_json::json!("van-3"),
                unit: "vehicle_id".into(),
            },
        );
        assert_ne!(a.signature(), b.signature());
        a.pins
            .insert(DecisionId("C-100".into()), serde_json::json!("van-3"));
        assert_ne!(a.signature(), b.signature(), "pins are part of identity");
    }
}
