use super::{Result, invalid};
use serde_json::{Value, json};

// The checked load.lp snapshot maps each crate to two ordered binary choices.
// A capacity row counts new assignments, not the van's preloaded crates.
pub(super) fn changes(dossier: &Value, proposal: &Value) -> Result<Value> {
    let mapping = dossier["mapping"].as_array().ok_or_else(invalid)?;
    let entry = |id: &str| {
        mapping
            .iter()
            .find(|m| m["business_id"] == id)
            .ok_or_else(invalid)
    };
    let assignments = |plan: &Value| -> Result<[String; 2]> {
        let vehicle = |id: &str| {
            plan["candidate"]["assignments"][id]["normalized"]
                .as_str()
                .filter(|v| matches!(*v, "van-2" | "van-3"))
                .map(str::to_owned)
                .ok_or_else(invalid)
        };
        Ok([vehicle("C-100")?, vehicle("C-101")?])
    };
    let old = assignments(&dossier["parent"])?;
    let new = assignments(&proposal["plan"])?;
    let mut columns = Vec::new();
    let mut rows = Vec::new();
    for (index, (van, id)) in [("van-2", "Van 2 capacity"), ("van-3", "Van 3 capacity")]
        .into_iter()
        .enumerate()
    {
        for (i, crate_id) in ["C-100", "C-101"].into_iter().enumerate() {
            if old[i] == new[i] {
                continue;
            }
            if proposal["entity"] != crate_id || proposal["destination"] != new[i] {
                return Err(invalid());
            }
            let symbol = entry(crate_id)?["source_variables"][index]
                .as_str()
                .ok_or_else(invalid)?;
            columns.push(json!({"symbol":symbol,"before":u8::from(old[i]==van),"after":u8::from(new[i]==van)}));
        }
        let count = |values: &[String]| values.iter().filter(|v| *v == van).count();
        let (before, after) = (count(&old), count(&new));
        if before != after {
            let line = entry(id)?["spans"][0]["line_start"]
                .as_u64()
                .ok_or_else(invalid)?;
            rows.push(json!({"id":id,"line":line,"before":before,"after":after}));
        }
    }
    if columns.is_empty() {
        return Err(invalid());
    }
    Ok(json!({"columns":columns,"rows":rows}))
}
