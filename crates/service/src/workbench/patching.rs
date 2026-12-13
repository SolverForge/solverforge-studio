//! JSON Patch for datasets, with records addressed by id.
//!
//! Operations are `add`, `remove` and `replace` as in RFC 6902. A path
//! segment may be `[id=X]` instead of an array index, selecting the element
//! of that array whose `id` equals X, so a patch keeps meaning the same record
//! when other records are added or removed. `-` appends to an array.

use serde_json::Value;

/// Why an operation could not be applied, naming the operation.
#[derive(Debug, PartialEq, Eq)]
pub struct PatchError(pub String);

impl std::fmt::Display for PatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn fail<T>(message: String) -> Result<T, PatchError> {
    Err(PatchError(message))
}

fn segments(path: &str) -> Result<Vec<String>, PatchError> {
    if path.is_empty() {
        return Ok(Vec::new());
    }
    let Some(rest) = path.strip_prefix('/') else {
        return fail(format!("path {path:?} must start with '/'"));
    };
    Ok(rest
        .split('/')
        .map(|part| part.replace("~1", "/").replace("~0", "~"))
        .collect())
}

/// A selector compares the record's field as text, the way people write
/// ids in a path: `5` selects id 5 and `S1` selects id "S1".
fn as_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        other => other.to_string(),
    }
}

fn selector(segment: &str) -> Option<(&str, &str)> {
    let inner = segment.strip_prefix('[')?.strip_suffix(']')?;
    let (key, value) = inner.split_once('=')?;
    let mut chars = key.chars();
    let first = chars.next()?;
    (first.is_ascii_alphabetic() || first == '_')
        .then_some(())
        .filter(|()| chars.all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .map(|()| (key, value))
}

fn index(
    container: &[Value],
    segment: &str,
    path: &str,
    allow_end: bool,
) -> Result<usize, PatchError> {
    if let Some((key, value)) = selector(segment) {
        let matches: Vec<usize> = container
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                item.as_object()
                    .is_some_and(|fields| as_text(fields.get(key).unwrap_or(&Value::Null)) == value)
            })
            .map(|(i, _)| i)
            .collect();
        return match matches.as_slice() {
            [only] => Ok(*only),
            [] => fail(format!("{path}: no element with {key}={value}")),
            many => fail(format!(
                "{path}: {} elements with {key}={value}",
                many.len()
            )),
        };
    }
    if segment == "-" {
        return if allow_end {
            Ok(container.len())
        } else {
            fail(format!("{path}: '-' only appends"))
        };
    }
    if segment.is_empty() || !segment.bytes().all(|b| b.is_ascii_digit()) {
        return fail(format!(
            "{path}: {segment:?} is not an index or [id=X] selector"
        ));
    }
    let at: usize = segment
        .parse()
        .map_err(|_| PatchError(format!("{path}: index {segment} is out of range")))?;
    if at > container.len() || (at == container.len() && !allow_end) {
        return fail(format!("{path}: index {at} is out of range"));
    }
    Ok(at)
}

fn parent<'a>(
    document: &'a mut Value,
    segments: &[String],
    path: &str,
) -> Result<&'a mut Value, PatchError> {
    let mut target = document;
    for segment in &segments[..segments.len() - 1] {
        target = match target {
            Value::Array(items) => {
                let at = index(items, segment, path, false)?;
                &mut items[at]
            }
            Value::Object(fields) => match fields.get_mut(segment) {
                Some(next) => next,
                None => return fail(format!("{path}: {segment:?} does not exist")),
            },
            other => return fail(format!("{path}: cannot descend into a {}", kind(other))),
        };
    }
    Ok(target)
}

fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "list",
        Value::Object(_) => "object",
    }
}

