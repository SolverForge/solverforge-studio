//! Export declarations are evidence, never instructions to launch a process.
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Export {
    schema: String,
    source_sha256: String,
    generator: String,
    working_directory: String,
    arguments: Vec<String>,
    environment: String,
    inputs: Vec<Input>,
    units: Option<String>,
    #[serde(default)]
    assumptions: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    name: String,
    sha256: String,
}

pub(super) fn inspect(bytes: &[u8], source: &str, manifest: &Value) -> Result<Value, &'static str> {
    let export: Export = serde_json::from_slice(bytes).map_err(|_| "Invalid export declaration")?;
    if export.schema != "studio-export/1" || export.source_sha256 != source {
        return Err("Export schema or source digest mismatch");
    }
    if [
        &export.generator,
        &export.working_directory,
        &export.environment,
    ]
    .iter()
    .any(|s| s.trim().is_empty())
        || export.assumptions.iter().any(|s| s.trim().is_empty())
    {
        return Err("Missing generator, working directory, environment or assumption");
    }
    let mut names = HashSet::new();
    let mut inputs = Vec::new();
    for input in &export.inputs {
        if input.name.trim().is_empty()
            || !names.insert(&input.name)
            || input.sha256.len() != 64
            || !input
                .sha256
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return Err("Expected distinct named inputs with lowercase SHA-256 digests");
        }
        // Never follow a path supplied by an export. Compare only captured bytes.
        let status = match manifest[&input.name].as_str() {
            None => "not_captured",
            Some(found) if found == input.sha256 => "matches",
            Some(_) => "differs",
        };
        inputs.push(json!({"name":input.name,"sha256":input.sha256,"status":status,"snapshot_sha256":manifest[&input.name]}));
    }
    Ok(
        json!({"generator":export.generator,"working_directory":export.working_directory,
        "arguments":export.arguments,"environment":export.environment,"inputs":inputs,
        "units":export.units.filter(|u| !u.trim().is_empty()),"assumptions":export.assumptions}),
    )
}
