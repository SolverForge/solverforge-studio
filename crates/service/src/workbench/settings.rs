//! Workbench run settings: constraint weights, model parameters and solve
//! limits, layered model defaults < parent dataset < profile < one-off
//! overrides < the dataset's own settings (PLAN §5.3), and checked against
//! the model's description before an engine sees them.

use crate::dispatch::ServiceError;
use serde_json::{Map, Value, json};

const SECTIONS: [&str; 3] = ["weights", "params", "solve"];
const SOLVE_KEYS: [&str; 8] = [
    "cores",
    "memory_mb",
    "seconds",
    "unimproved_seconds",
    "step_count",
    "unimproved_step_count",
    "best_score",
    "freeze_before",
];
/// The solve keys an engine takes as its termination.
const TERMINATION_KEYS: [&str; 5] = [
    "seconds",
    "unimproved_seconds",
    "step_count",
    "unimproved_step_count",
    "best_score",
];
pub const MAX_WEIGHT: u64 = 1_000_000;

/// Settings every model starts from, kept in its read-only Standard profile.
pub fn standard() -> Value {
    json!({"weights": {}, "params": {}, "solve": {"seconds": 60, "unimproved_seconds": 20}})
}

fn invalid(code: &str, message: impl Into<String>) -> ServiceError {
    ServiceError::new(code, message)
}

/// Validates the shape of a weights/params/solve settings object and
/// returns it with every section present.
pub fn check(settings: Option<&Value>) -> Result<Value, ServiceError> {
    let empty = Map::new();
    let settings = match settings {
        None | Some(Value::Null) => &empty,
        Some(Value::Object(settings)) => settings,
        Some(_) => {
            return Err(invalid(
                "invalid_settings",
                "settings must be an object with weights, params and solve",
            ));
        }
    };
    let mut unknown: Vec<&str> = settings
        .keys()
        .map(String::as_str)
        .filter(|k| !SECTIONS.contains(k))
        .collect();
    if !unknown.is_empty() {
        unknown.sort_unstable();
        return Err(invalid(
            "invalid_settings",
            format!("unknown settings section(s): {}", unknown.join(", ")),
        ));
    }
    let section = |name: &str| -> Result<Map<String, Value>, ServiceError> {
        match settings.get(name) {
            None | Some(Value::Null) => Ok(Map::new()),
            Some(Value::Object(map)) => Ok(map.clone()),
            Some(_) if name == "weights" => Err(weights_error()),
            Some(_) if name == "params" => {
                Err(invalid("invalid_settings", "params must be an object"))
            }
            Some(_) => Err(solve_error()),
        }
    };
    let weights = section("weights")?;
    if !weights
        .values()
        .all(|w| w.as_u64().is_some_and(|w| w <= MAX_WEIGHT))
    {
        return Err(weights_error());
    }
    let params = section("params")?;
    let solve = section("solve")?;
    for (key, value) in &solve {
        let fits = match key.as_str() {
            "best_score" => value.is_null() || value.is_string(),
            "freeze_before" => value.is_null() || value.as_str().is_some_and(local_date_time),
            "memory_mb" => {
                value.is_null()
                    || value
                        .as_u64()
                        .is_some_and(|v| (32..=1_048_576).contains(&v))
            }
            key if SOLVE_KEYS.contains(&key) => {
                value.is_null() || value.as_u64().is_some_and(|v| v > 0)
            }
            _ => return Err(solve_error()),
        };
        if !fits {
            return Err(invalid(
                "invalid_settings",
                match key.as_str() {
                    "best_score" => "best_score is a score such as 0hard/0soft".into(),
                    "freeze_before" => {
                        "freeze_before is a local date-time such as 2027-03-03T06:00".into()
                    }
                    "memory_mb" => "memory_mb must be between 32 and 1048576 MiB".into(),
                    key => format!("{key} must be a positive whole number"),
                },
            ));
        }
    }
    Ok(json!({"weights": weights, "params": params, "solve": solve}))
}

fn weights_error() -> ServiceError {
    invalid(
        "invalid_weights",
        format!("weights map constraint names to whole numbers from 0 to {MAX_WEIGHT}"),
    )
}

fn solve_error() -> ServiceError {
    invalid(
        "invalid_settings",
        format!("solve settings are {}", SOLVE_KEYS.join(", ")),
    )
}

/// `YYYY-MM-DDTHH:MM`.
fn local_date_time(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() == 16
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b'T',
            13 => *c == b':',
            _ => c.is_ascii_digit(),
        })
}

/// `YYYY-MM-DD`.
fn date(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() == 10
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            _ => c.is_ascii_digit(),
        })
}

/// Merges settings section by section; a later layer wins key by key.
pub fn merge(layers: &[Option<&Value>]) -> Value {
    let named: Vec<(&str, Option<&Value>)> = layers.iter().map(|l| ("", *l)).collect();
    merge_traced(&named).0
}

