//! Source-bound checks and single-decision neighborhoods. Only HiGHS chooses a repair.
use crate::{capacity, formulation, one_hot};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{error::Error, path::Path};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct Snapshot<'a> {
    path: &'a Path,
    source: Vec<u8>,
    digest: String,
    mapping: &'a [u8],
}

impl Snapshot<'_> {
    fn project(&self, report: &Value) -> Result<Value> {
        let result = json!({"digest":self.digest,"report":report});
        Ok(one_hot::project(self.mapping, &self.source, &result)?)
    }

    fn checked(&self, report: &Value) -> Result<Value> {
        let table = self.project(report)?;
        let check = &report["check"];
        let mut violations = Vec::new();
        for issue in check["violations"].as_array().into_iter().flatten() {
            let row = issue["row"].as_u64().map(|i| &report["rows"][i as usize]);
            let column = issue["column"]
                .as_u64()
                .map(|i| &report["columns"][i as usize]);
            let (name, quantity, limit) = if let Some(r) = row {
                let x = &issue["activity"];
                let side = if x.as_f64() < r["lower"].as_f64() {
                    "lower"
                } else {
                    "upper"
                };
                (&r["name"], x, &r[side])
            } else if let Some(c) = column {
                let x = &report["values"][issue["column"].as_u64().unwrap() as usize];
                let side = if x.as_f64() < c["lower"].as_f64() {
                    "lower"
                } else {
                    "upper"
                };
                (
                    &c["name"],
                    x,
                    if issue.get("fractional").is_some() {
                        &Value::Null
                    } else {
                        &c[side]
                    },
                )
            } else {
                (&Value::Null, &issue["reported"], &issue["reconstructed"])
            };
            let contributors: Vec<_> = table["decisions"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|d| {
                    d["choices"].as_array().unwrap().iter().any(|choice| {
                        let i = &choice["index"];
                        issue["column"] == *i
                            || row.is_some_and(|r| {
                                r["terms"].as_array().unwrap().iter().any(|t| {
                                    t[0] == *i
                                        && report["values"][i.as_u64().unwrap() as usize].as_f64()
                                            != Some(0.)
                                })
                            })
                    })
                })
                .map(|d| &d["id"])
                .collect();
            violations.push(json!({"constraint":name,"contributors":contributors,"row":issue["row"],"quantity":quantity,"limit":limit,"detail":issue}));
        }
        let mut domain = "unknown";
        let mut recount = Value::Null;
        if !table["capacity"].is_null() && table["unmapped"] == json!([]) {
            capacity::recount(&table, false)?;
            if report["values"].is_array()
                && table["decisions"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|d| d["round_trip"] == true)
            {
                recount = capacity::recount(&table, true)?;
                domain = "pass";
                for r in recount["resources"].as_array().unwrap() {
                    if r["load"].as_u64() > r["capacity"].as_u64() {
                        domain = "fail";
                        violations.push(json!({"constraint":"capacity","resource":r["id"],"contributors":r["contributors"],"row":null,"quantity":r["load"],"limit":r["capacity"]}));
                    }
                }
                for rule in ["separation", "geometry"] {
                    for issue in recount[rule]["issues"].as_array().into_iter().flatten() {
                        domain = "fail";
                        let ids = issue
                            .get("pair")
                            .or_else(|| issue.get("overlap"))
                            .cloned()
                            .unwrap_or_else(|| json!([issue["outside"]]));
                        violations.push(json!({"constraint":rule,"contributors":ids,"row":null,"quantity":null,"limit":null,"detail":issue}));
                    }
                }
            }
        }
        let original = match check["feasible"].as_bool() {
            Some(true) => "pass",
            Some(false) => "fail",
            None => "unknown",
        };
        Ok(
            json!({"original_feasibility":original,"domain_feasibility":domain,"violations":violations,
            "unmapped":table["unmapped"],"mapping":table,"capacity_check":recount,"status":report["status"],
            "activity":report["residuals"]["activity_and_violation"],"values":report["values"],"objective":report["objective"]}),
        )
    }

    fn repair(&self, table: &Value, item: &Value) -> Result<Value> {
        let mut pins = json!({});
        // With all other decisions locked, business feasibility is a unary
        // restriction on the remaining choice. HiGHS optimizes over that domain.
        let mut trial = table.clone();
        for (index, decision) in table["decisions"].as_array().unwrap().iter().enumerate() {
            for choice in decision["choices"].as_array().unwrap() {
                let selected = choice["value"] == decision["decoded"];
                if decision["id"] != item["id"] {
                    pins[choice["index"].to_string()] = json!(u8::from(selected));
                } else {
                    trial["decisions"][index]["decoded"] = choice["value"].clone();
                    let counts = capacity::recount(&trial, true)?;
                    if selected
                        || counts["verdict"] != "pass"
                        || counts["geometry"]["verdict"] == "fail"
                        || counts["separation"]["verdict"] == "fail"
                    {
                        pins[choice["index"].to_string()] = json!(0);
                    }
                }
            }
        }
        let completion = formulation::review(self.path, &json!({"mode":"completion","pins":pins}))?;
        let mut result = json!({"status":completion["status"],"restricted_bound":completion["bound"],"pins":pins});
        if completion["values"].is_array() && completion["status"] != "numeric_failure" {
            let audit = formulation::review(
                self.path,
                &json!({"mode":"check","values":completion["values"],"claimed":completion["objective"]}),
            )?;
            let checked = self.checked(&audit)?;
            if audit["check"]["consistent"] == true && checked["domain_feasibility"] == "pass" {
                let moved = checked["mapping"]["decisions"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|d| d["id"] == item["id"])
                    .ok_or("Missing repaired decision")?;
                result["destination"] = moved["decoded"].clone();
            }
            result["check"] = checked;
        }
        Ok(result)
    }
}

