//! Only the frozen candidate can be compared on reserved cases.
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
    let reserved = &frozen["reserved"];
    let include = frozen["selection"]["candidate"] == candidate
        && reserved["attempted"].as_u64().unwrap_or(0) > 0;
    let mut rows = Vec::new();
    let mut phases = vec![(study, coverage)];
    if include {
        phases.push((reserved, reserved));
    }
    for (schedule, results) in phases {
        let receipts = results["rows"].as_array().ok_or_else(stale)?;
        for (index, slot) in schedule["matrix"]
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
                split: slot["split"].as_str().unwrap_or("reserved").into(),
                case: slot["case"].as_str().ok_or_else(stale)?.into(),
                seed: serde_json::from_value(slot["seed"].clone()).map_err(storage)?,
                arm: arm.into(),
                state: state.into(),
                elapsed_s: seconds("branch_us").or_else(|| seconds("elapsed_us")),
                cpu_s: seconds("cpu_us"),
                cost: receipt["cost"].as_i64(),
                credit: state == "valid",
            });
        }
    }
    let mut comparisons = Vec::new();
    let mut regressions = Vec::new();
    let mut lost_plans = Vec::new();
    let valid: BTreeSet<_> = rows
        .iter()
        .filter(|r| r.arm == contract.baseline && r.credit)
        .map(|r| (&r.split, &r.case, r.seed))
        .collect();
    for r in &rows {
        if r.arm == candidate
            && !r.credit
            && !matches!(r.state.as_str(), "not_run" | "reserved" | "unjudged")
            && valid.contains(&(&r.split, &r.case, r.seed))
        {
            lost_plans.push(json!({"case":r.case,"split":r.split,"seed":r.seed,"state":r.state}));
        }
    }
    for split in ["training", "protected", "reserved"] {
        if split == "reserved" && !include {
            continue;
        }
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
    let baseline_effect = |split: &str| {
        comparisons
            .iter()
            .find(|e| e["split"] == split && e["baseline"] == contract.baseline)
    };
    let complete = |effect: &Value| {
        effect["instances"].as_array().is_some_and(|cases| {
            !cases.is_empty() && cases.iter().all(|case| case["complete"] == true)
        })
    };
    let family = baseline_effect("training")
        .filter(|e| complete(e))
        .and_then(|e| e["median_percent"].as_f64());
    let reserved_upper = baseline_effect("reserved")
        .filter(|e| complete(e))
        .and_then(|e| e["instance_bootstrap_95"][1].as_f64());
    let protected =
        baseline_effect("protected").is_some_and(complete) && contract.guard_median.unwrap_or(true);
    let eligible = include
        && frozen["holdout_exposed"] == false
        && contract.seeds.len() >= 5
        && !contract._family.trim().is_empty()
        && protected
        && !contract.hybrid;
    let promotion = if !regressions.is_empty()
        || !lost_plans.is_empty()
        || (eligible && family.is_some_and(|p| p >= 0.))
    {
        "rejected"
    } else {
        "inconclusive"
    };
    // Local reserved files establish the measured effect, not independent custody.
    let local_pass = eligible
        && promotion != "rejected"
        && family.is_some_and(|p| p < 0.)
        && reserved_upper.is_some_and(|p| p < 0.);
    Ok(
        json!({"ok":true,"review":review,"candidate":candidate,"scope":if include {"open_and_reserved"} else {"open"},"holdout_exposed":frozen["holdout_exposed"],
        "attempted":coverage["attempted"],"remaining_open":coverage["remaining_open"],
        "promotion_checks":{"local_criteria_met":local_pass,"independence_verified":false,"family_median_percent":family,"protected_complete":protected,"reserved_upper_95_percent":reserved_upper},
        "sealed":coverage["sealed"],"comparisons":comparisons,"promotion":promotion,"lost_plans":lost_plans,"protected_regressions":regressions}),
    )
}
