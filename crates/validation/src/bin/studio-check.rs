//! One-shot formulation checks. Never infer a mapping
//! for an unfamiliar LP just because some variable names match.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{error::Error, path::Path};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() -> Result<()> {
    let Some(arg) = std::env::args_os().nth(1) else {
        // The constrained workbench launcher sends one request over stdin.
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Experiment {
            snapshot: std::path::PathBuf,
            mapping: Value,
            assignments: Value,
            variable: String,
        }
        // Studio keeps the control pipe open until the worker exits. The
        // newline ends the request; waiting for EOF would deadlock both sides.
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        let request: Experiment = serde_json::from_str(&line)?;
        let result = studio_validation::check::experiment(
            &request.snapshot,
            &serde_json::to_vec(&request.mapping)?,
            &request.assignments,
            &request.variable,
        );
        let event = match result {
            Ok(report) => json!({"event":"judged","report":report}),
            Err(error) => {
                json!({"event":"error","error":{"code":"validation_unknown","message":error.to_string()}})
            }
        };
        println!("{event}");
        return Ok(());
    };
    let path = Path::new(&arg);
    if let Some(op @ ("solver-request" | "solver-check")) = std::env::args_os()
        .nth(2)
        .as_deref()
        .and_then(|s| s.to_str())
    {
        use studio_validation::formulation::external;
        let settings: Value = serde_json::from_slice(&std::fs::read(
            std::env::args_os()
                .nth(3)
                .ok_or("missing settings JSON file")?,
        )?)?;
        let output = if op == "solver-request" {
            external::request(path, &settings)?
        } else {
            external::validate(path, &settings, std::io::stdin().lock())?
        };
        println!("{output}");
        return Ok(());
    }
    if std::env::args_os().nth(2).as_deref() == Some(std::ffi::OsStr::new("review")) {
        let args: Value = serde_json::from_reader(std::io::stdin().lock())?;
        let bytes = std::fs::read(path)?;
        let digest = format!("{:x}", Sha256::digest(&bytes));
        if let Some(mapping) = args.get("mapping_document") {
            let evaluate = if args["recheck"] == true {
                studio_validation::check::recheck
            } else {
                studio_validation::check::inspect
            };
            let output = match evaluate(path, &serde_json::to_vec(mapping)?, &args["request"]) {
                Ok(result) => result,
                Err(error) => json!({"digest":digest,"error":error.to_string()}),
            };
            println!("{output}");
            return Ok(());
        }
        let result = match studio_validation::formulation::review(path, &args) {
            Ok(report) => json!({"digest":digest,"report":report}),
            Err(error) => {
                let code = match error.downcast_ref::<worker_highs::HighsError>() {
                    Some(
                        worker_highs::HighsError::EmptyModel
                        | worker_highs::HighsError::Api {
                            op: "read_model", ..
                        },
                    ) => "bad_input",
                    _ => "validation_unknown",
                };
                json!({"digest":digest,"code":code,"error":error.to_string()})
            }
        };
        println!("{result}");
        return Ok(());
    }
    if let Some(mapping) = std::env::args_os().nth(2) {
        let request = match std::env::args_os().nth(3) {
            Some(file) => serde_json::from_slice(&std::fs::read(file)?)?,
            None => json!({}),
        };
        let result = studio_validation::check::inspect(path, &std::fs::read(mapping)?, &request)?;
        println!("{result}");
        return Ok(());
    }
    Err("Supply an LP or MPS file and its mapping path".into())
}