/// Evaluate an experiment output, fixing every business decision. Only declared
/// auxiliary columns may be completed, and their optimum must be certified.
pub fn experiment(
    path: &Path,
    mapping: &[u8],
    assignments: &Value,
    variable: &str,
) -> Result<Value> {
    let source = std::fs::read(path)?;
    let digest = format!("{:x}", Sha256::digest(&source));
    let snapshot = Snapshot {
        path,
        source,
        digest,
        mapping,
    };
    let original = formulation::review(path, &json!({"mode":"inspect"}))?;
    let table = snapshot.project(&original)?;
    let entries = table["decisions"].as_array().ok_or("Missing mapping")?;
    if table["unmapped"] != json!([])
        || variable.is_empty()
        || entries.iter().any(|d| d["variable"] != variable)
        || assignments.as_array().map(Vec::len) != Some(entries.len())
    {
        return Err("The plan must cover every mapped decision".into());
    }
    let auxiliary = table["auxiliaries"] != json!([]);
    let values = if auxiliary {
        let pins = one_hot::encode(&table, assignments)?;
        let completed = formulation::review(path, &json!({"mode":"completion","pins":pins}))?;
        if completed["status"] == "infeasible" {
            if std::fs::read(path)? != snapshot.source {
                return Err("Source changed during check".into());
            }
            return Ok(
                json!({"digest":snapshot.digest,"sense":original["sense"],"auxiliary_completion":true,
                "original_feasibility":"fail","domain_feasibility":"unknown","objective":null}),
            );
        }
        if completed["status"] != "optimal" || completed["check"]["consistent"] != true {
            return Err("Auxiliary completion was not certified".into());
        }
        completed["values"].clone()
    } else {
        let count = original["columns"]
            .as_array()
            .ok_or("Missing columns")?
            .len();
        one_hot::correct(&table, assignments, &json!(vec![0; count]))?
    };
    let audit = formulation::review(path, &json!({"mode":"check","values":values}))?;
    let checked = snapshot.checked(&audit)?;
    if std::fs::read(path)? != snapshot.source {
        return Err("Source changed during check".into());
    }
    Ok(
        json!({"digest":snapshot.digest,"sense":original["sense"],"auxiliary_completion":auxiliary,
        "original_feasibility":checked["original_feasibility"],"domain_feasibility":checked["domain_feasibility"],
        "objective":checked["objective"],"violations":checked["violations"]}),
    )
}

/// Check a complete assignment, or the original optimum when none is supplied.
pub fn inspect(path: &Path, mapping: &[u8], request: &Value) -> Result<Value> {
    evaluate(path, mapping, request, true)
}

/// Recheck a supplied candidate without searching every repair neighborhood.
pub fn recheck(path: &Path, mapping: &[u8], request: &Value) -> Result<Value> {
    if request.get("values").is_none() && request.get("assignments").is_none() {
        return Err("Expected assignments or values".into());
    }
    evaluate(path, mapping, request, false)
}

fn evaluate(path: &Path, mapping: &[u8], request: &Value, repair: bool) -> Result<Value> {
    let source = std::fs::read(path)?;
    let digest = format!("{:x}", Sha256::digest(&source));
    let snapshot = Snapshot {
        path,
        source,
        digest,
        mapping,
    };
    let mode = if repair { "original" } else { "inspect" };
    let original = formulation::review(path, &json!({"mode":mode}))?;
    let fields = request.as_object().ok_or("Expected a check request")?;
    if fields
        .keys()
        .any(|k| !matches!(k.as_str(), "values" | "pins" | "assignments"))
    {
        return Err("Unknown check request field".into());
    }
    let parent = if let Some(assignments) = request.get("assignments") {
        if fields.contains_key("values") {
            return Err("Supply domain assignments or column values, not both".into());
        }
        let table = snapshot.project(&original)?;
        if table["auxiliaries"] != json!([]) {
            return Err("Provide column values including all auxiliary variables".into());
        }
        let count = original["columns"]
            .as_array()
            .ok_or("Missing columns")?
            .len();
        let values = one_hot::correct(&table, assignments, &json!(vec![0; count]))?;
        snapshot.checked(&formulation::review(
            path,
            &json!({"mode":"check","values":values}),
        )?)?
    } else if let Some(values) = request.get("values") {
        snapshot.checked(&formulation::review(
            path,
            &json!({"mode":"check","values":values}),
        )?)?
    } else {
        snapshot.checked(&original)?
    };
    let table = &parent["mapping"];
    let mut repairs = json!({});
    let empty = json!({});
    let pins = request
        .get("pins")
        .unwrap_or(&empty)
        .as_object()
        .ok_or("Expected a pin object")?;
    let decisions = table["decisions"].as_array().ok_or("Missing decisions")?;
    for (id, value) in pins {
        if !value.is_string()
            || !decisions
                .iter()
                .any(|d| d["id"] == *id && d["decoded"] == *value)
        {
            return Err(format!("Unknown or conflicting pin: {id}").into());
        }
    }
    if repair && parent["domain_feasibility"] != "unknown" {
        for d in decisions {
            let id = d["id"].as_str().ok_or("Missing decision identifier")?;
            if !pins.contains_key(id) && d["choices"].as_array().unwrap().len() > 1 {
                repairs[id] = snapshot.repair(table, d)?;
            }
        }
    }
    if std::fs::read(path)? != snapshot.source {
        return Err("Source changed during check".into());
    }
    Ok(json!({"digest":snapshot.digest,"original":original,"parent":parent,"repairs":repairs}))
}
