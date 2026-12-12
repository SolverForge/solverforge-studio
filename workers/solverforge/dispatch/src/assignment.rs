//! Translate business IDs to the generated planning variable before analysis.
use crate::data::{default_demo_data, generate};
use crate::domain::Plan;
use solverforge::HardSoftScore;

pub fn fixed_plan(decisions: &[(&str, &str)]) -> Result<Plan, String> {
    let mut plan = generate(default_demo_data());
    for &(id, van) in decisions {
        let item = plan
            .crate_items
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(|| format!("unknown crate {id}"))?;
        let index = plan
            .vans
            .iter()
            .position(|v| v.id == van)
            .ok_or_else(|| format!("unknown van {van}"))?;
        if item.van_idx.replace(index).is_some() {
            return Err(format!("duplicate crate {id}"));
        }
    }
    if let Some(item) = plan.crate_items.iter().find(|c| c.van_idx.is_none()) {
        return Err(format!("missing crate {}", item.id));
    }
    Ok(plan)
}

pub fn evaluate(decisions: &[(&str, &str)]) -> Result<HardSoftScore, String> {
    Ok(solverforge::analyze(&fixed_plan(decisions)?).score)
}