/// [`merge`], also answering which layer each field's value came from:
/// `{"weights": {"Late visit": "profile"}, "solve": {"seconds": "dataset"}}`.
pub fn merge_traced(layers: &[(&str, Option<&Value>)]) -> (Value, Value) {
    let mut merged = json!({"weights": {}, "params": {}, "solve": {}});
    let mut sources = json!({"weights": {}, "params": {}, "solve": {}});
    for (name, layer) in layers {
        let Some(layer) = layer else { continue };
        for section in SECTIONS {
            let Some(from) = layer.get(section).and_then(Value::as_object) else {
                continue;
            };
            for (key, value) in from {
                merged[section][key] = value.clone();
                sources[section][key] = json!(name);
            }
        }
    }
    (merged, sources)
}

/// Weights name the model's own constraints, and only a model with
/// constraint weights takes any.
pub fn check_weight_names(described: &Value, weights: &Value) -> Result<(), ServiceError> {
    let model = described["model"].as_str().unwrap_or_default();
    let Some(weights) = weights.as_object().filter(|w| !w.is_empty()) else {
        return Ok(());
    };
    if described["weights"] != true {
        return Err(invalid(
            "weights_unsupported",
            format!(
                "model {model} has no #[constraint_weights] field, so its constraint weights \
                 are fixed; a profile can set only its solve settings and parameters"
            ),
        ));
    }
    let known: Vec<&str> = described["constraints"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["name"].as_str())
        .collect();
    let mut unknown: Vec<&str> = weights
        .keys()
        .map(String::as_str)
        .filter(|name| !known.contains(name))
        .collect();
    unknown.sort_unstable();
    match unknown.first() {
        Some(name) => Err(invalid(
            "unknown_constraint",
            format!("model {model} has no constraint named {name:?}"),
        )),
        None => Ok(()),
    }
}

/// Every parameter must be one the model lists, with a value of its kind.
pub fn check_params(described: &Value, params: &Value) -> Result<(), ServiceError> {
    let model = described["model"].as_str().unwrap_or_default();
    let listed: Vec<&Value> = described["parameters"]
        .as_array()
        .into_iter()
        .flatten()
        .collect();
    let Some(params) = params.as_object() else {
        return Ok(());
    };
    let mut names: Vec<&String> = params.keys().collect();
    names.sort_unstable();
    for name in names {
        let Some(param) = listed.iter().find(|p| p["name"] == **name) else {
            return Err(invalid(
                "unknown_parameter",
                format!("model {model} has no parameter named {name:?}"),
            ));
        };
        if let Some(problem) = parameter_problem(param, &params[name]) {
            return Err(invalid(
                "invalid_parameter",
                format!("parameter {name:?} of {model} {problem}"),
            ));
        }
    }
    Ok(())
}

/// Why `value` does not fit `param` (kind, options, fields), or None.
fn parameter_problem(param: &Value, value: &Value) -> Option<String> {
    if value.is_null() {
        return None; // unset: the model's default applies
    }
    let kind = param["kind"].as_str().unwrap_or_default();
    let whole = value.is_i64() || value.is_u64();
    let fits = match kind {
        "integer" | "duration" => whole,
        "number" => value.is_number(),
        "boolean" => value.is_boolean(),
        "string" => value.is_string(),
        "date" => value.as_str().is_some_and(date),
        "object" => value.is_object(),
        "array" => value.is_array(),
        _ => true,
    };
    if !fits {
        let article = if kind.starts_with(['a', 'e', 'i', 'o', 'u']) {
            "an"
        } else {
            "a"
        };
        return Some(format!("is {article} {kind}"));
    }
    let options: Vec<&Value> = param["options"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|o| &o["value"])
        .collect();
    if !options.is_empty() && !options.contains(&value) {
        let names: Vec<String> = options
            .iter()
            .map(|o| o.as_str().map_or_else(|| o.to_string(), str::to_string))
            .collect();
        return Some(format!("is one of {}", names.join(", ")));
    }
    let fields: Vec<&Value> = param["fields"].as_array().into_iter().flatten().collect();
    if kind == "object" && !fields.is_empty() {
        for (key, inner) in value.as_object().into_iter().flatten() {
            let Some(field) = fields.iter().find(|f| f["name"] == **key) else {
                return Some(format!("has no field {key:?}"));
            };
            if let Some(problem) = parameter_problem(field, inner) {
                return Some(format!("field {key:?} {problem}"));
            }
        }
    }
    if kind == "array"
        && let Some(field) = fields.first()
    {
        for (n, inner) in value.as_array().into_iter().flatten().enumerate() {
            if let Some(problem) = parameter_problem(field, inner) {
                return Some(format!("item {} {problem}", n + 1));
            }
        }
    }
    None
}

/// The engine request's limits from the effective solve settings: its
/// termination, and the freeze point when one is set.
pub fn apply_solve(request: &mut Value, solve: &Value, solving: bool) {
    if let Some(freeze) = solve["freeze_before"].as_str() {
        request["freeze_before"] = json!(freeze);
    }
    if !solving {
        return;
    }
    let termination: Map<String, Value> = solve
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(k, v)| TERMINATION_KEYS.contains(&k.as_str()) && !v.is_null())
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if !termination.is_empty() {
        request["termination"] = Value::Object(termination);
    }
}

