//! Explicit, source-bound one-hot decisions. Coverage is not a business verdict.
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Mapping {
    schema: String,
    source_sha256: String,
    units: Option<String>,
    capacity: Option<Value>,
    #[serde(rename = "initial_assignments")]
    _initial_assignments: Option<Vec<Value>>,
    #[serde(default)]
    assumptions: Vec<String>,
    #[serde(default)]
    auxiliaries: Vec<String>,
    decisions: Vec<Decision>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Decision {
    id: String,
    entity: String,
    variable: String,
    rule: String,
    row: String,
    line: usize,
    #[serde(default)]
    continuous: bool,
    choices: Vec<Choice>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Choice {
    value: String,
    column: String,
}

pub fn encode(table: &Value, assignments: &Value) -> Result<Value, String> {
    let requested = assignments
        .as_array()
        .filter(|a| !a.is_empty())
        .ok_or("Expected domain assignments")?;
    let entries = table["decisions"].as_array().ok_or("Missing mapping")?;
    let mut pins = json!({});
    let mut seen = HashSet::new();
    for pair in requested {
        let id = pair["id"].as_str().ok_or("Missing decision ID")?;
        if !seen.insert(id) {
            return Err(format!("Duplicate decision {id}"));
        }
        let d = entries
            .iter()
            .find(|d| d["id"] == id)
            .ok_or_else(|| format!("Unmapped decision {id}"))?;
        let choices = d["choices"].as_array().ok_or("Missing choices")?;
        if !choices.iter().any(|c| c["value"] == pair["value"]) {
            return Err(format!("Unknown value for {id}"));
        }
        for choice in choices {
            pins[choice["index"].to_string()] = json!(u8::from(choice["value"] == pair["value"]));
        }
    }
    Ok(pins)
}

/// Replace all mapped choices without optimizing or inferring auxiliary values.
pub fn correct(table: &Value, decisions: &Value, base: &Value) -> Result<Value, String> {
    let pins = encode(table, decisions)?;
    let mut values = base
        .as_array()
        .ok_or("Missing original assignment")?
        .clone();
    let fixed = pins.as_object().ok_or("Missing choices")?;
    if table["unmapped"] != json!([])
        || fixed.len()
            + table["auxiliaries"]
                .as_array()
                .ok_or("Missing auxiliaries")?
                .len()
            != values.len()
        || decisions.as_array().map(Vec::len) != table["decisions"].as_array().map(Vec::len)
        || values.iter().any(|v| !v.is_number())
    {
        return Err("Choose every decision and retain all auxiliary values".into());
    }
    for (i, value) in values.iter_mut().enumerate() {
        if let Some(choice) = fixed.get(&i.to_string()) {
            *value = choice.clone();
        }
    }
    Ok(Value::Array(values))
}

fn index(items: &[Value]) -> HashMap<&str, Option<usize>> {
    let mut names = HashMap::new();
    for (i, item) in items.iter().enumerate() {
        if let Some(name) = item["name"].as_str().filter(|s| !s.trim().is_empty()) {
            names
                .entry(name)
                .and_modify(|id| *id = None)
                .or_insert(Some(i));
        }
    }
    names
}

pub fn project(bytes: &[u8], source: &[u8], result: &Value) -> Result<Value, String> {
    let m: Mapping = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if m.schema != "studio-one-hot/1" || result["digest"] != m.source_sha256 {
        return Err("Mapping schema or source digest mismatch".into());
    }
    let report = &result["report"];
    let cols = report["columns"]
        .as_array()
        .ok_or("Missing source columns")?;
    let rows = report["rows"].as_array().ok_or("Missing source rows")?;
    let columns = index(cols);
    let constraints = index(rows);
    let lines = std::str::from_utf8(source)
        .map_err(|e| e.to_string())?
        .lines()
        .collect::<Vec<_>>();
    let mut used = HashSet::new();
    let mut resolve = |name: &str| {
        let i = columns
            .get(name)
            .copied()
            .flatten()
            .ok_or_else(|| format!("Unknown or ambiguous column {name}"))?;
        if !used.insert(i) {
            return Err(format!("Column {name} has multiple owners"));
        }
        Ok(i)
    };
    for name in &m.auxiliaries {
        resolve(name)?;
    }
    let mut ids = HashSet::new();
    let mut targets = HashSet::new();
    let mut entries = Vec::new();
    let values = report["values"].as_array();
    if values.is_some_and(|x| x.len() != cols.len()) {
        return Err("Assignment dimension does not match the formulation".into());
    }
    for d in &m.decisions {
        if [&d.id, &d.entity, &d.variable, &d.rule, &d.row]
            .iter()
            .any(|s| s.trim().is_empty())
            || !ids.insert(&d.id)
            || !targets.insert((&d.entity, &d.variable))
            || d.choices.is_empty()
        {
            return Err(format!("Incomplete or repeated decision {}", d.id));
        }
        let line = lines
            .get(d.line.checked_sub(1).ok_or("Lines start at 1")?)
            .ok_or("Source line out of range")?;
        if !line
            .split(|c: char| c.is_whitespace() || c == ':')
            .any(|s| s == d.row)
        {
            return Err(format!("{} is absent from line {}", d.row, d.line));
        }
        let row = constraints
            .get(d.row.as_str())
            .copied()
            .flatten()
            .ok_or_else(|| format!("Unknown or ambiguous row {}", d.row))?;
        let r = &rows[row];
        let mut terms = HashSet::new();
        let mut labels = HashSet::new();
        let mut choices = Vec::new();
        let mut selected = None;
        let mut exact = true;
        for choice in &d.choices {
            let i = resolve(&choice.column)?;
            if choice.value.trim().is_empty()
                || !labels.insert(&choice.value)
                || cols[i]["integer"] != !d.continuous
                || cols[i]["lower"].as_f64() != Some(0.)
                || !(cols[i]["upper"].as_f64() == Some(1.)
                    || (d.continuous && cols[i]["upper"].is_null()))
            {
                let kind = if d.continuous {
                    "nonnegative continuous"
                } else {
                    "binary"
                };
                return Err(format!("Expected distinct {kind} choices for {}", d.id));
            }
            terms.insert(i);
            choices.push(json!({"value":choice.value,"column":choice.column,"index":i}));
            if let Some(x) = values {
                match x[i].as_f64() {
                    Some(1.) if selected.is_none() => selected = Some(&choice.value),
                    Some(0.) => (),
                    _ => exact = false,
                }
            }
        }
        if r["lower"].as_f64() != Some(1.)
            || r["upper"].as_f64() != Some(1.)
            || !r["terms"].as_array().is_some_and(|ts| {
                ts.iter().all(|t| {
                    t[1].as_f64() == Some(1.)
                        && t[0].as_u64().is_some_and(|i| terms.remove(&(i as usize)))
                }) && terms.is_empty()
            })
        {
            return Err(format!(
                "{} does not enforce exactly one of the declared columns",
                d.row
            ));
        }
        let decoded = selected.filter(|_| exact);
        let round_trip = values.map(|x| {
            decoded.is_some_and(|label| {
                choices.iter().all(|c| {
                    let i = c["index"].as_u64().unwrap() as usize;
                    x[i].as_f64() == Some(if c["value"] == *label { 1. } else { 0. })
                })
            })
        });
        let mut entry = json!({"id":d.id,"entity":d.entity,"variable":d.variable,"rule":d.rule,"row":row,"line":d.line,"choices":choices,"decoded":decoded,"round_trip":round_trip});
        // A unit-sum row bounds nonnegative columns by one. It does not
        // imply integrality: only an exact one-hot vector decodes above.
        if d.continuous {
            entry["continuous"] = json!(true);
        }
        entries.push(entry);
    }
    let unmapped: Vec<_> = (0..cols.len()).filter(|i| !used.contains(i)).collect();
    Ok(
        json!({"decisions":entries,"capacity":m.capacity,"units":m.units.filter(|s|!s.trim().is_empty()),"assumptions":m.assumptions,"auxiliaries":m.auxiliaries,"unmapped":unmapped}),
    )
}
