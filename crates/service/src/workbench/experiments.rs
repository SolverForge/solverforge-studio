//! Experiment orchestration. The pinned host alone evaluates candidate plans.
use super::*;

fn selection(value: &Value, code: &str) -> Result<Vec<String>, ServiceError> {
    let bad = || ServiceError::new(code, "Select at least one valid ID");
    let mut ids = Vec::new();
    for id in value.as_array().filter(|v| !v.is_empty()).ok_or_else(bad)? {
        let id = id
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(bad)?
            .to_owned();
        if !ids.contains(&id) {
            ids.push(id);
        }
        if ids.len() > 200 {
            return Err(too_many());
        }
    }
    Ok(ids)
}
fn too_many() -> ServiceError {
    ServiceError::new(
        "too_many_runs",
        "An experiment may queue at most 200 solves",
    )
}

impl Service {
    pub(super) fn create_experiment(&mut self, cmd: &Command) -> Result<Value, ServiceError> {
        let args = &cmd.args;
        let datasets = selection(&args["datasets"], "invalid_datasets")?;
        let references = selection(&args["profiles"], "invalid_profiles")?;
        let repeats = args
            .get("repeats")
            .map_or(Some(1), Value::as_u64)
            .filter(|n| (1..=20).contains(n))
            .ok_or_else(|| ServiceError::new("invalid_repeats", "Choose 1–20 repeats"))?;
        let priority = args
            .get("priority")
            .map_or(Some(3), Value::as_i64)
            .filter(|n| (0..=10).contains(n))
            .ok_or_else(|| ServiceError::new("invalid_priority", "Choose priority 0–10"))?;
        let model = self.wb_dataset(&datasets[0])?.0;
        for dataset in &datasets[1..] {
            if self.wb_dataset(dataset)?.0 != model {
                return Err(ServiceError::new(
                    "mixed_models",
                    "Use datasets from one model",
                ));
            }
        }
        let mut profiles = Vec::new();
        for reference in references {
            let profile = self.profile_record(&model, Some(&reference))?;
            if !profiles.contains(&profile.id) {
                profiles.push(profile.id);
            }
        }
        if datasets.len() * profiles.len() * repeats as usize > 200 {
            return Err(too_many());
        }
        let standard = format!("{model}-standard");
        let judge = self.profile_record(
            &model,
            Some(
                args["judge"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&standard),
            ),
        )?;
        let overrides = settings::check(args.get("overrides"))?;
        let id = format!("experiment-{}", studio_project::RequestId::generate().0);
        let n: i64 = self.conn.query_row(
            "SELECT count(*)+1 FROM wb_experiments WHERE model=?1",
            [&model],
            |r| r.get(0),
        )?;
        let default = format!("Experiment {n}");
        let name = args["name"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&default);
        self.conn.execute("INSERT INTO wb_experiments (id,model,name,datasets,profiles,judge,repeats,overrides,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",params![id,model,name,json!(datasets).to_string(),json!(profiles).to_string(),judge.id,repeats,overrides.to_string(),now()])?;
        // The enclosing command transaction makes admission all-or-nothing. Workers
        // only start after commit, even if a later combination fails validation.
        for _ in 0..repeats {
            for dataset in &datasets {
                let own = self.wb_dataset(dataset)?.2;
                let (frozen, _) = self.layered(dataset, &judge.settings, &json!({}), &own)?;
                for profile in &profiles {
                    let receipt =
                        self.start_run(cmd, dataset, true, Some(&overrides), profile, priority)?;
                    self.conn.execute(
                        "UPDATE wb_runs SET experiment=?1,judge_config=?2 WHERE id=?3",
                        params![id, frozen.to_string(), receipt["run"]["id"].as_str()],
                    )?;
                }
            }
        }
        self.experiment("workbench.experiment", &json!({"experiment":id}))
    }

