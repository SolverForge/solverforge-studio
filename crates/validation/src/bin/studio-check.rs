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
        let request: Experiment = serde_json::from_reader(std::io::stdin().lock())?;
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
    if std::env::args_os().nth(2).as_deref() == Some(std::ffi::OsStr::new("routes")) {
        use studio_validation::routing::{Instance, Tours, full, pool};
        let instance = Instance::read(path)?;
        let mut args = std::env::args_os().skip(3);
        let op = args
            .next()
            .ok_or("expected input, check, decode, verify-pool, full or pool")?;
        let mut fleet = instance.nodes.len() - 1;
        let mut occupancy = Vec::new();
        if matches!(op.to_str(), Some("pool-limited" | "verify-pool-limited")) {
            #[derive(serde::Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Resources {
                fleet: usize,
                occupancy: Vec<pool::Occupancy>,
            }
            let limits: Resources = serde_json::from_slice(&std::fs::read(
                args.next().ok_or("missing resource schedule")?,
            )?)?;
            fleet = limits.fleet;
            occupancy = limits.occupancy;
        }
        let result = match op.to_str() {
            Some("input") => {
                let mut data = json!(instance);
                data["routes"] = if let Some(source) = args.next() {
                    let plan: Tours = serde_json::from_slice(&std::fs::read(source)?)?;
                    instance.verify(&plan)?;
                    json!(plan.routes)
                } else {
                    json!([])
                };
                data
            }
            Some("check" | "check-trace" | "decode") => {
                let text = std::fs::read_to_string(args.next().ok_or("missing solution")?)?;
                if op == "check-trace" {
                    instance.verify_snapshots(&text)?;
                }
                let plan: Tours = if op == "decode" {
                    Tours::from_solution(&text)?
                } else {
                    serde_json::from_str(&text)?
                };
                instance.verify(&plan)?;
                json!(plan)
            }
            Some("verify-pool" | "verify-pool-limited") => {
                let record: Value = serde_json::from_slice(&std::fs::read(
                    args.next().ok_or("missing pool receipt")?,
                )?)?;
                let mut plans = Vec::new();
                for source in args {
                    plans.push(serde_json::from_slice(&std::fs::read(source)?)?);
                }
                json!(pool::verify_with_slots(
                    &instance, &plans, fleet, &occupancy, &record
                )?)
            }
            Some("full" | "pool" | "pool-limited" | "pool-input") => {
                let lp = args.next().ok_or("missing output model")?;
                let seconds: f64 = args
                    .next()
                    .ok_or("missing seconds")?
                    .to_string_lossy()
                    .parse()?;
                if !(0.0..=3600.).contains(&seconds) || Path::new(&lp).exists() {
                    return Err("expected a new model path and 0–3600 seconds".into());
                }
                let mut plans = Vec::new();
                for source in args {
                    plans.push(serde_json::from_slice(&std::fs::read(source)?)?);
                }
                if op == "full" {
                    if !plans.is_empty() {
                        return Err("full formulation is cold only".into());
                    }
                    full::solve(&instance, Path::new(&lp), seconds)?
                } else {
                    let record = pool::select_with_slots(
                        &instance,
                        &plans,
                        fleet,
                        &occupancy,
                        Path::new(&lp),
                        seconds,
                    )?;
                    if op == "pool-input" {
                        let start = pool::verify_selection(&instance, &plans, fleet, &record)?;
                        let mut data = json!(instance);
                        data["routes"] = json!(start.routes);
                        data["master"] = record;
                        data
                    } else {
                        record
                    }
                }
            }
            _ => return Err("unknown route operation".into()),
        };
        println!("{result}");
        return Ok(());
    }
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
