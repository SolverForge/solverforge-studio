//! Project one failed mathematical check onto its dependencies. The reduced
//! assignment is evidence for that discrepancy only, never a replacement model.
use super::{Formulation, Result, Value, audit, json};
use worker_highs::worker::{Column, Row};

pub(super) fn reproduce(
    f: &Formulation,
    x: &[f64],
    claimed: Option<f64>,
    first: &Value,
) -> Result<Value> {
    let row = first["row"].as_u64().map(|i| i as usize);
    let column = first["column"].as_u64().map(|i| i as usize);
    let objective = first.get("reported").is_some();
    let mut keep = vec![false; f.columns.len()];
    let mut expected = first.to_owned();
    if let Some(i) = column {
        keep[i] = true;
        expected["column"] = json!(0);
    } else if let Some(i) = row {
        for &(j, _) in &f.rows[i].terms {
            keep[j] = true;
        }
        expected["row"] = json!(0);
    } else if objective {
        for (i, c) in f.columns.iter().enumerate() {
            keep[i] = c.cost != 0.;
        }
        for &(i, j, _) in &f.hessian {
            keep[i] = true;
            keep[j] = true;
        }
    } else {
        return Err("Unrecognized discrepancy".into());
    }

    let mut indices = vec![0; keep.len()];
    let mut source = Vec::new();
    let mut columns = Vec::new();
    for (i, c) in f.columns.iter().enumerate().filter(|(i, _)| keep[*i]) {
        indices[i] = source.len();
        source.push(i);
        columns.push(Column {
            name: None,
            lower: c.lower,
            upper: c.upper,
            integer: c.integer,
            cost: if objective { c.cost } else { 0. },
        });
    }
    let rows = row
        .into_iter()
        .map(|i| {
            let r = &f.rows[i];
            Row {
                name: None,
                lower: r.lower,
                upper: r.upper,
                terms: r.terms.iter().map(|&(j, a)| (indices[j], a)).collect(),
            }
        })
        .collect();
    let reduced = Formulation {
        columns,
        rows,
        maximize: f.maximize,
        offset: if objective { f.offset } else { 0. },
        hessian: if objective {
            f.hessian
                .iter()
                .map(|&(i, j, v)| (indices[i], indices[j], v))
                .collect()
        } else {
            Vec::new()
        },
    };
    let values: Vec<_> = source.iter().map(|&i| x[i]).collect();
    let claim = if objective { claimed } else { None };
    let (replay, _) = audit(&reduced, &values, claim, false)?;
    if replay["violations"][0] != expected {
        return Err("Reduced assignment did not reproduce the discrepancy".into());
    }
    let columns:Vec<_> = reduced.columns.iter().zip(&source).map(|(c,&i)|json!({"name":f.columns[i].name,"lower":c.lower,"upper":c.upper,"integer":c.integer,"cost":c.cost})).collect();
    let rows:Vec<_> = reduced.rows.iter().map(|r|json!({"name":row.and_then(|i|f.rows[i].name.as_deref()),"lower":r.lower,"upper":r.upper,"terms":r.terms})).collect();
    Ok(
        json!({"source_columns":source,"source_row":row,"columns":columns,"rows":rows,"values":values,"claimed":claim,"offset":reduced.offset,"hessian":reduced.hessian,"maximize":reduced.maximize,"replay":replay}),
    )
}