    pub(super) fn experiment(&mut self, op: &str, args: &Value) -> Result<Value, ServiceError> {
        let id = args["experiment"]
            .as_str()
            .ok_or_else(|| invalid_argument("experiment"))?;
        let mut report=self.conn.query_row("SELECT e.name,e.model,e.datasets,e.profiles,e.judge,e.repeats,e.overrides,e.created_at,p.name FROM wb_experiments e LEFT JOIN wb_profiles p ON p.id=e.judge WHERE e.id=?1",[id],|r|{
            let parse=|i:usize| ->rusqlite::Result<Value>{let raw:String=r.get(i)?;serde_json::from_str(&raw).map_err(|e|rusqlite::Error::FromSqlConversionFailure(i,rusqlite::types::Type::Text,Box::new(e)))};
            Ok(json!({"id":id,"name":r.get::<_,String>(0)?,"model_id":r.get::<_,String>(1)?,"datasets":parse(2)?,"profiles":parse(3)?,"judge":r.get::<_,Option<String>>(4)?,"repeats":r.get::<_,i64>(5)?,"overrides":parse(6)?,"created_at":r.get::<_,String>(7)?,"judge_name":r.get::<_,Option<String>>(8)?}))
        }).optional()?.ok_or_else(||ServiceError::new("unknown_experiment","Experiment not found"))?;
        let ids = self
            .conn
            .prepare("SELECT id FROM wb_runs WHERE experiment=?1 ORDER BY rowid DESC")?
            .query_map([id], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if op == "workbench.experiment_delete" {
            if args["confirmed"] != true {
                return Err(ServiceError::new(
                    "confirmation_required",
                    "Confirm removal of this experiment and its runs",
                ));
            }
            if self.conn.query_row("SELECT EXISTS(SELECT 1 FROM wb_runs WHERE experiment=?1 AND (status='solving' OR (score IS NOT NULL AND judged_score IS NULL AND judge_config IS NOT NULL AND judge_error IS NULL)))",[id],|r|r.get::<_,bool>(0))?{return Err(ServiceError::new("busy","Cancel active solves and wait for evaluation before deleting"));}
            self.conn.execute("DELETE FROM wb_run_points WHERE run IN (SELECT id FROM wb_runs WHERE experiment=?1)",[id])?;
            self.conn
                .execute("DELETE FROM wb_runs WHERE experiment=?1", [id])?;
            self.conn
                .execute("DELETE FROM wb_experiments WHERE id=?1", [id])?;
            return Ok(json!({"ok":true,"deleted":id}));
        }
        let mut runs = Vec::new();
        for run in ids {
            let mut record = run_record(self, &run)?;
            if op == "workbench.experiment_cancel"
                && matches!(record["status"].as_str(), Some("queued" | "solving"))
            {
                self.workbench_op("workbench.cancel", &json!({"run":run}))?;
                record = run_record(self, &run)?;
            }
            runs.push(record);
        }
        super::ranking::summarize(&mut report, &runs);
        Ok(json!({"ok":true,"experiment":report}))
    }
}

/// The solve worker retains its slot until the host has evaluated the output
/// under the shared settings. This is profile comparison, not business validation.
pub(super) fn judge(store: &RunStore<'_>, id: &str) -> Result<(), ServiceError> {
    let Some((model,config,judge,digest))=store.conn.query_row("SELECT model,config,judge_config,plan_digest FROM wb_runs WHERE id=?1 AND status IN ('completed','incomplete') AND score IS NOT NULL AND judged_score IS NULL AND judge_config IS NOT NULL",[id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?))).optional()? else{return Ok(())};
    let parse = |bytes: &[u8]| {
        serde_json::from_slice::<Value>(bytes)
            .map_err(|e| ServiceError::new("storage", e.to_string()))
    };
    let config = parse(config.as_bytes())?;
    let judge = parse(judge.as_bytes())?;
    let bytes = store
        .artifacts
        .get_verified(&digest)
        .map_err(|e| ServiceError::new("storage", e.to_string()))?
        .ok_or_else(|| ServiceError::new("invalid_artifact", "Missing result plan"))?;
    let mut plan = parse(&bytes)?;
    settings::with_params(&mut plan, &judge["params"]);
    let mut request = json!({
        "command":"evaluate", "model":model, "plan":plan,
        "weights":comparison_weights(&judge["weights"],&config["weights"]),
        "max_matches":0
    });
    if let Some(cache) = config["roads"]["cache_dir"].as_str() {
        request["roads"] = json!({"cache_dir":cache});
    }
    let exe = config["engine"].as_str().ok_or_else(engine_missing)?;
    let result = answer(Path::new(exe), &request, "evaluated", EVALUATE_TIMEOUT)?;
    let (Some(score), Some(feasible)) = (result["score"].as_str(), result["feasible"].as_bool())
    else {
        return Err(ServiceError::new(
            "engine_failed",
            "No comparable evaluation",
        ));
    };
    store.conn.execute(
        "UPDATE wb_runs SET judged_score=?1,judged_feasible=?2 WHERE id=?3",
        params![score, feasible, id],
    )?;
    Ok(())
}
