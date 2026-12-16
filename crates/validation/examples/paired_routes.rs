//! Revalidate the public scenario B archive before computing paired effects.
use serde_json::{Value, json};
use std::{error::Error, fs::read_to_string, path::PathBuf};
use studio_project::paired::{Observation, contrast};
use studio_validation::routing::{Instance, Tours};

fn main() -> Result<(), Box<dyn Error>> {
    let root = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("expected archive directory")?,
    );
    let contract: Value = serde_json::from_str(&read_to_string(root.join("contract.json"))?)?;
    let matrix = read_to_string(root.join("matrix.tsv"))?;
    let raw = read_to_string(root.join("rows.jsonl"))?;
    let rows: Vec<Observation> = raw
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    if rows.len() != matrix.lines().count()
        || contract["candidate"] != "lean"
        || contract["credit_ms"] != 5500
    {
        return Err("incomplete or unexpected trial contract".into());
    }
    for (r, expected) in rows.iter().zip(matrix.lines()) {
        if format!("{}\t{}\t{}\t{}", r.split, r.case, r.seed, r.arm) != expected
            || r.elapsed_s.is_none()
            || r.cpu_s.is_none()
            || r.credit != (r.state == "valid" && r.elapsed_s.is_some_and(|s| s <= 5.5))
            || r.cost.is_some() != (r.state == "valid")
        {
            return Err(format!("receipt mismatch: {expected}").into());
        }
        if let Some(cost) = r.cost {
            let instance = Instance::read(&root.join(format!("{}.vrp", r.case)))?;
            let text =
                read_to_string(root.join(format!("{}-{}-{}/result", r.case, r.seed, r.arm)))?;
            let tours = if r.arm == "hgs" {
                Tours::from_solution(&text)?
            } else {
                serde_json::from_str(&text)?
            };
            instance.verify(&tours)?;
            if tours.cost != cost {
                return Err("cost changed".into());
            }
        }
    }
    let mut effects = Vec::new();
    for split in ["train", "protected", "reserved"] {
        for (left, right) in [("baseline", "lean"), ("hgs", "lean"), ("hgs", "baseline")] {
            effects.push(contrast(&rows, split, left, right)?);
        }
        if split != "reserved" {
            effects.push(contrast(&rows, split, "baseline", "wide")?);
        }
    }
    println!(
        "{}",
        json!({"contract":contract,"attempts":rows.len(),"eligible":rows.iter().filter(|r|r.credit).count(),"cpu_s":rows.iter().filter_map(|r|r.cpu_s).sum::<f64>(),"trial_s":rows.iter().filter_map(|r|r.elapsed_s).sum::<f64>(),"comparisons":effects,"promotion":"inconclusive: public exploratory split, no isolated custodian"})
    );
    Ok(())
}
