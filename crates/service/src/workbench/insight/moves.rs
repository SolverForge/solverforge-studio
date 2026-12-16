//! Re-evaluate the exact reviewed assignment before creating a child roster.
use super::*;

fn objects(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn stale() -> ServiceError {
    ServiceError::new(
        "stale",
        "The roster or evaluation changed. Review the move again.",
    )
}

impl Service {
    pub(super) fn review_move(
        &mut self,
        dataset: &Dataset,
        args: &Value,
        revision: &str,
        mut request: Value,
        apply: bool,
    ) -> Result<Value, ServiceError> {
        if args["expected_revision"] != revision {
            return Err(stale());
        }
        let item = args["item"]
            .as_str()
            .ok_or_else(|| invalid_argument("a shift id"))?;
        let target = args["lane"]
            .as_str()
            .and_then(|id| id.strip_prefix("employee:"))
            .ok_or_else(|| invalid_argument("an employee lane"))?;
        let plan = &request["plan"];
        if !objects(&plan["employees"]).any(|row| row["id"] == target) {
            return Err(invalid_argument("an employee on this roster"));
        }
        let index = plan["shifts"]
            .as_array()
            .and_then(|rows| rows.iter().position(|row| row["id"] == item))
            .ok_or_else(|| invalid_argument("a shift on this roster"))?;
        let shift = &plan["shifts"][index];
        if shift["pinned"] == true {
            return Err(ServiceError::new(
                "pinned",
                "This shift is pinned. Its assignment cannot change.",
            ));
        }
        let from = shift["employee"].clone();
        if from == target {
            return Err(invalid_argument("a different employee"));
        }
        let exe = engine_for(&self.conn, &dataset.model)?;
        request["command"] = json!("evaluate");
        let evaluate = |input: &Value| -> Result<Value, ServiceError> {
            let answer = engine_answer(&exe, input, VIEW_TIMEOUT)?;
            if !answer["analysis"].is_array()
                || !answer["score"].is_string()
                || !answer["feasible"].is_boolean()
            {
                return Err(ServiceError::new(
                    "engine_failed",
                    "Missing SolverForge analysis",
                ));
            }
            Ok(answer)
        };
        let before = evaluate(&request)?;
        request["plan"]["shifts"][index]["employee"] = json!(target);
        let after = evaluate(&request)?;
        let mut changes: Vec<_> = objects(&after["analysis"]).filter_map(|row| {
            let old = objects(&before["analysis"]).find(|old| old["name"] == row["name"])?;
            (old["score"] != row["score"] || old["match_count"] != row["match_count"]).then(|| json!({
                "rule":row["name"], "level":row["level"], "before":old["score"], "after":row["score"],
                "was":old["match_count"], "now":row["match_count"]
            }))
        }).collect();
        changes.sort_by_key(|row| match row["level"].as_str() {
            Some("hard") => 0,
            Some("medium") => 1,
            _ => 2,
        });
        let change = json!({"op":"move","item":item,"from":from,"to":target,"from_run":args["run"],
            "revision":revision,"baseline":before["score"],"score":after["score"],"feasible":after["feasible"],"changes":changes});
        let token = hex_digest(
            json!([dataset.id, dataset.plan_digest, dataset.config, change])
                .to_string()
                .as_bytes(),
        );
        if !apply {
            return Ok(json!({"ok":true,"move":change,"review":token}));
        }
        if args["review"] != token {
            return Err(stale());
        }
        let child = &request["plan"];
        let size = datasets::size_of(&described(self, &dataset.model)?, child);
        let id = self.add_dataset(
            &dataset.model,
            &format!("{} (reassigned)", dataset.name),
            child,
            "patch",
            &tags(&dataset.tags)?,
            Some(&dataset.id),
            &dataset.config,
            Some(&json!([change])),
            &size,
            None,
        )?;
        let record = self.dataset_record(&id)?;
        Ok(json!({"ok":true,"dataset":self.dataset_view(&record,false)?}))
    }
}
