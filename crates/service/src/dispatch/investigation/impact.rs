//! Compare a fixed mathematical assignment, never infer a business mapping.
use super::{Result, ServiceError};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn incompatible() -> ServiceError {
    ServiceError::new(
        "incompatible_columns",
        "Comparison requires the same complete set of uniquely named columns",
    )
}

fn columns(report: &Value) -> Result<BTreeMap<&str, usize>> {
    let mut names = BTreeMap::new();
    for (i, col) in report["columns"]
        .as_array()
        .ok_or_else(incompatible)?
        .iter()
        .enumerate()
    {
        let name = col["name"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(incompatible)?;
        if names.insert(name, i).is_some() {
            return Err(incompatible());
        }
    }
    Ok(names)
}

pub(super) fn project(before: &Value, after: &Value) -> Result<Value> {
    let old = columns(before)?;
    let new = columns(after)?;
    let values = before["values"].as_array().ok_or_else(incompatible)?;
    if old.is_empty() || old.len() != new.len() || old.len() != values.len() {
        return Err(incompatible());
    }
    let mut ordered = vec![0.; new.len()];
    for (name, index) in new {
        let source = *old.get(name).ok_or_else(incompatible)?;
        ordered[index] = values[source].as_f64().ok_or_else(incompatible)?;
    }
    Ok(json!(ordered))
}

pub(super) fn summary(artifact: &str, old: &Value, current: &Value) -> Value {
    let before = &old["report"];
    let after = &current["report"];
    json!({"artifact":artifact,"revision":old["revision"],"source":old["digest"],
        "before":before["status"],"after":after["status"],
        "previous_objective":before["objective"],"objective":after["objective"],
        "previous_sense":before["sense"],"sense":after["sense"],
        "previous_violations":before["check"]["violations"],
        "previous_domain_verdict":before["domain_verdict"],
        "reordered":before["columns"].as_array().into_iter().flatten().zip(after["columns"].as_array().into_iter().flatten()).any(|(a,b)|a["name"]!=b["name"])})
}
