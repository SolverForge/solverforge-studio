//! Commit one candidate before a custodian can evaluate any sealed case.
use super::*;

pub(super) fn schedule(
    arms: [&str; 3],
    cases: &[String],
    seeds: &[u32],
    versions: &BTreeMap<String, String>,
) -> Vec<Value> {
    let mut matrix = Vec::new();
    for (case, digest) in cases.iter().enumerate() {
        for (i, seed) in seeds.iter().enumerate() {
            for j in 0..arms.len() {
                let arm = arms[(case + i + j) % arms.len()];
                matrix.push(json!({"case":digest,"seed":seed,"arm":arm,"build":versions[arm]}));
            }
        }
    }
    matrix
}

impl Service {
    pub(super) fn selection(&self, review: &str) -> Result<Value> {
        let saved: Option<String> = self.conn.query_row(
            "SELECT response FROM receipts WHERE json_extract(response,'$.state')='candidate_frozen'
             AND json_extract(response,'$.review')=?1 LIMIT 1",
            [review], |row| row.get(0),
        ).optional()?;
        match saved {
            Some(text) => serde_json::from_str(&text).map_err(storage),
            None => Ok(Value::Null),
        }
    }

    pub(super) fn freeze_candidate(&self, cmd: &Command, frozen: &Value) -> Result<Value> {
        let review = frozen["review"].as_str().ok_or_else(stale)?;
        if cmd.args["review"] != review {
            return Err(stale());
        }
        if frozen["holdout_exposed"] != false {
            return Err(bad(
                "Holdout exposed in Studio. These results are exploratory only.",
            ));
        }
        let selected = cmd.args["candidate"].as_str().ok_or_else(stale)?;
        let study = &frozen["study"];
        let c: Contract = serde_json::from_value(study["contract"].clone()).map_err(storage)?;
        if !c.variants.iter().any(|arm| arm == selected) {
            return Err(bad("Choose a variant from the frozen matrix"));
        }
        let saved = &frozen["selection"];
        if !saved.is_null() {
            return if saved["candidate"] == selected {
                Ok(saved.clone())
            } else {
                Err(bad("A candidate has already been frozen"))
            };
        }
        let coverage = &frozen["coverage"];
        if coverage["remaining_open"] != 0
            || coverage["missing_cpu"] != 0
            || coverage["pending_stage"] != false
            || coverage["pending_check"] != false
            || frozen["execution"]["state"] == "running"
        {
            return Err(bad("Finish the open matrix before freezing a candidate"));
        }
        // A new review must not permit another selection on any of the same cases.
        let reused: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM receipts r, json_each(r.response,'$.sealed') h
             JOIN json_each(?1) requested ON requested.value=h.value
             WHERE json_extract(r.response,'$.state')='candidate_frozen')",
            [study["contract"]["holdout"].to_string()],
            |row| row.get(0),
        )?;
        if reused {
            return Err(bad("A sealed case is already committed to another review"));
        }
        let arms = [c.baseline.as_str(), c.competitor.as_str(), selected];
        let matrix = schedule(arms, &c.holdout, &c.seeds, &c.versions);
        let evidence = self.save_record(coverage)?;
        let artifact = self.save_record(&json!({"schema":"studio-selection/1","review":review,
            "candidate":selected,"evidence":evidence,"matrix":matrix,"judge":c.versions[&c.judge],
            "custodian":c.custodian,"budget":study["contract"]["budget"],"promotion":study["promotion"]}))?;
        Ok(
            json!({"ok":true,"state":"candidate_frozen","review":review,"candidate":selected,
            "build":c.versions[selected],"artifact":artifact,"sealed":c.holdout,"trials":matrix.len()}),
        )
    }
}
