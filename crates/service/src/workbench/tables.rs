//! The dataset editor's reading of a plan:
//! which tables a model's data has, the rows at each table's path with the
//! JSON Patch address of each, a few words per cell, and the choices a
//! reference column offers. The desktop only shows what this answers and
//! stages changes against the addresses.
//!
//! A row is addressed by its id when it has one and by its position when
//! it has none; a row's fields travel apart from its address, so a plan
//! field named `at` (or `address`) never stands in for the row.

use super::*;
use studio_project::search;

/// How many rows one answer carries; a search narrows the rest.
const PAGE: usize = 200;

/// One row of a table, before it is shown.
struct Hit<'a> {
    row: &'a Value,
    address: String,
    parent: Option<&'a Value>,
    index: Option<usize>,
}

fn row_address(at: &str, row: &Value, n: usize) -> String {
    match &row["id"] {
        Value::Null => format!("{at}/{n}"),
        Value::String(id) => format!("{at}/[id={id}]"),
        id => format!("{at}/[id={id}]"),
    }
}

/// The rows at `path` ("visits", or each vehicle's shifts as
/// "vehicles/*/shifts"); a path that holds one object is a table of one row.
fn table_rows<'a>(plan: &'a Value, path: &str) -> Vec<Hit<'a>> {
    let mut level: Vec<(&Value, String, Option<&Value>)> = vec![(plan, String::new(), None)];
    for part in path.split('/') {
        level = if part == "*" {
            level
                .into_iter()
                .flat_map(|(value, at, _)| {
                    value
                        .as_array()
                        .into_iter()
                        .flatten()
                        .enumerate()
                        .map(move |(n, row)| (row, row_address(&at, row, n), Some(row)))
                })
                .collect()
        } else {
            level
                .into_iter()
                .map(|(value, at, parent)| (&value[part], format!("{at}/{part}"), parent))
                .collect()
        };
    }
    level
        .into_iter()
        .flat_map(|(value, at, parent)| match value {
            Value::Array(rows) => rows
                .iter()
                .enumerate()
                .map(|(n, row)| Hit {
                    row,
                    address: row_address(&at, row, n),
                    parent,
                    index: Some(n),
                })
                .collect(),
            Value::Object(_) => vec![Hit {
                row: value,
                address: at,
                parent,
                index: None,
            }],
            _ => Vec::new(),
        })
        .collect()
}

/// Every place a plan names in its described tables' location columns, as
/// `[lat, lng]`. A model that describes no tables names none here.
pub(super) fn plan_places(described: &Value, plan: &Value) -> Vec<[f64; 2]> {
    let mut places = Vec::new();
    for table in described["tables"].as_array().into_iter().flatten() {
        let path = table["path"].as_str().unwrap_or_default();
        let columns: Vec<&str> = table["columns"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| c["kind"] == "location")
            .filter_map(|c| c["name"].as_str())
            .collect();
        if columns.is_empty() {
            continue;
        }
        for hit in table_rows(plan, path) {
            for column in &columns {
                if let [lat, lng] = hit.row[*column]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_default()
                    && let (Some(lat), Some(lng)) = (lat.as_f64(), lng.as_f64())
                {
                    places.push([lat, lng]);
                }
            }
        }
    }
    places
}

fn kind_of(value: &Value) -> &'static str {
    match value {
        Value::Bool(_) => "boolean",
        Value::Number(n) if n.is_i64() || n.is_u64() => "integer",
        Value::Number(_) => "number",
        Value::String(s)
            if s.len() >= 16 && s.as_bytes()[4] == b'-' && s.as_bytes()[10] == b'T' =>
        {
            "date_time"
        }
        Value::String(_) => "text",
        _ => "json",
    }
}

/// Tables for a model that describes none (a custom model): every
/// top-level list of records with ids, columns read from the records.
pub(super) fn infer_tables(plan: &Value) -> Vec<Value> {
    let Some(fields) = plan.as_object() else {
        return Vec::new();
    };
    fields
        .iter()
        .filter_map(|(key, value)| {
            let rows = value.as_array()?;
            if rows.is_empty() || !rows.iter().all(|r| r.as_object().is_some_and(|o| o.contains_key("id"))) {
                return None;
            }
            let mut names: Vec<&String> = Vec::new();
            for row in rows {
                for name in row.as_object().into_iter().flat_map(|o| o.keys()) {
                    if name != "id" && !names.contains(&name) {
                        names.push(name);
                    }
                }
            }
            let columns: Vec<Value> = names
                .iter()
                .map(|name| {
                    let seen: Vec<&Value> = rows.iter().map(|r| &r[name.as_str()]).filter(|v| !v.is_null()).collect();
                    let mut kinds: Vec<&str> = seen.iter().map(|v| kind_of(v)).collect();
                    kinds.dedup();
                    let kind = if kinds.len() == 1 { kinds[0] } else { "json" };
                    json!({"name": name, "label": name, "kind": kind, "optional": seen.len() < rows.len()})
                })
                .collect();
            let mut label = key.clone();
            if let Some(first) = label.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            Some(json!({
                "id": key, "label": label, "one": key.strip_suffix('s').unwrap_or(key), "path": key,
                "title": if names.iter().any(|n| *n == "name") { "name" } else { "" },
                "columns": columns,
            }))
        })
        .collect()
}

