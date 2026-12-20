use super::{Result, ServiceError, invalid};
use serde_json::{Value, json};
use studio_project::{Assignment, Candidate, DecisionId};

pub(super) fn plan(report: &Value, source: &str, locks: &Value) -> Result<Value> {
    let mut candidate = Candidate {
        schema_version: 1,
        instance_digest: source.into(),
        ..Default::default()
    };
    for entry in report["mapping"]["decisions"]
        .as_array()
        .ok_or_else(invalid)?
    {
        let id = DecisionId(entry["id"].as_str().ok_or_else(invalid)?.into());
        let value = entry["decoded"].as_str().ok_or_else(|| {
            ServiceError::new("unmapped", "The assignment does not decode exactly")
        })?;
        candidate.assignments.insert(
            id,
            Assignment {
                original: json!(value),
                normalized: json!(value),
                unit: entry["variable"].as_str().ok_or_else(invalid)?.into(),
            },
        );
    }
    for lock in locks.as_array().ok_or_else(invalid)? {
        let id = DecisionId(lock.as_str().ok_or_else(invalid)?.into());
        let value = candidate
            .assignments
            .get(&id)
            .ok_or_else(invalid)?
            .normalized
            .clone();
        if candidate.pins.insert(id, value).is_some() {
            return Err(invalid());
        }
    }
    Ok(
        json!({"candidate":candidate,"digest":candidate.signature(),"report":report,"objective":report["objective"]}),
    )
}

// Only link unambiguous declarations, never a mention in an expression or comment.
pub(super) fn locate_rows(model: &mut Value, source: &str, extension: &str) -> Result<()> {
    let mut locations = std::collections::HashMap::new();
    let mut in_rows = false;
    for (n, line) in source.lines().enumerate() {
        let line = line.trim();
        let label = if extension == "mps" {
            let mut fields = line.split_whitespace();
            match fields.next() {
                Some("ROWS") => {
                    in_rows = true;
                    None
                }
                Some("COLUMNS") => break,
                Some("L" | "G" | "E" | "N") if in_rows => fields.next(),
                _ => None,
            }
        } else {
            line.split_once(':').map(|(name, _)| name.trim())
        };
        if let Some(name) = label {
            locations
                .entry(name)
                .and_modify(|line| *line = None)
                .or_insert(Some(n + 1));
        }
    }
    for row in model["rows"].as_array_mut().ok_or_else(invalid)? {
        let name = row["name"].as_str().ok_or_else(invalid)?;
        row["line"] = json!(locations.get(name));
    }
    Ok(())
}
pub(super) fn changes(dossier: &Value, proposal: &Value) -> Result<Value> {
    let old = &dossier["parent"]["report"]["values"];
    let new = &proposal["plan"]["report"]["values"];
    let model = &dossier["original"];
    let mut columns = Vec::new();
    for (i, column) in model["columns"]
        .as_array()
        .ok_or_else(invalid)?
        .iter()
        .enumerate()
    {
        if old[i].as_f64() != new[i].as_f64() {
            columns.push(json!({"symbol":column["name"],"before":old[i],"after":new[i]}));
        }
    }
    if columns.is_empty() {
        return Err(invalid());
    }
    let mut rows = Vec::new();
    for (i, row) in model["rows"]
        .as_array()
        .ok_or_else(invalid)?
        .iter()
        .enumerate()
    {
        let before = &dossier["parent"]["report"]["activity"][i][0];
        let after = &proposal["plan"]["report"]["activity"][i][0];
        if before != after {
            let id = row["name"].as_str().ok_or_else(invalid)?;
            rows.push(json!({"id":id,"index":i,"line":row["line"],"before":before,"after":after}));
        }
    }
    Ok(json!({"columns":columns,"rows":rows}))
}
