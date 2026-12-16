//! Restricted master for interchangeable vehicles with one tour per vehicle.
use super::{Instance, Result, Tours};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fmt::Write, path::Path, time::Instant};
use worker_highs::{HighsJob, Outcome};

/// A restricted bound cannot certify a claim about all feasible routes.
/// Recheck the ordered customer lists against their cited source incumbents.
pub fn verify_selection(
    instance: &Instance,
    plans: &[Tours],
    fleet: usize,
    record: &Value,
) -> Result<Tours> {
    if record["scope"] != "restricted_pool"
        || record.get("bound").is_some()
        || record.get("global_bound").is_some()
        || !matches!(
            record["status"].as_str(),
            Some("pool_optimal" | "pool_limit" | "fallback")
        )
    {
        return Err("a route pool only establishes a restricted bound".into());
    }
    let selected: Tours = serde_json::from_value(record["plan"].clone())?;
    instance.verify(&selected)?;
    for plan in plans {
        instance.verify(plan)?;
    }
    let (parent, best) = plans
        .iter()
        .enumerate()
        .filter(|(_, p)| p.routes.len() <= fleet)
        .min_by_key(|(_, p)| p.cost)
        .ok_or("no fleet-compatible start")?;
    let bound = record["restricted_bound"].as_f64();
    if selected.routes.len() > fleet
        || selected.cost > best.cost
        || record["fallback"] != parent
        || record["fallback_cost"] != best.cost
        || bound.is_some_and(|b| b > selected.cost as f64 + 1e-6)
        || (record["status"] == "pool_optimal"
            && bound.is_none_or(|b| (b - selected.cost as f64).abs() > 1e-6))
    {
        return Err("inconsistent restricted result".into());
    }
    let origins = record["origins"].as_array().ok_or("missing origins")?;
    if origins.len() != selected.routes.len() {
        return Err("incomplete route provenance".into());
    }
    let mut common = vec![true; plans.len()];
    for (route, claimed) in selected.routes.iter().zip(origins) {
        let mut sources = Vec::new();
        for (i, p) in plans.iter().enumerate() {
            if p.routes.contains(route) {
                sources.push(i);
            } else {
                common[i] = false;
            }
        }
        if sources.is_empty() || claimed != &json!(sources) {
            return Err("incorrect route provenance".into());
        }
    }
    if record["mixed"] != !common.contains(&true) {
        return Err("incorrect mixing claim".into());
    }
    Ok(selected)
}

pub fn select(
    instance: &Instance,
    plans: &[Tours],
    fleet: usize,
    path: &Path,
    seconds: f64,
) -> Result<Value> {
    let started = Instant::now();
    let mut pool = BTreeMap::new();
    let mut fallback = None;
    for (source, plan) in plans.iter().enumerate() {
        let costs = instance.verify(plan)?;
        if plan.routes.len() <= fleet && fallback.is_none_or(|(cost, _)| plan.cost < cost) {
            fallback = Some((plan.cost, source));
        }
        for (route, cost) in plan.routes.iter().zip(costs) {
            pool.entry(route)
                .or_insert_with(|| (cost, Vec::new()))
                .1
                .push(source);
        }
    }
    let (best, parent) = fallback.ok_or("no complete fleet-compatible incumbent in pool")?;
    let mut lp = String::from("Minimize\n cost:");
    let mut cover = vec![String::new(); instance.nodes.len()];
    let mut fleet_row = String::new();
    for (i, (route, (cost, _))) in pool.iter().enumerate() {
        write!(lp, " + {cost} y{i}")?;
        write!(fleet_row, " + y{i}")?;
        for &id in route.iter() {
            write!(cover[id], " + y{i}")?;
        }
    }
    writeln!(lp, "\nSubject To\n fleet:{fleet_row} <= {fleet}")?;
    for (id, row) in cover.iter().enumerate().skip(1) {
        if row.is_empty() {
            return Err(format!("pool lacks customer {id}").into());
        }
        writeln!(lp, " serve{id}:{row} = 1")?;
    }
    writeln!(lp, "Binary")?;
    for i in 0..pool.len() {
        writeln!(lp, " y{i}")?;
    }
    writeln!(lp, "End")?;
    std::io::Write::write_all(&mut std::fs::File::create_new(path)?, lp.as_bytes())?;
    let mut h = HighsJob::new()?;
    h.set_int_option("threads", 1)?;
    h.set_double_option("mip_rel_gap", 0.)?;
    h.set_double_option("mip_abs_gap", 0.)?;
    h.read_model(path)?;
    let mut start = vec![0.; pool.len()];
    let mut columns = Vec::new();
    for (i, (_, (_, sources))) in pool.iter().enumerate() {
        let col = h.col_index(&format!("y{i}"))?;
        columns.push(col);
        if sources.contains(&parent) {
            start[col] = 1.;
        }
    }
    h.set_start(&start)?;
    h.set_double_option(
        "time_limit",
        (seconds - started.elapsed().as_secs_f64()).max(0.),
    )?;
    let solve_start = Instant::now();
    let (cost, values, bound, status) = match h.run()? {
        Outcome::Optimal {
            objective,
            values,
            bound,
        } => (objective, values, Some(bound), "pool_optimal"),
        Outcome::Limit {
            incumbent: Some((cost, values)),
            bound,
            ..
        } => (cost, values, bound, "pool_limit"),
        Outcome::Limit {
            incumbent: None,
            bound,
            ..
        } => (best as f64, start, bound, "fallback"),
        other => return Err(format!("restricted master: {other:?}").into()),
    };
    let decode_start = Instant::now();
    let mut routes = Vec::new();
    let mut origins = Vec::new();
    for ((route, (_, sources)), col) in pool.iter().zip(columns) {
        let v = values[col];
        if !v.is_finite() || v.abs().min((1. - v).abs()) > 1e-6 {
            return Err("nonbinary selection".into());
        }
        if v > 0.5 {
            routes.push((*route).clone());
            origins.push(sources);
        }
    }
    let selected = Tours {
        routes,
        cost: cost.round() as i64,
        hard: 0,
    };
    instance.verify(&selected)?;
    if !cost.is_finite()
        || selected.routes.len() > fleet
        || selected.cost > best
        || (cost - selected.cost as f64).abs() > 1e-6
        || bound.is_some_and(|b| b > cost + 1e-6)
    {
        return Err("rejected pool result".into());
    }
    let mixed = !(0..plans.len()).any(|i| origins.iter().all(|sources| sources.contains(&i)));
    Ok(
        json!({"scope":"restricted_pool","plan":selected,"origins":origins,"mixed":mixed,"routes_available":pool.len(),"fallback":parent,"fallback_cost":best,"restricted_bound":bound,"status":status,"master_ms":started.elapsed().as_millis(),"build_us":(solve_start-started).as_micros(),"solve_us":(decode_start-solve_start).as_micros(),"decode_us":decode_start.elapsed().as_micros()}),
    )
}
