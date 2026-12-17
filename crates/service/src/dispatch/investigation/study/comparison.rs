//! Compare only open observations, including the unattempted tail of a study.
use super::*;
use studio_project::paired::{Observation, summarize};

pub(super) fn compare(cmd: &Command, frozen: &Value) -> Result<Value> {
    let review = frozen["review"].as_str().ok_or_else(stale)?;
    if cmd.args["review"] != review {
        return Err(stale());
    }
    let study = &frozen["study"];
    let contract: Contract =
        serde_json::from_value(solver_contract(study["contract"].clone())).map_err(storage)?;
    let candidate = cmd.args["candidate"].as_str().ok_or_else(stale)?;
    if !contract.variants.iter().any(|name| name == candidate) {
        return Err(bad("Choose a variant from the frozen matrix"));
    }
    let coverage = &frozen["coverage"];
    let receipts = coverage["rows"].as_array().ok_or_else(stale)?;
    let mut rows = Vec::new();
    for (index, slot) in study["matrix"]
        .as_array()
        .ok_or_else(stale)?
        .iter()
        .enumerate()
    {
        let arm = slot["arm"].as_str().ok_or_else(stale)?;
        if arm != candidate && arm != contract.baseline && arm != contract.competitor {
            continue;
        }
        let receipt = receipts.get(index).unwrap_or(&Value::Null);
        let state = receipt["state"].as_str().unwrap_or("not_run");
        let seconds = |key: &str| receipt[key].as_u64().map(|us| us as f64 / 1_000_000.);
        rows.push(Observation {
            split: slot["split"].as_str().ok_or_else(stale)?.into(),
            case: slot["case"].as_str().ok_or_else(stale)?.into(),
            seed: serde_json::from_value(slot["seed"].clone()).map_err(storage)?,
            arm: arm.into(),
            state: state.into(),
            elapsed_s: seconds("elapsed_us"),
            cpu_s: seconds("cpu_us"),
            cost: receipt["cost"].as_i64(),
            credit: state == "valid",
        });
    }
    let mut comparisons = Vec::new();
    let mut regressions = Vec::new();
    for split in ["training", "protected"] {
        if split == "protected" && contract.protected.is_empty() {
            continue;
        }
        for baseline in contract.references() {
            let effect = summarize(
                &rows,
                split,
                baseline,
                candidate,
                contract.seeds.len(),
                contract.interval.unwrap_or(true),
            )
            .map_err(bad)?;
            if contract.guard_median.unwrap_or(true)
                && split == "protected"
                && baseline == &contract.baseline
            {
                regressions = effect["worse_medians"]
                    .as_array()
                    .ok_or_else(stale)?
                    .clone();
            }
            comparisons.push(effect);
        }
    }
    let promotion = if regressions.is_empty() {
        "inconclusive"
    } else {
        "rejected"
    };
    Ok(
        json!({"ok":true,"review":review,"candidate":candidate,"scope":"open","holdout_exposed":frozen["holdout_exposed"],
        "attempted":coverage["attempted"],"remaining_open":coverage["remaining_open"],
        "sealed":coverage["sealed"],"comparisons":comparisons,"promotion":promotion,"protected_regressions":regressions}),
    )
}
