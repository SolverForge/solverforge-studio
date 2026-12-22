//! Mathematical checks on one immutable source snapshot. No business mapping is inferred.
use serde_json::{Value, json};
use std::{error::Error, path::Path};
use worker_highs::{HighsJob, Outcome, worker::Formulation};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const TOL: f64 = 1e-7;

pub mod external;
mod reduction;

#[derive(Default)]
struct Peak {
    index: Option<usize>,
    value: f64,
}

impl Peak {
    fn observe(&mut self, i: usize, residual: f64) -> Result<()> {
        if residual > self.value {
            if !residual.is_finite() {
                return Err("residual overflow".into());
            }
            self.index = Some(i);
            self.value = residual;
        }
        Ok(())
    }

    fn report(self) -> Value {
        json!({"index":self.index,"value":self.value})
    }
}

fn magnitude(values: impl Iterator<Item = f64>) -> Option<[f64; 2]> {
    let mut values = values.map(f64::abs).filter(|v| v.is_finite() && *v > 0.);
    let first = values.next()?;
    Some(values.fold([first, first], |[lo, hi], v| [lo.min(v), hi.max(v)]))
}

fn audit(
    f: &Formulation,
    x: &[f64],
    objective: Option<f64>,
    relaxed: bool,
) -> Result<(Value, Value)> {
    if f.columns.len() != x.len() {
        return Err("wrong solution dimension".into());
    }
    let mut violations = Vec::new();
    let mut fractional = Vec::new();
    let mut reconstructed = f.offset;
    let mut bounds = Peak::default();
    let mut rows = Peak::default();
    let mut integrality = Peak::default();
    for (i, (c, &v)) in f.columns.iter().zip(x).enumerate() {
        reconstructed += c.cost * v;
        let gap = (c.lower - v).max(v - c.upper);
        bounds.observe(i, gap)?;
        if c.integer {
            integrality.observe(i, (v - v.round()).abs())?;
        }
        if gap > TOL {
            violations.push(json!({"column":i,"bound_residual":gap}));
        }
        if c.integer && (v - v.round()).abs() > TOL {
            fractional.push(i);
            if !relaxed {
                violations.push(json!({"column":i,"fractional":v}));
            }
        }
    }
    for &(i, j, v) in &f.hessian {
        reconstructed += v * x[i] * x[j] * if i == j { 0.5 } else { 1. };
    }
    if !reconstructed.is_finite() {
        return Err("objective overflow".into());
    }
    let mut row_details = Vec::with_capacity(f.rows.len());
    for (i, r) in f.rows.iter().enumerate() {
        let activity = r.terms.iter().map(|&(j, a)| x[j] * a).sum::<f64>();
        if !activity.is_finite() {
            return Err("row activity overflow".into());
        }
        let gap = (r.lower - activity).max(activity - r.upper);
        rows.observe(i, gap)?;
        row_details.push([activity, gap.max(0.)]);
        if gap > TOL {
            violations.push(json!({"row":i,"activity":activity,"residual":gap}));
        }
    }
    let feasible = violations.is_empty();
    let scale = reconstructed.abs().max(1.);
    let agreement = objective.map(|cost| (reconstructed - cost).abs() <= TOL * scale);
    if agreement == Some(false) {
        violations.push(json!({"reported":objective,"reconstructed":reconstructed,"scale":scale}));
    }
    // Keep diagnostics outside the immutable check compared by regression replay.
    let residuals = json!({"rows":rows.report(),"activity_and_violation":row_details,"bounds":bounds.report(),
        "integrality":integrality.report(),"relaxed":relaxed});
    Ok((
        json!({"consistent":violations.is_empty(),"feasible":feasible,"objective_agreement":agreement,
            "violations":violations,"fractional":fractional,"reconstructed":reconstructed,
            "tolerances":{"absolute":TOL,"integrality":TOL,"objective_relative":TOL,"objective_scale":scale}}),
        residuals,
    ))
}

