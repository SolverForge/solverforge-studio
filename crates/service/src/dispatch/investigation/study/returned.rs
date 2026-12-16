//! A matching request identifies the experiment, not the sender.
use super::*;

fn invalid() -> ServiceError {
    bad("Result does not match the frozen holdout request")
}
fn number(v: &Value, key: &str) -> Result<u64> {
    v[key].as_u64().ok_or_else(invalid)
}

// Rebuild the public fields rather than storing arbitrary custodian output.
fn check(report: &Value, packet: &Value) -> Result<()> {
    let hash = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(packet).map_err(storage)?)
    );
    let owner = number(report, "custodian_uid")?;
    let scope = if owner == number(packet, "studio_uid")? {
        "exploratory"
    } else {
        "separate_account"
    };
    let coverage = &report["coverage"];
    let planned = packet["plan"]["matrix"]
        .as_array()
        .ok_or_else(invalid)?
        .len();
    let rows = coverage["rows"].as_array().ok_or_else(invalid)?;
    if owner == 0 || owner > u32::MAX.into() || rows.is_empty() || rows.len() > planned {
        return Err(invalid());
    }
    let mut measured = 0u64;
    let mut valid = 0;
    let mut terminal = false;
    for (i, row) in rows.iter().enumerate() {
        let state = row["state"].as_str().ok_or_else(invalid)?;
        let cpu = number(row, "cpu_us")?;
        measured = measured.checked_add(cpu).ok_or_else(invalid)?;
        let cost = match state {
            "valid" => {
                valid += 1;
                Some(number(row, "cost")?)
            }
            "rejected" | "error" | "invalid_output" | "timeout" => None,
            "interrupted" | "cancelled" | "output_limit" if i + 1 == rows.len() => {
                terminal = true;
                None
            }
            _ => return Err(invalid()),
        };
        let elapsed = if state == "interrupted" {
            None
        } else {
            Some(number(row, "elapsed_us")?)
        };
        if *row
            != json!({"ordinal":i+1,"state":state,"elapsed_us":elapsed,"cpu_us":cpu,"cost":cost})
        {
            return Err(invalid());
        }
    }
    let judge = number(coverage, "judge_cpu_us")?;
    let staging = number(coverage, "staging_cpu_us")?;
    let spent = measured
        .checked_add(judge)
        .and_then(|v| v.checked_add(staging))
        .ok_or_else(invalid)?;
    let limit = number(packet, "cpu_us")?;
    let exhausted = match &coverage["exhausted"] {
        Value::Null => None,
        Value::String(s) if matches!(s.as_str(), "cpu" | "wall" | "disk") => Some(s),
        _ => return Err(invalid()),
    };
    let closed = terminal || exhausted.is_some();
    if spent > limit
        || (rows.len() < planned && !closed)
        || (exhausted.is_some() && (terminal || rows.len() == planned))
    {
        return Err(invalid());
    }
    let expected = json!({"schema":"studio-holdout-result/1","request":hash,"selection":packet["selection"],"scope":scope,"custodian_uid":owner,
        "coverage":{"planned":planned,"attempted":rows.len(),"remaining_open":planned-rows.len(),"sealed":0,"valid":valid,"rows":rows,
        "measured_cpu_us":measured,"judge_cpu_us":judge,"staging_cpu_us":staging,"missing_cpu":0,"pending_stage":false,"pending_check":false,"failed_check":false,"closed":closed,"exhausted":exhausted}});
    if expected != *report {
        return Err(invalid());
    }
    Ok(())
}

impl Service {
    pub(super) fn returned(&self, selection: &str) -> Result<Option<Value>> {
        let key:Option<String>=self.conn.query_row("SELECT json_extract(response,'$.artifact') FROM receipts WHERE json_extract(response,'$.state')='holdout_received' AND json_extract(response,'$.selection')=?1 LIMIT 1",[selection],|r|r.get(0)).optional()?;
        key.map(|id| self.record(&id)).transpose()
    }

    pub(crate) fn import_holdout(&mut self, cmd: &Command) -> Result<Value> {
        let packet = &self.study_handoff(cmd)?["packet"];
        let report = &cmd.args["report"];
        check(report, packet)?;
        let selection = packet["selection"].as_str().ok_or_else(invalid)?;
        if let Some(old) = self.returned(selection)?
            && old != *report
        {
            return Err(bad(
                "A different result is already recorded for this selection",
            ));
        }
        let artifact = self.save_record(report)?;
        Ok(
            json!({"ok":true,"state":"holdout_received","artifact":artifact,"selection":selection,"verified_sender":false,"valid":report["coverage"]["valid"],"attempted":report["coverage"]["attempted"]}),
        )
    }
}
