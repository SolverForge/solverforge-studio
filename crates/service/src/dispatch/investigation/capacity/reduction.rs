//! Project one checked business failure, preserving its original assignment.
use serde_json::{Value, json};
use std::collections::HashSet;

fn failure(check: &Value) -> Option<(&'static str, &Value)> {
    for rule in ["geometry", "separation"] {
        if let Some(issue) = check[rule]["issues"].get(0) {
            return Some((rule, issue));
        }
    }
    check["resources"]
        .as_array()?
        .iter()
        .find(|row| row["load"].as_u64() > row["capacity"].as_u64())
        .map(|r| ("capacity", r))
}

pub(in crate::dispatch::investigation) fn reproduce(table: &Value, check: &Value) -> Option<Value> {
    let (rule, issue) = failure(check)?;
    let resource = issue["bin"]
        .as_str()
        .or_else(|| issue["resource"].as_str())
        .or_else(|| issue["id"].as_str())?;
    let mut ids = HashSet::new();
    if let Some(id) = issue["outside"].as_str() {
        ids.insert(id);
    } else {
        let members = issue["overlap"]
            .as_array()
            .or_else(|| issue["pair"].as_array())
            .or_else(|| issue["contributors"].as_array())?;
        for member in members {
            ids.insert(member.as_str()?);
        }
    }
    // An overloaded starting inventory may have no decisions. Don't invent one.
    if ids.is_empty() {
        return None;
    }
    let keep = |item: &Value| item["id"].as_str().is_some_and(|id| ids.contains(id));
    let original = &table["capacity"];
    let bin = original["resources"]
        .as_array()?
        .iter()
        .find(|r| r["id"] == resource)?;
    let demands: Vec<_> = original["demands"]
        .as_array()?
        .iter()
        .filter(|d| keep(d))
        .collect();
    let mut contract = json!({"unit":original["unit"],"resources":[bin],"demands":demands});
    match rule {
        "geometry" => {
            let geometry = &original["geometry"];
            let boxes: serde_json::Map<_, _> = ids
                .iter()
                .map(|&id| (id.to_owned(), json!(geometry["boxes"][id])))
                .collect();
            contract["geometry"] = json!({"unit":geometry["unit"],"bins":{(resource):geometry["bins"][resource]},"boxes":boxes});
        }
        "separation" => contract["forbidden_pairs"] = json!([issue["pair"]]),
        _ => (),
    }
    let mut decisions = Vec::new();
    for decision in table["decisions"].as_array()?.iter().filter(|d| keep(d)) {
        let mut entry = json!(decision);
        entry["choices"]
            .as_array_mut()?
            .retain(|c| c["value"] == resource);
        decisions.push(entry);
    }
    let input = json!({"capacity":contract,"decisions":decisions,"unmapped":[]});
    let replay = super::recount(&input, true).ok()?;
    if failure(&replay)? != (rule, issue) {
        return None;
    }
    Some(json!({"rule":rule,"resource":resource,"input":input,"replay":replay}))
}