/// The plan with the settings' model parameters merged into its own
/// `parameters`.
pub fn with_params(plan: &mut Value, params: &Value) {
    let Some(params) = params.as_object().filter(|p| !p.is_empty()) else {
        return;
    };
    if !plan["parameters"].is_object() {
        plan["parameters"] = json!({});
    }
    if let Some(own) = plan["parameters"].as_object_mut() {
        own.extend(params.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weights_take_whole_numbers_up_to_a_million() {
        assert!(check(Some(&json!({"weights": {"a": 1_000_000}}))).is_ok());
        for bad in [json!(1_000_001), json!(-1), json!(1.5), json!(true)] {
            let error = check(Some(&json!({"weights": {"a": bad}}))).unwrap_err();
            assert_eq!(error.code, "invalid_weights", "{bad}");
        }
    }

    #[test]
    fn solve_settings_are_checked_by_key() {
        assert!(
            check(Some(
                &json!({"solve": {"seconds": 5, "freeze_before": "2027-03-03T06:00"}})
            ))
            .is_ok()
        );
        for bad in [
            json!({"seconds": 0}),
            json!({"freeze_before": "2027-03-03"}),
            json!({"best_score": 3}),
            json!({"minutes": 3}),
        ] {
            let error = check(Some(&json!({"solve": bad}))).unwrap_err();
            assert_eq!(error.code, "invalid_settings", "{bad}");
        }
        let error = check(Some(&json!({"other": {}}))).unwrap_err();
        assert_eq!(error.code, "invalid_settings");
    }

    #[test]
    fn later_layers_win_key_by_key() {
        let merged = merge(&[
            Some(&standard()),
            Some(&json!({"weights": {"a": 1, "b": 1}, "solve": {"seconds": 5}})),
            None,
            Some(&json!({"weights": {"b": 2}})),
        ]);
        assert_eq!(merged["weights"], json!({"a": 1, "b": 2}));
        assert_eq!(
            merged["solve"],
            json!({"seconds": 5, "unimproved_seconds": 20})
        );
    }

    // Upstream test_a_parameter_value_must_fit_its_kind_options_and_fields,
    // message for message.
    #[test]
    fn a_parameter_value_must_fit_its_kind_options_and_fields() {
        let pooling = json!({"kind": "string", "options": [
            {"value": "ALL", "label": "Anything"}, {"value": "NONE", "label": "Nothing"}]});
        assert_eq!(parameter_problem(&pooling, &json!("ALL")), None);
        assert_eq!(
            parameter_problem(&pooling, &json!("SOME")).as_deref(),
            Some("is one of ALL, NONE")
        );
        let adjust = json!({"kind": "object", "fields": [
            {"name": "multiplier", "kind": "number"}, {"name": "extraTime", "kind": "duration"}]});
        assert_eq!(
            parameter_problem(&adjust, &json!({"multiplier": 1.2, "extraTime": 5})),
            None
        );
        assert_eq!(
            parameter_problem(&adjust, &json!({"extraTime": 2.5})).as_deref(),
            Some("field \"extraTime\" is a duration")
        );
        assert_eq!(
            parameter_problem(&adjust, &json!({"speed": 3})).as_deref(),
            Some("has no field \"speed\"")
        );
        let holidays = json!({"kind": "array", "fields": [{"name": "date", "kind": "date"}]});
        assert_eq!(parameter_problem(&holidays, &json!(["2027-04-05"])), None);
        assert_eq!(
            parameter_problem(&holidays, &json!(["2027-04-05", "Easter"])).as_deref(),
            Some("item 2 is a date")
        );
        assert_eq!(
            parameter_problem(&json!({"kind": "duration"}), &Value::Null),
            None
        );
        assert_eq!(
            parameter_problem(&json!({"kind": "integer"}), &json!(true)).as_deref(),
            Some("is an integer")
        );
    }

    #[test]
    fn parameters_must_fit_their_kind_options_and_fields() {
        let described = json!({"model": "m", "parameters": [
            {"name": "n", "kind": "integer"},
            {"name": "mode", "kind": "string", "options": [{"value": "a"}, {"value": "b"}]},
            {"name": "o", "kind": "object", "fields": [{"name": "d", "kind": "date"}]},
        ]});
        assert!(
            check_params(
                &described,
                &json!({"n": 3, "mode": "a", "o": {"d": "2027-01-01"}})
            )
            .is_ok()
        );
        let codes = |params: Value| check_params(&described, &params).unwrap_err().code;
        assert_eq!(codes(json!({"x": 1})), "unknown_parameter");
        assert_eq!(codes(json!({"n": 1.5})), "invalid_parameter");
        assert_eq!(codes(json!({"mode": "c"})), "invalid_parameter");
        assert_eq!(codes(json!({"o": {"d": "soon"}})), "invalid_parameter");
        assert_eq!(codes(json!({"o": {"e": 1}})), "invalid_parameter");
    }
}
