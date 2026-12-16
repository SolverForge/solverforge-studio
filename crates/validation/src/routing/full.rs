//! Full directed CVRP on small cases. Positive delivery quantities eliminate
//! customer-only cycles through the cumulative load inequalities.
use super::{Instance, Result, Tours};
use serde_json::{Value, json};
use std::{fmt::Write, path::Path, time::Instant};
use worker_highs::{HighsJob, Outcome};

pub fn solve(instance: &Instance, path: &Path, seconds: f64) -> Result<Value> {
    let started = Instant::now();
    let n = instance.nodes.len();
    if !(2..=64).contains(&n) {
        return Err("full CVRP requires 1–63 customers".into());
    }
    let q = instance.capacity;
    let mut lp = String::from("Minimize\n cost:");
    let mut binary = String::new();
    let mut limits = String::new();
    let mut constraints = String::new();
    for i in 0..n {
        let mut incoming = String::new();
        let mut outgoing = String::new();
        for j in (0..n).filter(|&j| j != i) {
            write!(lp, " + {} x{i}_{j}", instance.distance(i, j))?;
            writeln!(binary, " x{i}_{j}")?;
            write!(incoming, " + x{j}_{i}")?;
            write!(outgoing, " + x{i}_{j}")?;
            if i != 0 && j != 0 {
                writeln!(
                    constraints,
                    " load{i}_{j}: u{j} - u{i} - {q} x{i}_{j} >= {}",
                    instance.nodes[j].2 - q
                )?;
            }
        }
        if i != 0 {
            writeln!(constraints, " in{i}:{incoming} = 1\n out{i}:{outgoing} = 1")?;
            writeln!(limits, " {} <= u{i} <= {q}", instance.nodes[i].2)?;
        }
    }
    write!(
        lp,
        "\nSubject To\n{constraints}Bounds\n{limits}Binary\n{binary}End\n"
    )?;
    std::io::Write::write_all(&mut std::fs::File::create_new(path)?, lp.as_bytes())?;
    let mut h = HighsJob::new()?;
    h.set_int_option("threads", 1)?;
    h.set_double_option("mip_rel_gap", 0.)?;
    h.set_double_option("mip_abs_gap", 0.)?;
    h.read_model(path)?;
    h.set_double_option(
        "time_limit",
        (seconds - started.elapsed().as_secs_f64()).max(0.),
    )?;
    let (cost, values, bound, status) = match h.run()? {
        Outcome::Optimal {
            objective,
            values,
            bound,
        } => (objective, values, Some(bound), "optimal"),
        Outcome::Limit {
            incumbent: Some((cost, values)),
            bound,
            ..
        } => (cost, values, bound, "limit"),
        Outcome::Limit {
            incumbent: None,
            bound,
            ..
        } => {
            return Ok(
                json!({"scope":"full_instance","status":"no_incumbent","bound":bound,"plan":null}),
            );
        }
        other => return Err(format!("full formulation: {other:?}").into()),
    };
    let mut arcs = vec![Vec::new(); n];
    for (i, destinations) in arcs.iter_mut().enumerate() {
        for j in (0..n).filter(|&j| j != i) {
            let x = values[h.col_index(&format!("x{i}_{j}"))?];
            if !x.is_finite() || x.abs().min((1. - x).abs()) > 1e-6 {
                return Err("fractional arc".into());
            }
            if x > 0.5 {
                destinations.push(j);
            }
        }
        if i != 0 && destinations.len() != 1 {
            return Err("invalid successor count".into());
        }
    }
    let mut routes = Vec::new();
    let mut visited = vec![false; n];
    for &first in &arcs[0] {
        let mut route = Vec::new();
        let mut id = first;
        while id != 0 {
            if std::mem::replace(&mut visited[id], true) {
                return Err("repeated route node".into());
            }
            route.push(id);
            id = arcs[id][0];
        }
        routes.push(route);
    }
    let plan = Tours {
        routes,
        cost: cost.round() as i64,
        hard: 0,
    };
    instance.verify(&plan)?;
    if !cost.is_finite()
        || (cost - plan.cost as f64).abs() > 1e-6
        || bound.is_some_and(|b| !b.is_finite() || b > cost + 1e-6)
    {
        return Err("invalid full result".into());
    }
    // Every feasible objective is integral. Keep the native dual value for audit.
    let certified = if status == "optimal" {
        if bound.is_none_or(|b| (b - plan.cost as f64).abs() > 1e-6) {
            return Err("optimality claim disagrees with integer objective".into());
        }
        Some(plan.cost as f64)
    } else {
        bound
    };
    Ok(
        json!({"scope":"full_instance","status":status,"bound":certified,"native_bound":bound,"plan":plan,"elapsed_ms":started.elapsed().as_millis()}),
    )
}
