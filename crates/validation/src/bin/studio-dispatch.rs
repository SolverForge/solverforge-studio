//! One-shot inspection of the supplied dispatch fixture. Never infer a mapping
//! for an unfamiliar LP just because some variable names match.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{error::Error, path::Path};
use studio_project::{Assignment, Candidate, DecisionId, Verdict};
use studio_validation::{Instance, dispatch_mapping, judge};
use worker_highs::{HighsJob, Outcome};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const SOURCE: &[u8] = include_bytes!("../../../../docs/studio/case/load.lp");
const COLUMNS: [(&str, &str, &str); 2] = [("C-100", "a2", "a3"), ("C-101", "b2", "b3")];

fn model(path: &Path) -> Result<HighsJob> {
    let h = HighsJob::new()?;
    h.set_int_option("threads", 1)?;
    h.set_double_option("mip_rel_gap", 0.)?;
    h.set_double_option("mip_abs_gap", 0.)?;
    h.set_double_option("time_limit", 0.5)?;
    h.read_model(path)?;
    Ok(h)
}

fn fix(h: &HighsJob, two: &str, three: &str, van: &str) -> Result<()> {
    let x = match van {
        "van-2" => 1.,
        "van-3" => 0.,
        _ => return Err("unknown vehicle".into()),
    };
    h.pin_col(h.col_index(two)?, x)?;
    h.pin_col(h.col_index(three)?, 1. - x)?;
    Ok(())
}

fn inspect(path: &Path, vans: [&str; 2], pin: Option<(&str, &str)>) -> Result<Value> {
    let mut candidate = Candidate {
        schema_version: 1,
        instance_digest: format!("{:x}", Sha256::digest(SOURCE)),
        ..Default::default()
    };
    let mut original = model(path)?;
    let instance = Instance::load_case();
    let mut loads = instance.vans.map(|v| v.start_load);
    let mut minutes = 0;
    for ((id, two, three), van) in COLUMNS.into_iter().zip(vans) {
        fix(&original, two, three, van)?;
        let (_, units, cost) = instance
            .crates
            .iter()
            .find(|c| c.0 == id)
            .ok_or("missing crate")?;
        loads[instance
            .vans
            .iter()
            .position(|v| v.id == van)
            .ok_or("unknown van")?] += units;
        if van == "van-2" {
            minutes += cost;
        }
        candidate.assignments.insert(
            DecisionId(id.into()),
            Assignment {
                original: van.into(),
                normalized: van.into(),
                unit: "vehicle_id".into(),
            },
        );
    }
    if let Some((id, van)) = pin {
        candidate.pins.insert(DecisionId(id.into()), van.into());
    }
    let mut report = judge(&instance, &candidate);
    let score =
        dispatch::assignment::evaluate(&[(COLUMNS[0].0, vans[0]), (COLUMNS[1].0, vans[1])])?;
    report.original_feasibility = match original.run()? {
        Outcome::Optimal { objective, .. } if (objective - f64::from(minutes)).abs() < 1e-8 => {
            Verdict::Pass
        }
        Outcome::Infeasible => Verdict::Fail,
        _ => return Err("original model inconclusive or objective mismatch".into()),
    };
    report.implementation_agreement = if (score.hard() == 0)
        == (report.original_feasibility == Verdict::Pass)
        && score.soft() == -i64::from(minutes)
    {
        Verdict::Pass
    } else {
        Verdict::Fail
    };
    Ok(
        json!({"candidate":candidate,"digest":candidate.signature(),"report":report,"loads":loads,"minutes":minutes,"score":score}),
    )
}

fn repair(path: &Path, locked: &str) -> Result<Value> {
    let mut h = model(path)?;
    let &(_, two, three) = COLUMNS
        .iter()
        .find(|c| c.0 == locked)
        .ok_or("unknown pin")?;
    fix(&h, two, three, "van-3")?;
    let Outcome::Optimal {
        values,
        objective,
        bound,
    } = h.run()?
    else {
        return Err("restricted repair not proven optimal".into());
    };
    let mut vans = [""; 2];
    for (van, (_, two, three)) in vans.iter_mut().zip(COLUMNS) {
        let x = values[h.col_index(two)?];
        let y = values[h.col_index(three)?];
        *van = if (x - 1.).abs() < 1e-8 && y.abs() < 1e-8 {
            "van-2"
        } else if x.abs() < 1e-8 && (y - 1.).abs() < 1e-8 {
            "van-3"
        } else {
            return Err("non-binary repair".into());
        };
    }
    let mut child = inspect(path, vans, Some((locked, "van-3")))?;
    if child["report"].as_object().is_none()
        || [
            "implementation_agreement",
            "domain_feasibility",
            "original_feasibility",
        ]
        .iter()
        .any(|k| child["report"][k] != "pass")
        || (bound - objective).abs() > 1e-8
        || (child["minutes"].as_f64().ok_or("missing cost")? - objective).abs() > 1e-8
    {
        return Err("repair did not pass independent checks".into());
    }
    child["restricted_bound"] = json!(bound);
    Ok(child)
}

fn main() -> Result<()> {
    let arg = std::env::args_os().nth(1).ok_or("missing snapshot")?;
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
        if let Some(text) = args["dispatch_plan"].as_str() {
            if bytes != SOURCE || cfg!(feature = "seed-capacity-fault") {
                return Err("untrusted dispatch source or worker".into());
            }
            let pinned = args["pinned"].as_bool().ok_or("missing pin policy")?;
            let checked =
                studio_validation::dispatch::solution::check(text.as_bytes(), pinned, SOURCE);
            let result = match checked {
                Err(error) => json!({"error":error.to_string()}),
                Ok(check) if check["valid"] != true => {
                    let reason = check["report"]["violations"][0]["constraint"]
                        .as_str()
                        .unwrap_or("Claimed score does not match the assignments");
                    json!({"error":reason})
                }
                Ok(check) => {
                    let assignments = &check["candidate"]["assignments"];
                    let vans = COLUMNS.map(|(id, _, _)| {
                        assignments[id]["normalized"].as_str().unwrap_or_default()
                    });
                    let plan = inspect(path, vans, pinned.then_some(("C-101", "van-2")))?;
                    if plan["candidate"] != check["candidate"]
                        || plan["minutes"] != check["minutes"]
                    {
                        return Err("Imported decisions differ from checked plan".into());
                    }
                    json!({"plan":plan})
                }
            };
            println!("{}", json!({"digest":digest,"dispatch_result":result}));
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
    if std::fs::read(path)? != SOURCE {
        return Err("unmapped formulation".into());
    }
    let parent = inspect(path, ["van-3", "van-3"], None)?;
    let a = repair(path, "C-100")?;
    let b = repair(path, "C-101")?;
    println!(
        "{}",
        json!({"parent":parent,"repairs":{"C-101":a,"C-100":b},"mapping":dispatch_mapping(),"source":std::str::from_utf8(SOURCE)?,"highs":HighsJob::new()?.version()?,"seeded":cfg!(feature="seed-capacity-fault")})
    );
    Ok(())
}