// HiGHS can return an optimum on indefinite input. Certify the signed
// Hessian by weak diagonal dominance before allowing a quadratic solve.
fn certified(f: &Formulation) -> bool {
    let mut bounds = vec![(0.0, 0.0_f64); f.columns.len()];
    for &(i, j, v) in &f.hessian {
        if i == j {
            bounds[i].0 = if f.maximize { -v } else { v };
        } else {
            for k in [i, j] {
                let radius = bounds[k].1;
                let sum = radius + v.abs();
                bounds[k].1 = if radius == 0. || v == 0. {
                    sum
                } else {
                    sum.next_up()
                };
            }
        }
    }
    bounds.iter().all(|(diagonal, radius)| diagonal >= radius)
}

fn apply_limits(h: &HighsJob, limits: &Value, mip: bool, settings: &mut Value) -> Result<()> {
    let options = limits.as_object().ok_or("Expected solve limits")?;
    for (name, value) in options {
        match name.as_str() {
            "milliseconds" => {
                let ms = value
                    .as_u64()
                    .filter(|&v| v <= studio_project::revision::MAX_REVIEW_MS)
                    .ok_or("Expected 0 to 3600000 milliseconds")?;
                let seconds = ms as f64 / 1000.;
                h.set_double_option("time_limit", seconds)?;
                settings["seconds"] = json!(seconds);
            }
            "presolve" => {
                if !value.as_bool().ok_or("Expected a presolve flag")? {
                    h.disable_presolve()?;
                }
            }
            "nodes" | "iterations" => {
                let n = value
                    .as_u64()
                    .filter(|&v| v < i32::MAX as u64)
                    .ok_or("Invalid solve limit")? as i32;
                match (name.as_str(), mip) {
                    ("nodes", true) => h.set_int_option("mip_max_nodes", n)?,
                    ("iterations", false) => {
                        for key in [
                            "simplex_iteration_limit",
                            "ipm_iteration_limit",
                            "qp_iteration_limit",
                        ] {
                            h.set_int_option(key, n)?;
                        }
                    }
                    _ => return Err(
                        "Node limits require integers; iteration limits require a continuous solve"
                            .into(),
                    ),
                }
            }
            _ => return Err("Unknown solve limit".into()),
        }
    }
    settings["limits"] = json!(options);
    Ok(())
}

pub fn review(path: &Path, args: &Value) -> Result<Value> {
    let probe = args.get("without");
    if let Some(target) = probe
        && (!target.as_object().is_some_and(|o| o.len() == 1)
            || !matches!(
                args["mode"].as_str(),
                Some("original" | "completion" | "relaxation")
            ))
    {
        return Err("Select one row or pin for a diagnostic solve".into());
    }
    let mut report = review_once(path, args, None)?;
    let Some(target) = probe else {
        return Ok(report);
    };
    let row = target["row"].as_u64().and_then(|i| usize::try_from(i).ok());
    let pin = target["pin"].as_u64().and_then(|i| usize::try_from(i).ok());
    let mut trial = json!({"mode":args["mode"]});
    for key in ["pins", "limits"] {
        if let Some(value) = args.get(key) {
            trial[key] = value.to_owned();
        }
    }
    if let Some(i) = pin {
        let pins = trial["pins"].as_object_mut().ok_or("No pins to release")?;
        pins.remove(&i.to_string()).ok_or("Unknown pin")?;
        if pins.is_empty() {
            trial = json!({"mode":"original"});
            if let Some(limits) = args.get("limits") {
                trial["limits"] = limits.to_owned();
            }
        }
    } else if !row.is_some_and(|i| report["rows"].get(i).is_some()) {
        return Err("Unknown diagnostic row or pin".into());
    }
    if report["status"] != "infeasible" {
        report["probe"] =
            json!({"without":target,"status":"baseline_not_infeasible","result":"unknown"});
        return Ok(report);
    }
    // One explicit counterfactual on a fresh handle. Never promote its objective,
    // bound or assignment to a result on the unchanged source.
    let mut alternate = review_once(path, &trial, row)?;
    let result = if alternate["status"] == "infeasible" {
        "still_infeasible"
    } else if alternate["status"] != "numeric_failure"
        && alternate["check"]["consistent"] == true
        && alternate["values"].is_array()
    {
        "feasible_without"
    } else {
        "unknown"
    };
    report["probe"] = json!({"without":target,"status":alternate["status"],"result":result,
        "settings":alternate["settings"],"check":alternate["check"],"values":alternate["values"].take()});
    Ok(report)
}

