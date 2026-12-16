//! Validate the fixed dispatch case independently of SolverForge's score.
use super::{Instance, judge};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use studio_project::{Assignment, Candidate, DecisionId, Verdict};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    vans: [Van; 2],
    crate_items: [Item; 2],
    score: Score,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Van {
    id: String,
    name: String,
    start_load: u32,
    capacity: u32,
    slot: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    id: String,
    minutes: u32,
    pinned: bool,
    van_idx: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Score {
    hard: i64,
    soft: i64,
}

pub fn check(
    bytes: &[u8],
    pinned: bool,
    source: &[u8],
) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    if bytes.len() > 65536 {
        return Err("plan exceeds 64 KiB".into());
    }
    let plan: Plan = serde_json::from_slice(bytes)?;
    let instance = Instance::load_case();
    let mut candidate = Candidate {
        schema_version: 1,
        instance_digest: format!("{:x}", Sha256::digest(source)),
        ..Default::default()
    };
    for (slot, (van, fact)) in plan.vans.iter().zip(instance.vans).enumerate() {
        if van.id != fact.id
            || van.name != format!("Van {}", slot + 2)
            || van.slot != slot
            || van.start_load != fact.start_load
            || van.capacity != fact.capacity
        {
            return Err("van facts differ from load.lp".into());
        }
    }
    if pinned {
        candidate
            .pins
            .insert(DecisionId("C-101".into()), "van-2".into());
    }
    let mut minutes = 0;
    for item in plan.crate_items {
        let (_, _, cost) = instance
            .crates
            .iter()
            .find(|c| c.0 == item.id)
            .ok_or("unknown crate")?;
        let id = DecisionId(item.id);
        if item.minutes != *cost || item.pinned != candidate.pins.contains_key(&id) {
            return Err("crate cost or pin changed".into());
        }
        let van = plan.vans.get(item.van_idx).ok_or("unknown van index")?;
        if van.id == "van-2" {
            minutes += cost;
        }
        let assignment = Assignment {
            original: van.id.clone().into(),
            normalized: van.id.clone().into(),
            unit: "vehicle_id".into(),
        };
        if candidate.assignments.insert(id, assignment).is_some() {
            return Err("duplicate crate".into());
        }
    }
    let report = judge(&instance, &candidate);
    let valid = report.domain_feasibility == Verdict::Pass
        && plan.score.hard == 0
        && plan.score.soft == -i64::from(minutes);
    Ok(serde_json::json!({"valid":valid,"candidate":candidate,"minutes":minutes,"report":report}))
}
