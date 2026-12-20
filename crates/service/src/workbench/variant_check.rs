//! Compare two compiled models on identical assignments, without search.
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

    pub(super) fn variant_check(&mut self, args: &Value) -> Result<Value, ServiceError> {
        let model = args["model"]
            .as_str()
            .ok_or_else(|| invalid_argument("a variant"))?;
        let ids = args["datasets"]
            .as_array()
            .filter(|a| !a.is_empty())
            .ok_or_else(|| invalid_argument("parent datasets"))?;
        let (parent, source): (String, String) = self
            .conn
            .query_row(
                "SELECT b.parent_model,m.source FROM wb_models m
             JOIN wb_builds b ON b.engine=m.engine AND b.model=m.id
             WHERE m.id=?1 AND b.status='done' AND b.parent_model IS NOT NULL",
                [model],
                |r| Ok((r.get(0)?, r.get(1)?)),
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
            inputs.push(data);
        }
        let mut results = Vec::new();
        for data in inputs {
            let fixed = self
                .fixed_check(model, &data, Path::new(&source))
                .unwrap_or_else(
                    |e| json!({"status":"unknown","error":{"code":e.code,"message":e.message}}),
                );
            results.push(json!({"dataset":data.id,"fixed":fixed}));
        }
        Ok(json!({"ok":true,"model":model,"parent":parent,"results":results}))
    }
}
