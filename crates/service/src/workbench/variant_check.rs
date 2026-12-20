//! Compare fixed plans and run a separate full-assert solve.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

struct Evaluator<'a> {
    model: &'a str,
    engine: PathBuf,
}

impl Evaluator<'_> {
    fn evaluate(&self, plan: &Value) -> Result<Value, ServiceError> {
        let answer = engine_answer(
            &self.engine,
            &json!({"command":"evaluate", "model":self.model,
            "plan":plan, "max_matches":0}),
            EVALUATE_TIMEOUT,
        )?;
        let invalid = || {
            ServiceError::new(
                "invalid_evaluation",
                format!("Incomplete evaluation from {}", self.model),
            )
        };
        if answer["event"] != "evaluated"
            || !answer["score"].is_string()
            || !answer["feasible"].is_boolean()
        {
            return Err(invalid());
        }
        let mut rows = BTreeMap::new();
        for row in answer["analysis"].as_array().ok_or_else(invalid)? {
            let name = row["name"].as_str().ok_or_else(invalid)?;
            if !row["score"].is_string()
                || !row["match_count"].is_u64()
                || rows
                    .insert(
                        name,
                        json!({"score":row["score"],"match_count":row["match_count"]}),
                    )
                    .is_some()
            {
                return Err(invalid());
            }
        }
        Ok(json!({"score":answer["score"],"feasible":answer["feasible"],"analysis":rows}))
    }
}

fn removals(plan: &Value, variables: &[custom::Variable]) -> Vec<Value> {
    let mut edits = Vec::new();
    for var in variables {
        let collection = &var.entity.plural;
        for (index, record) in plan[collection]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let path = format!("/{collection}/{index}/{}", var.field);
            let value = &record[&var.field];
            if var.list {
                for i in 0..value.as_array().map_or(0, Vec::len) {
                    edits.push(json!({"op":"remove","path":format!("{path}/{i}")}));
                }
            } else if !value.is_null() {
                edits.push(json!({"op":"replace","path":path,"value":null}));
            }
        }
    }
    edits
}

fn unknown(e: &ServiceError) -> Value {
    json!({"status":"unknown","error":{"code":e.code,"message":e.message}})
}

