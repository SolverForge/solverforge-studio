//! Recount declared business quantities independently of matrix coefficients.
mod geometry;
pub(super) mod reduction;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Contract {
    unit: String,
    resources: Vec<Resource>,
    demands: Vec<Demand>,
    #[serde(default)]
    forbidden_pairs: Vec<[String; 2]>,
    geometry: Option<geometry::Geometry>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Resource {
    id: String,
    initial: u32,
    capacity: u32,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Demand {
    id: String,
    quantity: u32,
}

pub(super) fn recount(table: &Value, reviewed: bool) -> Result<Value, &'static str> {
    let contract: Contract = serde_json::from_value(json!(table["capacity"]))
        .map_err(|_| "Invalid capacity contract")?;
    if contract.unit.trim().is_empty()
        || contract.resources.is_empty()
        || contract.demands.is_empty()
    {
        return Err("Capacity requires units, resources and demands");
    }
    let mut loads = BTreeMap::new();
    for r in &contract.resources {
        if r.id.trim().is_empty()
            || loads
                .insert(r.id.as_str(), (r.initial, r.capacity, Vec::new()))
                .is_some()
        {
            return Err("Missing or duplicate resource");
        }
    }
    let entries = table["decisions"].as_array().ok_or("Missing decisions")?;
    let mut quantities = BTreeMap::new();
    for d in &contract.demands {
        if d.id.trim().is_empty() || quantities.insert(d.id.as_str(), d.quantity).is_some() {
            return Err("Missing or duplicate demand");
        }
    }
    if !table["unmapped"].as_array().is_some_and(Vec::is_empty) || quantities.len() != entries.len()
    {
        return Err("Capacity requires a complete decision mapping");
    }
    let mut pairs = HashSet::new();
    for [a, b] in &contract.forbidden_pairs {
        if a == b
            || !quantities.contains_key(a.as_str())
            || !quantities.contains_key(b.as_str())
            || !pairs.insert((a.min(b), a.max(b)))
        {
            return Err("Expected distinct, known decisions in each unique forbidden pair");
        }
    }
    let mut assigned = BTreeMap::new();
    for entry in entries {
        let id = entry["id"].as_str().ok_or("Missing decision")?;
        let quantity = quantities.get(id).ok_or("Unknown demand")?;
        let selected = entry["decoded"]
            .as_str()
            .filter(|_| entry["round_trip"] == true);
        if assigned.insert(id, selected).is_some()
            || !entry["choices"].as_array().is_some_and(|choices| {
                choices
                    .iter()
                    .all(|c| c["value"].as_str().is_some_and(|v| loads.contains_key(v)))
            })
        {
            return Err("Repeated decision or unknown resource");
        }
        if !reviewed {
            continue;
        }
        let resource =
            selected.ok_or("Every decision must select exactly one resource without rounding")?;
        let (load, _, contributors) = loads.get_mut(resource).ok_or("Unknown resource")?;
        *load = load
            .checked_add(*quantity)
            .ok_or("Capacity count overflow")?;
        contributors.push(id);
    }
    if let Some(geometry) = &contract.geometry {
        geometry.validate(&contract)?;
    }
    if !reviewed {
        return Ok(json!({"verdict":"unknown"}));
    }
    let mut failed = false;
    let mut rows: Vec<_> = loads
        .into_iter()
        .map(|(id, (load, capacity, contributors))| {
            failed |= load > capacity;
            json!({"id":id,"load":load,"capacity":capacity,"contributors":contributors})
        })
        .collect();
    let mut result = json!({"unit":contract.unit,"verdict":if failed {"fail"} else {"pass"}});
    if !contract.forbidden_pairs.is_empty() {
        let mut issues = Vec::new();
        for [a, b] in &contract.forbidden_pairs {
            let resource = assigned[a.as_str()];
            if resource == assigned[b.as_str()] {
                issues.push(json!({"resource":resource,"pair":[a,b]}));
            }
        }
        result["separation"] =
            json!({"verdict":if issues.is_empty(){"pass"}else{"fail"},"issues":issues});
    }
    if let Some(geometry) = contract.geometry {
        result["geometry"] = geometry.inspect(&mut rows)?;
    }
    result["resources"] = Value::Array(rows);
    Ok(result)
}