/// Group digits by thousands.
fn number(value: &Value) -> String {
    let Some(n) = value.as_f64() else {
        return value.to_string();
    };
    let text = if value.is_f64() {
        format!("{}", (n * 1000.0).round() / 1000.0)
    } else {
        value.to_string()
    };
    let (int, frac) = text
        .split_once('.')
        .map_or((text.as_str(), None), |(i, f)| (i, Some(f)));
    let (sign, digits) = int.strip_prefix('-').map_or(("", int), |d| ("-", d));
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    match frac {
        Some(f) => format!("{sign}{grouped}.{f}"),
        None => format!("{sign}{grouped}"),
    }
}

fn singular_unit(unit: &str) -> String {
    let lower = unit.to_lowercase();
    if lower.len() > 5
        && lower.ends_with("ies")
        && lower.chars().all(|c| c.is_ascii_alphabetic() || c == ' ')
    {
        format!("{}y", &unit[..unit.len() - 3])
    } else if lower.len() > 3
        && lower.ends_with('s')
        && lower.chars().all(|c| c.is_ascii_alphabetic() || c == ' ')
    {
        unit[..unit.len() - 1].to_string()
    } else {
        unit.to_string()
    }
}

fn label_of(column: &Value) -> String {
    column["label"]
        .as_str()
        .or(column["name"].as_str())
        .unwrap_or_default()
        .to_string()
}

