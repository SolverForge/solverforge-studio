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

/// Read only the primal vector. Recount row activities and the objective in the judge.
pub(super) fn solution(bytes: &[u8], report: &Value) -> Result<Value> {
    let invalid = |reason: &str| ServiceError::new("invalid_solution", reason);
    let input = std::str::from_utf8(bytes).map_err(|_| invalid("Expected UTF-8 solution text"))?;
    let mut lines = input
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .peekable();
    let mut names = columns(report)?;
    let mut request = json!({"mode":"check"});
    // HiGHS may include a model status preamble. A values-only export can
    // start directly at the column header, or at the first named value.
    let header = lines.clone().position(|s| s == "# Primal solution values");
    if let Some(at) = header {
        lines.nth(at);
        if !matches!(lines.next(), Some("Feasible" | "Infeasible")) {
            return Err(invalid("Missing HiGHS primal solution status"));
        }
    }
    let number = |s: &str| s.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    if let Some(value) = lines.peek().and_then(|s| s.strip_prefix("Objective "))
        && (header.is_some() || !names.contains_key("Objective"))
    {
        request["claimed"] =
            json!(number(value).ok_or_else(|| invalid("Expected a finite Objective value"))?);
        lines.next();
    }
    if let Some(count) = lines.peek().and_then(|s| s.strip_prefix("# Columns ")) {
        if count.trim().parse::<usize>().ok() != Some(names.len()) {
            return Err(invalid("# Columns count does not match the formulation"));
        }
        lines.next();
    }
    let mut values = vec![0.; names.len()];
    for _ in 0..values.len() {
        let line = lines
            .next()
            .filter(|s| !s.starts_with("# Rows "))
            .ok_or_else(|| {
                invalid("Missing column values: include each named column exactly once")
            })?;
        let (name, value) = line
            .rsplit_once(char::is_whitespace)
            .ok_or_else(|| invalid("Expected a column name followed by a value"))?;
        let index = names
            .remove(name.trim_end())
            .ok_or_else(|| invalid("Unknown or duplicate column name"))?;
        values[index] = number(value).ok_or_else(|| invalid("Expected a finite column value"))?;
    }
    if lines.next().is_some_and(|s| !s.starts_with("# Rows ")) {
        return Err(invalid(
            "Unexpected data after the last column; expected # Rows or end of file",
        ));
    }
    request["values"] = json!(values);
    Ok(request)
}

// GLPK's plain solution uses one-based indices, not the exported model's column order.
pub(super) struct GlpkIndex<'a> {
    indices: BTreeMap<usize, usize>,
    rows: &'a str,
    cols: &'a str,
    class: &'a str,
}

fn invalid() -> ServiceError {
    ServiceError::new(
        "invalid_solution",
        "Expected matching GLPK --write and --wglp files with one value per named column",
    )
}

pub(super) fn glpk_index<'a>(index: &'a [u8], report: &Value) -> Result<GlpkIndex<'a>> {
    let mut names = columns(report)?;
    let count = names.len();
    let mut indices = BTreeMap::new();
    let mut map = std::str::from_utf8(index).map_err(|_| invalid())?.lines();
    let header = map
        .next()
        .ok_or_else(invalid)?
        .split_whitespace()
        .collect::<Vec<_>>();
    let [
        "p",
        class @ ("lp" | "mip"),
        direction @ ("min" | "max"),
        rows,
        cols,
        _,
    ] = header.as_slice()
    else {
        return Err(invalid());
    };
    if cols.parse::<usize>().ok() != Some(count) {
        return Err(invalid());
    }
    if (*direction == "max") != (report["sense"] == "maximize") {
        return Err(ServiceError::new(
            "incompatible_sense",
            "GLPK and the exported model disagree on objective direction. Check OBJSENSE in the MPS file.",
        ));
    }
    for line in map {
        let mut parts = line.split_whitespace();
        if parts.next() != Some("n") || parts.next() != Some("j") {
            continue;
        }
        let id = parts
            .next()
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|i| (1..=count).contains(i))
            .ok_or_else(invalid)?;
        let column = names
            .remove(parts.next().ok_or_else(invalid)?)
            .ok_or_else(incompatible)?;
        if parts.next().is_some() || indices.insert(id, column).is_some() {
            return Err(invalid());
        }
    }
    if !names.is_empty() {
        return Err(incompatible());
    }
    Ok(GlpkIndex {
        indices,
        rows,
        cols,
        class,
    })
}

pub(super) fn glpk_solution(bytes: &[u8], index: GlpkIndex<'_>) -> Result<Value> {
    let GlpkIndex {
        mut indices,
        rows,
        cols,
        class,
    } = index;
    let count = indices.len();
    let mut lines = std::str::from_utf8(bytes)
        .map_err(|_| invalid())?
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "c" && !s.starts_with("c "));
    let fields = lines
        .next()
        .ok_or_else(invalid)?
        .split_whitespace()
        .collect::<Vec<_>>();
    let number = |s: &str| {
        s.parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(invalid)
    };
    let (mip, claimed) = match fields.as_slice() {
        ["s", "bas", m, n, "f", _, obj] if *m == rows && *n == cols && class == "lp" => {
            (false, number(obj)?)
        }
        ["s", "mip", m, n, "o" | "f", obj] if *m == rows && *n == cols && class == "mip" => {
            (true, number(obj)?)
        }
        _ => return Err(invalid()),
    };
    let mut values = vec![0.; count];
    for line in lines.by_ref() {
        let fields = line.split_whitespace().collect::<Vec<_>>();
        let (id, value) = match fields.as_slice() {
            ["i", ..] => continue,
            ["j", id, v] if mip => (id, v),
            ["j", id, _, v, _] if !mip => (id, v),
            ["e", "o", "f"] if indices.is_empty() => {
                if lines.next().is_some() {
                    return Err(invalid());
                }
                return Ok(json!({"mode":"check","values":values,"claimed":claimed}));
            }
            _ => return Err(invalid()),
        };
        let column = id
            .parse::<usize>()
            .ok()
            .and_then(|i| indices.remove(&i))
            .ok_or_else(invalid)?;
        values[column] = number(value)?;
    }
    Err(invalid())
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