/// Returns a patched copy; `document` is never modified.
pub fn apply(document: &Value, operations: &Value) -> Result<Value, PatchError> {
    let Some(operations) = operations.as_array().filter(|ops| !ops.is_empty()) else {
        return fail("a patch is a non-empty list of operations".into());
    };
    let mut result = document.clone();
    for (n, operation) in operations.iter().enumerate() {
        let number = n + 1;
        let Some(fields) = operation.as_object() else {
            return fail(format!("operation {number} is not an object"));
        };
        let op = fields.get("op").and_then(Value::as_str).unwrap_or_default();
        let Some(path) = fields
            .get("path")
            .and_then(Value::as_str)
            .filter(|_| matches!(op, "add" | "remove" | "replace"))
        else {
            return fail(format!(
                "operation {number}: op must be add, remove or replace, with a path"
            ));
        };
        let value = fields.get("value");
        if op != "remove" && value.is_none() {
            return fail(format!("operation {number} ({op} {path}) has no value"));
        }
        let segments = segments(path)?;
        let Some(last) = segments.last() else {
            if op == "remove" {
                return fail(format!(
                    "operation {number}: the whole document cannot be removed"
                ));
            }
            result = value.cloned().unwrap_or_default();
            continue;
        };
        match parent(&mut result, &segments, path)? {
            Value::Array(items) => {
                let at = index(items, last, path, op == "add")?;
                match op {
                    "add" => items.insert(at, value.cloned().unwrap_or_default()),
                    "remove" => {
                        items.remove(at);
                    }
                    _ => items[at] = value.cloned().unwrap_or_default(),
                }
            }
            Value::Object(object) => {
                if op != "add" && !object.contains_key(last) {
                    return fail(format!("operation {number}: {path} does not exist"));
                }
                if op == "remove" {
                    object.remove(last);
                } else {
                    object.insert(last.clone(), value.cloned().unwrap_or_default());
                }
            }
            other => {
                return fail(format!(
                    "operation {number}: {path} is inside a {}",
                    kind(other)
                ));
            }
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    //! Upstream tests/test_patching.py, case for case.
    use super::*;
    use serde_json::json;

    fn plan() -> Value {
        json!({
            "employees": [{"id": "E1", "name": "Ada"}, {"id": "E2", "name": "Bo"}],
            "shifts": [{"id": "S1", "employee": null, "tags": ["night"]}, {"id": "S2", "employee": "E1"}],
        })
    }

    #[test]
    fn selectors_address_records_by_id_and_the_input_is_not_modified() {
        let original = plan();
        let patched = apply(
            &original,
            &json!([
                {"op": "replace", "path": "/shifts/[id=S1]/employee", "value": "E2"},
                {"op": "add", "path": "/shifts/[id=S1]/tags/-", "value": "weekend"},
                {"op": "remove", "path": "/employees/[id=E1]"},
                {"op": "add", "path": "/employees/0", "value": {"id": "E0", "name": "Cy"}},
                {"op": "add", "path": "/schedule", "value": {"week_start": "monday"}},
            ]),
        )
        .unwrap();
        assert_eq!(
            patched["shifts"][0],
            json!({"id": "S1", "employee": "E2", "tags": ["night", "weekend"]})
        );
        let ids: Vec<&Value> = patched["employees"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| &e["id"])
            .collect();
        assert_eq!(ids, [&json!("E0"), &json!("E2")]);
        assert_eq!(patched["schedule"], json!({"week_start": "monday"}));
        assert_eq!(original, plan());
    }

    #[test]
    fn a_bad_operation_is_refused_with_its_reason() {
        let cases = [
            (
                json!([{"op": "replace", "path": "/shifts/[id=S9]/employee", "value": "E1"}]),
                "no element with id=S9",
            ),
            (
                json!([{"op": "remove", "path": "/nothing"}]),
                "/nothing does not exist",
            ),
            (
                json!([{"op": "move", "path": "/shifts/0", "from": "/shifts/1"}]),
                "op must be add, remove or replace",
            ),
            (
                json!([{"op": "replace", "path": "/shifts/5", "value": {}}]),
                "index 5 is out of range",
            ),
            (
                json!([{"op": "add", "path": "shifts/-", "value": {}}]),
                "must start with '/'",
            ),
            (
                json!([{"op": "replace", "path": "/shifts/0"}]),
                "has no value",
            ),
            (json!([]), "non-empty list"),
        ];
        for (operations, message) in cases {
            let error = apply(&plan(), &operations).unwrap_err();
            assert!(error.0.contains(message), "{} lacks {message}", error.0);
        }
    }

    #[test]
    fn two_records_with_one_id_make_the_selector_ambiguous() {
        let plan = json!({"shifts": [{"id": "S1"}, {"id": "S1"}]});
        let error =
            apply(&plan, &json!([{"op": "remove", "path": "/shifts/[id=S1]"}])).unwrap_err();
        assert!(error.0.contains("2 elements with id=S1"), "{}", error.0);
    }

    #[test]
    fn numeric_ids_select_by_their_text() {
        let plan = json!({"visits": [{"id": 7, "x": 1}, {"id": 8, "x": 2}]});
        let patched = apply(
            &plan,
            &json!([{"op": "replace", "path": "/visits/[id=8]/x", "value": 3}]),
        )
        .unwrap();
        assert_eq!(patched["visits"][1]["x"], 3);
    }
}