fn assignment(input: &Value) -> Result<Vec<f64>> {
    input
        .as_array()
        .ok_or("Expected a complete assignment")?
        .iter()
        .map(|v| {
            v.as_f64()
                .filter(|v| v.is_finite())
                .ok_or_else(|| "Expected a finite value for each column".into())
        })
        .collect()
}

fn review_once(path: &Path, args: &Value, omitted: Option<usize>) -> Result<Value> {
    let mode = args["mode"].as_str().ok_or("missing mode")?;
    if !matches!(
        mode,
        "inspect" | "original" | "completion" | "relaxation" | "check"
    ) {
        return Err("unknown mode".into());
    }
    if mode != "check" && (args.get("values").is_some() || args.get("claimed").is_some()) {
        return Err("Assignments and claimed objectives require check mode".into());
    }
    let mut h = HighsJob::new()?;
    h.set_int_option("threads", 1)?;
    h.set_int_option("random_seed", 0)?;
    for (k, v) in [
        ("mip_rel_gap", 0.),
        ("mip_abs_gap", 0.),
        ("time_limit", 1.),
        ("primal_feasibility_tolerance", TOL),
        ("mip_feasibility_tolerance", TOL),
    ] {
        h.set_double_option(k, v)?;
    }
    h.read_model(path)?;
    let mut f = h.formulation()?;
    if let Some(i) = omitted {
        let row = f.rows.get_mut(i).ok_or("Missing diagnostic row")?;
        row.lower = f64::NEG_INFINITY;
        row.upper = f64::INFINITY;
        h.change_row_bounds(i, row.lower, row.upper)?;
    }
    let relaxed = mode == "relaxation";
    if relaxed {
        if !f.columns.iter().any(|c| c.integer) {
            return Err("no integer domains to relax".into());
        }
        h.relax_integrality()?;
    }
    if mode == "completion" {
        let pins = args["pins"]
            .as_object()
            .filter(|p| !p.is_empty())
            .ok_or("missing pins")?;
        for (key, value) in pins {
            let i = key.parse::<usize>()?;
            if i.to_string() != *key {
                return Err("invalid column index".into());
            }
            let c = f.columns.get(i).ok_or("unknown column")?;
            let x = value.as_f64().ok_or("invalid pin")?;
            if !x.is_finite() || x < c.lower || x > c.upper || (c.integer && x.fract() != 0.) {
                return Err(format!("pin outside domain at column {i}").into());
            }
            h.pin_col(i, x)?;
        }
    } else if args.get("pins").is_some() {
        return Err("pins require completion mode".into());
    }
    let mut min = f64::INFINITY;
    let mut max = 0_f64;
    let mut nz = 0;
    let rows: Vec<_> = f
        .rows
        .iter()
        .map(|r| {
            for &(_, v) in &r.terms {
                min = min.min(v.abs());
                max = max.max(v.abs());
                nz += 1;
            }
            json!({"name":r.name,"lower":r.lower,"upper":r.upper,"terms":r.terms})
        })
        .collect();
    let columns:Vec<_>=f.columns.iter().map(|c|json!({"name":c.name,"lower":c.lower,"upper":c.upper,"integer":c.integer,"cost":c.cost})).collect();
    let mut report = json!({"mode":mode,"highs":h.version()?,"sense":if f.maximize{"maximize"}else{"minimize"},"offset":f.offset,"rows":rows,"columns":columns,"hessian":f.hessian,"nonzeros":nz,"coefficient_range":if nz==0 {None}else{Some([min,max])},"domain_verdict":"unknown","status":"inspected","pins":args["pins"],"settings":{"threads":1,"seed":0,"seconds":1,"absolute_gap":0,"relative_gap":0,"tolerance":TOL}});
    report["magnitudes"] = json!({
        "matrix":report["coefficient_range"],
        "linear":magnitude(f.columns.iter().map(|c|c.cost)),
        "quadratic":magnitude(f.hessian.iter().map(|t|t.2)),
        "bounds":magnitude(f.columns.iter().flat_map(|c|[c.lower,c.upper])),
        "rows":magnitude(f.rows.iter().flat_map(|r|[r.lower,r.upper]))
    });
    let supported = f.hessian.is_empty() || certified(&f);
    report["supported"] = json!(supported);
    let mip = !relaxed && f.columns.iter().any(|c| c.integer);
    if let Some(start) = args.get("start") {
        if mode != "original" || !mip {
            return Err("A starting assignment requires an original integer solve".into());
        }
        let values = assignment(start)?;
        let (check, _) = audit(&f, &values, None, false)?;
        if check["feasible"] != true {
            return Err(
                "Starting assignment violates the source model. Check the assignment first.".into(),
            );
        }
        h.set_start(&values)?;
        report["start"] = json!({"values":values,"objective":check["reconstructed"]});
    }
    if let Some(limits) = args.get("limits") {
        if matches!(mode, "inspect" | "check") {
            return Err("Limits require a solve".into());
        }
        apply_limits(&h, limits, mip, &mut report["settings"])?;
    }
    if mode == "inspect" {
        return Ok(report);
    }
    if mode == "check" {
        // A dense vector identifies each original column exactly once, including
        // unnamed auxiliaries. Never optimize a missing value during a check.
        let values = assignment(&args["values"])?;
        let claimed = args
            .get("claimed")
            .map(|v| {
                v.as_f64()
                    .filter(|v| v.is_finite())
                    .ok_or("Invalid objective")
            })
            .transpose()?;
        let (check, residuals) = audit(&f, &values, claimed, false)?;
        report["residuals"] = residuals;
        if let Some(first) = check["violations"].get(0) {
            report["reduced"] = reduction::reproduce(&f, &values, claimed, first)?;
        }
        report["status"] = json!(if check["feasible"] != true {
            "infeasible"
        } else if check["objective_agreement"] == false {
            "objective_mismatch"
        } else {
            "feasible"
        });
        report["objective"] = json!(check["reconstructed"]);
        report["claimed"] = json!(claimed);
        report["values"] = json!(values);
        report["check"] = check;
        return Ok(report);
    }
    if !supported {
        return Err("Quadratic curvature is not certified by signed diagonal dominance".into());
    }
    let (status, bound, solution) = match h.run()? {
        Outcome::Optimal {
            objective,
            bound,
            values,
        } => ("optimal", Some(bound), Some((objective, values))),
        Outcome::Limit {
            native_status,
            reason,
            incumbent,
            bound,
        } => {
            report["native_status"] = json!(native_status);
            (reason, bound, incumbent)
        }
        Outcome::Infeasible => {
            if let Some(conflict) = h.conflict() {
                report["conflict"] = json!({"columns":conflict.columns,"rows":conflict.rows});
            }
            ("infeasible", None, None)
        }
        Outcome::Unbounded => ("unbounded", None, None),
        Outcome::InfeasibleOrUnbounded => ("infeasible_or_unbounded", None, None),
        Outcome::Interrupted => ("interrupted", None, None),
        Outcome::NumericFailure => ("numeric_failure", None, None),
        Outcome::Unknown => ("unknown", None, None),
    };
    report["status"] = json!(status);
    if mip {
        report["nodes"] = json!(h.mip_nodes());
        if solution.is_some() {
            report["native_gap"] = json!(h.mip_gap());
        }
    }
    report["bound"] = json!(bound);
    if let Some((objective, x)) = solution {
        let (check, residuals) = audit(&f, &x, Some(objective), relaxed)?;
        report["residuals"] = residuals;
        if let Some(pins) = args["pins"].as_object() {
            for (key, value) in pins {
                if (x[key.parse::<usize>()?] - value.as_f64().ok_or("invalid pin")?).abs() > TOL {
                    return Err("completion violated a fixed decision".into());
                }
            }
        }
        report["check"] = check;
        if report["check"]["consistent"] != true {
            report["status"] = json!("numeric_failure");
            report["bound"] = Value::Null;
            return Ok(report);
        }
        if let Some(b) = bound {
            let gap = if f.maximize {
                b - objective
            } else {
                objective - b
            };
            if gap < -TOL || !gap.is_finite() {
                report["status"] = json!("numeric_failure");
                report["bound"] = Value::Null;
            } else {
                report["absolute_gap"] = json!(gap.max(0.));
                if objective.abs() > TOL {
                    report["relative_gap"] = json!(gap.max(0.) / objective.abs());
                }
            }
        }
        report["values"] = json!(x);
        report["objective"] = json!(objective);
    }
    Ok(report)
}