impl Service {
    fn fixed_check(
        &mut self,
        model: &str,
        data: &datasets::Dataset,
        source: &Path,
    ) -> Result<Value, ServiceError> {
        let mut plan = self.dataset_plan(data.plan_digest.as_deref())?;
        let evaluator = |id| -> Result<Evaluator<'_>, ServiceError> {
            self.require_current_build(id)?;
            Ok(Evaluator {
                model: id,
                engine: engine_for(&self.conn, id)?,
            })
        };
        let parent = evaluator(&data.model)?;
        let variant = evaluator(model)?;
        let left = parent.evaluate(&plan)?;
        let right = variant.evaluate(&plan)?;
        if left == right {
            return Ok(json!({"status":"pass"}));
        }
        let names: BTreeSet<_> = [&left, &right]
            .into_iter()
            .flat_map(|v| v["analysis"].as_object().unwrap().keys())
            .collect();
        let differences:Vec<_> = names.into_iter()
            .filter(|name|left["analysis"][*name]!=right["analysis"][*name])
            .map(|name|json!({"name":name,"parent":left["analysis"][name],"variant":right["analysis"][name]})).collect();
        let variables =
            custom::inspect(source, &custom::host_solverforge(&custom::sources()?)?)?.variables;
        let mut operations = Vec::new();
        // Every accepted removal changes list indices and can make a previously
        // essential assignment redundant. Restart from the last assignment.
        'reduce: loop {
            for edit in removals(&plan, &variables).into_iter().rev() {
                let candidate = patching::apply(&plan, &json!([edit]))
                    .map_err(|e| ServiceError::new("invalid_patch", e.0))?;
                if parent.evaluate(&candidate)? != variant.evaluate(&candidate)? {
                    operations.push(edit);
                    plan = candidate;
                    continue 'reduce;
                }
            }
            break;
        }
        let date: String = self
            .conn
            .query_row("SELECT date('now')", [], |r| r.get(0))?;
        let child = self.patch_dataset(&json!({"dataset":data.id,"name":format!("{} regression {date}",data.name),"operations":operations}))?;
        Ok(
            json!({"status":"mismatch","parent":left,"variant":right,"differences":differences,"regression":child["id"]}),
        )
    }

    fn incremental_check(
        &mut self,
        model: &str,
        data: &datasets::Dataset,
        engine: &Path,
    ) -> Result<Value, ServiceError> {
        let plan = self.dataset_plan(data.plan_digest.as_deref())?;
        let limits = self.queue.immediate(&Value::Null)?;
        let request = json!({"command":"solve","model":model,"plan":plan,"termination":{"step_count":2000},"max_matches":0});
        let run = collect_engine(
            limits.spawn(engine, EVALUATE_TIMEOUT)?,
            Some(&request),
            EVALUATE_TIMEOUT,
        )?;
        if let Some(error) = run.refusal() {
            if error.code != "solve_failed"
                || !(error.message.contains("score director drift")
                    || error
                        .message
                        .to_ascii_lowercase()
                        .contains("score corruption"))
            {
                return Err(error);
            }
            let mut result = json!({"status":"mismatch","message":error.message});
            if let Some(best) = run
                .events
                .iter()
                .rev()
                .find(|e| e["event"] == "best" && e["plan"].is_object())
            {
                let date: String = self
                    .conn
                    .query_row("SELECT date('now')", [], |r| r.get(0))?;
                let child=self.patch_dataset(&json!({"dataset":data.id,"name":format!("{} regression {date}",data.name),"operations":[{"op":"replace","path":"","value":best["plan"]}]}))?;
                result["regression"] = child["id"].clone();
            }
            return Ok(result);
        }
        let done = run
            .event("done")
            .filter(|e| e["status"] == "completed")
            .ok_or_else(|| ServiceError::new("check_incomplete", "The check did not finish"))?;
        Ok(
            json!({"status":"pass","steps":done["telemetry"]["steps"],"binary_sha256":engine_digest(engine)?}),
        )
    }

    pub(super) fn variant_check(&mut self, args: &Value) -> Result<Value, ServiceError> {
        let model = args["model"]
            .as_str()
            .ok_or_else(|| invalid_argument("a variant"))?;
        let ids = args["datasets"]
            .as_array()
            .filter(|a| !a.is_empty())
            .ok_or_else(|| invalid_argument("parent datasets"))?;
        let (parent, source, build, parent_digest): (String, String, String, String) = self
            .conn
            .query_row(
                "SELECT b.parent_model,m.source,b.id,p.build_digest FROM wb_models m
             JOIN wb_builds b ON b.engine=m.engine AND b.model=m.id
             JOIN wb_models original ON original.id=b.parent_model
             JOIN wb_builds p ON p.engine=original.engine AND p.model=original.id
             WHERE m.id=?1 AND b.status='done' AND b.parent_model IS NOT NULL",
                [model],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?
            .ok_or_else(|| invalid_argument("a built variant"))?;
        let mut inputs = Vec::new();
        for id in ids {
            let data = self.dataset_record(
                id.as_str()
                    .ok_or_else(|| invalid_argument("a dataset id"))?,
            )?;
            if data.model != parent {
                return Err(invalid_argument("a dataset of the variant's parent"));
            }
            if data.held_out {
                return Err(invalid_argument("a working dataset"));
            }
            inputs.push(data);
        }
        let check = custom::check_build(self, model, Path::new(&source));
        let mut results = Vec::new();
        for data in inputs {
            let fixed = self
                .fixed_check(model, &data, Path::new(&source))
                .unwrap_or_else(
                    |e| json!({"status":"unknown","error":{"code":e.code,"message":e.message}}),
                );
            let incremental = match &check {
                Ok(engine) => self
                    .incremental_check(model, &data, engine)
                    .unwrap_or_else(|e| unknown(&e)),
                Err(e) => unknown(e),
            };
            results.push(json!({"dataset":data.id,"name":data.name,"revision":data.plan_digest,"fixed":fixed,"incremental":incremental}));
        }
        let mut status = "pass";
        for item in &results {
            for key in ["fixed", "incremental"] {
                match item[key]["status"].as_str() {
                    Some("pass") => (),
                    Some("mismatch") => status = "mismatch",
                    _ if status != "mismatch" => status = "unknown",
                    _ => (),
                }
            }
        }
        let reply = json!({"ok":true,"model":model,"parent":parent,"build":build,
            "parent_digest":parent_digest,"results":results,"status":status});
        self.conn.execute(
            "UPDATE wb_builds SET correctness=?1 WHERE id=?2",
            params![reply.to_string(), build],
        )?;
        Ok(reply)
    }
}