/// A setting or field value in words.
pub(super) fn param_text(param: &Value, value: &Value) -> String {
    if value.is_null() {
        return "not set".into();
    }
    if param["kind"] == "boolean" {
        return if value.as_bool() == Some(true) {
            "yes"
        } else {
            "no"
        }
        .into();
    }
    if let Some(option) = param["options"]
        .as_array()
        .and_then(|o| o.iter().find(|o| o["value"] == *value))
    {
        return option["label"].as_str().unwrap_or_default().to_string();
    }
    let fields = param["fields"].as_array().map_or(&[][..], Vec::as_slice);
    if param["kind"] == "object" && !fields.is_empty() {
        return fields
            .iter()
            .map(|f| {
                let inner = value
                    .get(f["name"].as_str().unwrap_or_default())
                    .unwrap_or(&f["default"]);
                format!("{} {}", label_of(f).to_lowercase(), param_text(f, inner))
            })
            .collect::<Vec<_>>()
            .join(" · ");
    }
    match value {
        Value::Array(items) if items.is_empty() => "none".into(),
        Value::Array(items) => {
            let item = fields.first().cloned().unwrap_or(json!({}));
            items
                .iter()
                .map(|v| param_text(&item, v))
                .collect::<Vec<_>>()
                .join(", ")
        }
        Value::Object(_) => plain(value),
        Value::Number(_) => {
            let unit = param["unit"].as_str().unwrap_or_default();
            match unit {
                "" => number(value),
                _ if value.as_f64() == Some(1.0) => {
                    format!("{} {}", number(value), singular_unit(unit))
                }
                _ => format!("{} {unit}", number(value)),
            }
        }
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// A value in a few words for the grid.
pub(super) fn cell_text(column: &Value, value: &Value) -> String {
    if value.is_null() || value == "" {
        return "—".into();
    }
    let kind = column["kind"].as_str().unwrap_or_default();
    match (kind, value) {
        ("location", Value::Array(parts)) => parts
            .iter()
            .map(|v| format!("{:.4}", v.as_f64().unwrap_or_default()))
            .collect::<Vec<_>>()
            .join(", "),
        ("date_time", Value::String(s)) => {
            s.chars().take(16).collect::<String>().replacen('T', " ", 1)
        }
        ("list", Value::Array(items)) => {
            if items.is_empty() {
                return "—".into();
            }
            let item = column["fields"].get(0).cloned().unwrap_or(json!({}));
            let item_label = label_of(&item).to_lowercase();
            match item["kind"].as_str() {
                Some("object") => items
                    .iter()
                    .map(|v| {
                        item["fields"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter(|f| !v[f["name"].as_str().unwrap_or_default()].is_null())
                            .map(|f| cell_text(f, &v[f["name"].as_str().unwrap_or_default()]))
                            .collect::<Vec<_>>()
                            .join(" · ")
                    })
                    .collect::<Vec<_>>()
                    .join("; "),
                // Places and shapes are counted, not spelled out in coordinates.
                Some("location") => count(items.len(), &item_label),
                Some("list") => format!(
                    "{} ({})",
                    count(items.len(), &item_label),
                    items
                        .iter()
                        .map(|v| cell_text(&item, v))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                _ => items
                    .iter()
                    .map(|v| cell_text(&item, v))
                    .collect::<Vec<_>>()
                    .join(", "),
            }
        }
        ("object", Value::Object(fields)) => column["fields"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| {
                let name = f["name"].as_str()?;
                fields
                    .get(name)
                    .map(|v| format!("{} {}", label_of(f).to_lowercase(), cell_text(f, v)))
            })
            .collect::<Vec<_>>()
            .join(" · "),
        (_, Value::Object(_) | Value::Array(_)) => plain(value),
        _ => param_text(column, value),
    }
}

/// A value the schema does not describe, still in words: a list reads as its
/// items, a record as its name with its other fields after it. Never JSON.
fn plain(value: &Value) -> String {
    match value {
        Value::Null => "—".into(),
        Value::String(s) => s.clone(),
        Value::Array(items) if items.is_empty() => "—".into(),
        Value::Array(items) => items.iter().map(plain).collect::<Vec<_>>().join(", "),
        Value::Object(fields) => {
            let head = ["name", "label", "id"].into_iter().find(|key| {
                fields
                    .get(*key)
                    .is_some_and(|v| v.is_string() || v.is_number())
            });
            let rest = fields
                .iter()
                .filter(|(key, v)| Some(key.as_str()) != head && !v.is_null())
                .map(|(key, v)| format!("{} {}", key.replace('_', " "), plain(v)))
                .collect::<Vec<_>>();
            match head.map(|key| plain(&fields[key])) {
                Some(name) if rest.is_empty() => name,
                Some(name) => format!("{name} ({})", rest.join(", ")),
                None => rest.join(" · "),
            }
        }
        other => other.to_string(),
    }
}

fn count(n: usize, noun: &str) -> String {
    let plural = if n == 1 {
        noun.to_string()
    } else if let Some(stem) = noun
        .strip_suffix('y')
        .filter(|s| !s.ends_with(['a', 'e', 'o', 'u']))
    {
        format!("{stem}ies")
    } else if noun.ends_with('s') || noun.ends_with('x') || noun.ends_with("ch") {
        format!("{noun}es")
    } else {
        format!("{noun}s")
    };
    format!("{} {plural}", number(&json!(n)))
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// A row's name: its title field (in words when it is a choice), its id,
/// else its place.
fn title_of(table: &Value, hit: &Hit) -> String {
    let title = table["title"].as_str().unwrap_or_default();
    let value = &hit.row[title];
    if !title.is_empty() && !value.is_null() && value != "" {
        let column = table["columns"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|c| c["name"] == title);
        return match (column, value) {
            (Some(c), _) if c["options"].is_array() => cell_text(c, value),
            (_, Value::String(s)) => s.clone(),
            _ => value.to_string(),
        };
    }
    match (&hit.row["id"], hit.index) {
        (Value::String(id), _) => id.clone(),
        (Value::Null, Some(n)) => format!(
            "{} {}",
            capital(table["one"].as_str().unwrap_or_default()),
            n + 1
        ),
        (Value::Null, None) => table["label"].as_str().unwrap_or_default().to_string(),
        (id, _) => id.to_string(),
    }
}

impl Service {
    /// The tables a model's data has: its own when it describes them,
    /// else read from the plan.
    fn tables_of(&mut self, model: &str, plan: &Value) -> Result<Vec<Value>, ServiceError> {
        let described = described(self, model)?;
        Ok(match described["tables"].as_array() {
            Some(tables) if !tables.is_empty() => tables.clone(),
            _ => infer_tables(plan),
        })
    }

    pub(super) fn dataset_table(&mut self, args: &Value) -> Result<Value, ServiceError> {
        let id = args["dataset"]
            .as_str()
            .ok_or_else(|| invalid_argument("a dataset id"))?;
        let dataset = self.dataset_record(id)?;
        let plan = self.dataset_plan(dataset.plan_digest.as_deref())?;
        let tables = self.tables_of(&dataset.model, &plan)?;
        let listed: Vec<Value> = tables
            .iter()
            .map(|t| {
                json!({"id": t["id"], "label": t["label"], "one": t["one"],
                       "count": table_rows(&plan, t["path"].as_str().unwrap_or_default()).len()})
            })
            .collect();
        let Some(table) = args["table"]
            .as_str()
            .and_then(|wanted| tables.iter().find(|t| t["id"] == wanted))
            .or(tables.first())
        else {
            return Ok(
                json!({"ok": true, "revision": dataset.plan_digest, "tables": listed, "table": null, "rows": [], "total": 0, "choices": {}}),
            );
        };
        // A reference column chooses among the rows of the table it names.
        let mut choices = serde_json::Map::new();
        for t in &tables {
            let options: Vec<Value> = table_rows(&plan, t["path"].as_str().unwrap_or_default())
                .iter()
                .filter(|hit| !hit.row["id"].is_null())
                .map(|hit| {
                    let value = match &hit.row["id"] {
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    };
                    let title = title_of(t, hit);
                    let label = if title == value {
                        value.clone()
                    } else {
                        format!("{title} ({value})")
                    };
                    json!({"value": value, "label": label})
                })
                .collect();
            choices.insert(t["id"].as_str().unwrap_or_default().into(), json!(options));
        }
        let parent_table = table["parent"]
            .as_str()
            .and_then(|p| tables.iter().find(|t| t["id"] == p));
        let columns: Vec<Value> = table["columns"].as_array().cloned().unwrap_or_default();
        let title_name = table["title"].as_str().unwrap_or_default();
        let shown: Vec<&Value> = columns
            .iter()
            .filter(|c| c["name"] != title_name)
            .take(5)
            .collect();
        let hits = table_rows(&plan, table["path"].as_str().unwrap_or_default());
        let single = hits.len() == 1 && hits[0].index.is_none();
        let rows: Vec<Value> = hits
            .iter()
            .enumerate()
            .map(|(n, hit)| {
                let parent = hit.parent.map(|p| match parent_table {
                    Some(t) => title_of(t, &Hit { row: p, address: String::new(), parent: None, index: None }),
                    None => p["id"].to_string(),
                });
                let cells: Vec<Value> = shown
                    .iter()
                    .map(|c| json!(cell_text(c, &hit.row[c["name"].as_str().unwrap_or_default()])))
                    .collect();
                // The searchable words: title, id, then every column in words.
                let mut words = json!({"n": n, "title": title_of(table, hit), "id": match &hit.row["id"] {
                    Value::Null => String::new(), Value::String(s) => s.clone(), other => other.to_string() }});
                for (i, c) in columns.iter().enumerate() {
                    words[format!("c{i}")] = json!(cell_text(c, &hit.row[c["name"].as_str().unwrap_or_default()]));
                }
                // Every column in words, for read-only solver outputs.
                let texts: serde_json::Map<String, Value> = columns
                    .iter()
                    .filter_map(|c| {
                        let name = c["name"].as_str()?;
                        Some((name.to_string(), json!(cell_text(c, &hit.row[name]))))
                    })
                    .collect();
                json!({"address": hit.address, "title": words["title"], "parent": parent,
                       "cells": cells, "texts": texts, "fields": hit.row, "words": words})
            })
            .collect();
        let mut fields: Vec<(String, f64)> = vec![("title".into(), 1.0), ("id".into(), 0.9)];
        fields.extend((0..columns.len()).map(|n| (format!("c{n}"), 0.5)));
        let weights: Vec<(&str, f64)> = fields.iter().map(|(f, w)| (f.as_str(), *w)).collect();
        let query = args["query"].as_str().unwrap_or_default();
        let words: Vec<Value> = rows.iter().map(|r| r["words"].clone()).collect();
        let ranked = search::search(&words, query, &weights);
        let total = ranked.len();
        let found: Vec<Value> = ranked
            .into_iter()
            .take(PAGE)
            .filter_map(|hit| {
                let mut row = rows.get(hit["item"]["n"].as_u64()? as usize)?.clone();
                row.as_object_mut()?.remove("words");
                row["hits"] = hit["hits"].clone();
                Some(row)
            })
            .collect();
        let mut table = table.clone();
        table["title_label"] = json!(
            columns
                .iter()
                .find(|c| c["name"] == title_name)
                .map_or_else(
                    || if title_name.is_empty() {
                        "Id".into()
                    } else {
                        "Name".to_string()
                    },
                    label_of
                )
        );
        table["parent_label"] = parent_table.map_or(Value::Null, |t| t["one"].clone());
        table["shown"] = json!(shown.iter().map(|c| label_of(c)).collect::<Vec<_>>());
        table["single"] = json!(single);
        Ok(
            json!({"ok": true, "revision": dataset.plan_digest, "tables": listed, "table": table, "rows": found, "total": total,
                  "page": PAGE, "choices": choices}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_addressed_by_id_and_nested_rows_by_their_parents() {
        let plan = json!({"vehicles": [
            {"id": "v1", "shifts": [{"id": "s1"}, {"start": "08:00"}]},
            {"id": 7, "shifts": []}],
            "planningWindow": {"start": "2026-01-01T00:00"}});
        let shifts: Vec<String> = table_rows(&plan, "vehicles/*/shifts")
            .into_iter()
            .map(|h| h.address)
            .collect();
        assert_eq!(
            shifts,
            [
                "/vehicles/[id=v1]/shifts/[id=s1]",
                "/vehicles/[id=v1]/shifts/1"
            ]
        );
        let vehicles: Vec<String> = table_rows(&plan, "vehicles")
            .into_iter()
            .map(|h| h.address)
            .collect();
        assert_eq!(vehicles, ["/vehicles/[id=v1]", "/vehicles/[id=7]"]);
        let window = table_rows(&plan, "planningWindow");
        assert_eq!(
            (window.len(), window[0].index, window[0].address.as_str()),
            (1, None, "/planningWindow")
        );
    }

    #[test]
    fn a_plan_without_described_tables_is_read_for_lists_of_records() {
        let plan = json!({"tasks": [{"id": 1, "name": "a", "at": "2026-01-01T08:00:00", "hours": 2},
                                     {"id": 2, "name": "b", "at": "2026-01-01T09:00:00", "hours": 1.5}],
                          "notes": ["x"], "window": {"id": 1}, "empty": []});
        let tables = infer_tables(&plan);
        assert_eq!(tables.len(), 1);
        assert_eq!(
            (
                tables[0]["id"].clone(),
                tables[0]["one"].clone(),
                tables[0]["title"].clone()
            ),
            (json!("tasks"), json!("task"), json!("name"))
        );
        let kinds: Vec<(Value, Value)> = tables[0]["columns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| (c["name"].clone(), c["kind"].clone()))
            .collect();
        // Plans read with sorted keys; a row's own `at` is a column like
        // any other, never its address.
        assert_eq!(
            kinds,
            [
                (json!("at"), json!("date_time")),
                (json!("hours"), json!("json")),
                (json!("name"), json!("text"))
            ]
        );
    }

    #[test]
    fn cells_read_in_a_few_words() {
        let list = json!({"kind": "list", "fields": [{"kind": "object", "label": "Span", "fields": [
            {"name": "from", "kind": "date_time", "label": "From"}, {"name": "to", "kind": "date_time", "label": "Until"}]}]});
        assert_eq!(
            cell_text(
                &list,
                &json!([{"from": "2026-01-01T08:00:00", "to": "2026-01-01T12:00:00"}])
            ),
            "2026-01-01 08:00 · 2026-01-01 12:00"
        );
        assert_eq!(
            cell_text(&json!({"kind": "location"}), &json!([45.69, 9.67])),
            "45.6900, 9.6700"
        );
        let places = json!({"kind": "list", "fields": [{"kind": "location", "label": "Corner"}]});
        assert_eq!(cell_text(&places, &json!([[0, 0], [1, 1]])), "2 corners");
        assert_eq!(
            cell_text(&json!({"kind": "minutes", "unit": "minutes"}), &json!(1)),
            "1 minute"
        );
        assert_eq!(
            cell_text(&json!({"kind": "integer"}), &json!(12500)),
            "12,500"
        );
        assert_eq!(
            cell_text(
                &json!({"kind": "text", "options": [{"value": "a", "label": "Alpha"}]}),
                &json!("a")
            ),
            "Alpha"
        );
        assert_eq!(cell_text(&json!({"kind": "boolean"}), &json!(false)), "no");
        // A column the schema leaves untyped still reads as words, not JSON.
        assert_eq!(
            cell_text(&json!({}), &json!(["nurse", {"id": "senior", "level": 2}])),
            "nurse, senior (level 2)"
        );
        assert_eq!(
            cell_text(&json!({}), &json!({"from": 8, "to": 12})),
            "from 8 · to 12"
        );
        assert_eq!(cell_text(&json!({"kind": "text"}), &json!(null)), "—");
    }
}
