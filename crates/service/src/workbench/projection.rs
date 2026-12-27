//! Execute a complete one-hot assignment against a registered CLI model.
use super::*;
use std::collections::BTreeMap;

fn mismatch() -> ServiceError {
    ServiceError::new(
        "unmapped",
        "Expected one scalar variable, exact choices and matching unique entity and range IDs",
    )
}

fn domain(mut plan: Value, variable: &custom::Variable) -> Result<Value, ServiceError> {
    plan["score"] = Value::Null;
    for entity in plan[&variable.entity.plural]
        .as_array_mut()
        .ok_or_else(mismatch)?
    {
        *entity.get_mut(&variable.field).ok_or_else(mismatch)? = Value::Null;
    }
    Ok(plan)
}

fn positions<'a>(
    plan: &'a Value,
    record: &custom::Record,
) -> Result<BTreeMap<&'a str, usize>, ServiceError> {
    let field = record.id_field.as_deref().ok_or_else(mismatch)?;
    let mut ids = BTreeMap::new();
    for (i, row) in plan[&record.plural]
        .as_array()
        .ok_or_else(mismatch)?
        .iter()
        .enumerate()
    {
        let id = row[field]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(mismatch)?;
        if ids.insert(id, i).is_some() {
            return Err(mismatch());
        }
    }
    Ok(ids)
}

fn matches_variable(d: &Value, var: &custom::Variable, values: &BTreeMap<&str, usize>) -> bool {
    d["variable"] == var.field
        && d["choices"].as_array().is_some_and(|choices| {
            choices.len() == values.len()
                && choices
                    .iter()
                    .all(|c| c["value"].as_str().is_some_and(|v| values.contains_key(v)))
        })
}

pub(super) fn check_plan(
    limits: &Allocation,
    store: &RunStore<'_>,
    binding: &Value,
    plan: &Value,
) -> Result<Value, ServiceError> {
    use std::io::Write;
    let variable: custom::Variable =
        serde_json::from_value(binding["variable"].clone()).map_err(|_| mismatch())?;
    let assignments = Service::scalar_decisions(plan, &variable)?;
    let storage = |e: std::io::Error| ServiceError::new("storage", e.to_string());
    let load = |key: &str| {
        store
            .artifacts
            .get_verified(binding[key].as_str().ok_or_else(mismatch)?)
            .map_err(|e| ServiceError::new("storage", e.to_string()))?
            .ok_or_else(|| {
                ServiceError::new("invalid_artifact", "Missing or altered formulation input")
            })
    };
    let mapping: Value = serde_json::from_slice(&load("mapping")?).map_err(|_| mismatch())?;
    let source = load("source")?;
    let ext = Path::new(binding["file"].as_str().ok_or_else(mismatch)?)
        .extension()
        .and_then(|s| s.to_str())
        .ok_or_else(mismatch)?
        .to_ascii_lowercase();
    if !matches!(ext.as_str(), "lp" | "mps") {
        return Err(mismatch());
    }
    let root = store
        .conn
        .path()
        .and_then(|p| Path::new(p).parent())
        .ok_or_else(mismatch)?;
    let snapshot = root.join(format!(
        "{}.{ext}",
        studio_project::RequestId::generate().as_str()
    ));
    let exe = match std::env::var_os("STUDIO_DISPATCH_WORKER") {
        Some(path) => std::path::PathBuf::from(path),
        None => std::env::current_exe()
            .map_err(storage)?
            .with_file_name(format!("studio-check{}", std::env::consts::EXE_SUFFIX)),
    };
    let mut file = std::fs::File::create_new(&snapshot).map_err(storage)?;
    let result = (|| {
        file.write_all(&source).map_err(storage)?;
        drop(file);
        answer(
            limits,
            &exe,
            &json!({"snapshot":snapshot,"mapping":mapping,"assignments":assignments,"variable":variable.field}),
            "judged",
            EVALUATE_TIMEOUT,
        )
    })();
    std::fs::remove_file(snapshot).map_err(storage)?;
    let mut report = result?["report"].take();
    if report["digest"] != binding["source"]
        || !matches!(report["sense"].as_str(), Some("minimize" | "maximize"))
        || !matches!(
            report["original_feasibility"].as_str(),
            Some("pass" | "fail")
        )
        || !matches!(
            report["domain_feasibility"].as_str(),
            Some("pass" | "fail" | "unknown")
        )
        || !(report["objective"].is_number()
            || (report["original_feasibility"] == "fail" && report["objective"].is_null()))
    {
        return Err(ServiceError::new(
            "validation_unknown",
            "Incomplete or mismatched formulation verdict",
        ));
    }
    report["file"] = binding["file"].clone();
    report["mapping_digest"] = binding["mapping"].clone();
    let score = if report["objective"].is_null() {
        "infeasible".to_owned()
    } else {
        report["objective"].to_string()
    };
    Ok(
        json!({"score":score,"feasible":report["original_feasibility"]=="pass" && report["domain_feasibility"]!="fail", "report":report}),
    )
}

impl Service {
    // The relationship belongs to the selected revision. Recheck the report
    // against this target, never a mutable ancestor or a matching filename.
    pub(super) fn formulation_binding(
        &self,
        dataset: &str,
        experiment: &str,
    ) -> Result<Option<Value>, ServiceError> {
        let (review,raw): (Option<String>,Option<String>) = self.conn.query_row("SELECT i.review,c.binding FROM experiment_input i JOIN dataset_head h ON h.dataset=i.dataset LEFT JOIN revision_check c ON c.revision=h.id AND c.binding->>'artifact'=i.review WHERE i.dataset=?1 AND i.experiment=?2", [dataset,experiment], |r|Ok((r.get(0)?,r.get(1)?)))?;
        let Some(raw) = raw else {
            if review.is_some() || self.conn.query_row("SELECT EXISTS(SELECT 1 FROM dataset_head h JOIN revision_check c ON c.revision=h.id WHERE h.dataset=?1)",[dataset],|r|r.get::<_,bool>(0))? {
                return Err(ServiceError::new("stale_experiment", "The selected check changed"));
            }
            return Ok(None);
        };
        let binding: Value = serde_json::from_str(&raw).map_err(|_| mismatch())?;
        let row = self.dataset_record(dataset)?;
        let checked = self.artifact_json(binding["artifact"].as_str().ok_or_else(mismatch)?)?;
        if checked["digest"] != binding["source"]
            || checked["mapping_digest"] != binding["mapping"]
            || checked["file"] != binding["file"]
            || checked["candidate"]["model"] != row.model
        {
            return Err(mismatch());
        }
        let mut target = checked["candidate"].clone();
        target["dataset"] = json!(row.id);
        target["plan_digest"] = json!(row.plan_digest);
        target["dataset_revision"] = self.input_identity(dataset)?["revision"].clone();
        let (_, variable) = self.projection_model(&target)?;
        if domain(self.dataset_plan(row.plan_digest.as_deref())?, &variable)?
            != domain(target["plan"].clone(), &variable)?
            || target["engine_digest"] != engine_digest(&engine_for(&self.conn, &row.model)?)?
        {
            return Err(ServiceError::new(
                "stale_preview",
                "The domain facts or executable changed. Check this input again.",
            ));
        }
        let mut frozen = binding.clone();
        frozen["variable"] = json!(variable);
        Ok(Some(frozen))
    }

    pub(crate) fn save_projection(
        &mut self,
        checked: &Value,
        artifact: &str,
        link_only: bool,
    ) -> Result<Value, ServiceError> {
        let candidate = &checked["candidate"];
        if checked["report"]["status"] != "feasible"
            || checked["report"]["domain_verdict"] == "fail"
            || candidate["evaluation"]["feasible"] != true
        {
            return Err(ServiceError::new(
                "invalid_plan",
                "Resolve the source and SolverForge violations before saving",
            ));
        }
        let (current, _) = self.evaluate_projection(candidate, &checked["mapping"], None)?;
        if current["plan"] != candidate["plan"]
            || current["evaluation"]["score"] != candidate["evaluation"]["score"]
            || current["evaluation"]["feasible"] != true
        {
            return Err(ServiceError::new(
                "stale_preview",
                "The candidate changed. Check the edits again.",
            ));
        }
        let parent = self.dataset_record(candidate["dataset"].as_str().ok_or_else(mismatch)?)?;
        let tags: Vec<String> = serde_json::from_value(parent.tags).map_err(|_| mismatch())?;
        let plan = &current["plan"];
        let size = datasets::size_of(&described(self, &parent.model)?, plan);
        let history = json!([{"op":"formulation","artifact":artifact,"file":checked["file"],
            "revision":checked["revision"],"source":checked["digest"],"mapping":checked["mapping_digest"]}]);
        if link_only {
            let identity = self.input_identity(&parent.id)?;
            if candidate["dataset_revision"] != identity["revision"] {
                return Err(ServiceError::new(
                    "stale_preview",
                    "Check this dataset revision before linking it",
                ));
            }
            self.conn.execute(
                "INSERT OR IGNORE INTO revision_check(revision,binding) VALUES(?1,?2)",
                params![identity["revision"].as_str(), history[0].to_string()],
            )?;
            return Ok(identity["revision"].clone());
        }
        let name = format!("{} (corrected)", parent.name);
        let id = self.add_dataset(
            &parent.model,
            &name,
            plan,
            "patch",
            &tags,
            Some(&parent.id),
            &parent.config,
            Some(&history),
            &size,
            None,
        )?;
        Ok(json!({"id":id,"model":parent.model,"name":name,"parent":parent.id}))
    }

    pub(crate) fn candidate_targets(&self) -> Result<Value, ServiceError> {
        let mut stmt = self.conn.prepare("SELECT d.id,d.name,d.model,d.plan_digest,m.version,h.id,m.name,(SELECT ordinal FROM dataset_revision WHERE id=h.id) FROM wb_datasets d JOIN dataset_head h ON h.dataset=d.id JOIN wb_models m ON m.id=d.model WHERE d.plan_digest IS NOT NULL ORDER BY d.rowid DESC")?;
        let rows = stmt.query_map([],|r| Ok(json!({"dataset":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,"model":r.get::<_,String>(2)?,"plan_digest":r.get::<_,String>(3)?,"version":r.get::<_,String>(4)?,"dataset_revision":r.get::<_,String>(5)?,"model_name":r.get::<_,String>(6)?,"revision":r.get::<_,i64>(7)?})))?;
        let mut targets = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut solves = self.conn.prepare(
            "SELECT id,plan_digest,score,created_at FROM wb_runs
            WHERE dataset=?1 AND model=?2 AND kind='solve' AND status IN ('completed','incomplete')
            AND plan_digest IS NOT NULL AND score IS NOT NULL ORDER BY rowid DESC LIMIT 20",
        )?;
        for target in &mut targets {
            let runs = solves.query_map(params![target["dataset"].as_str(),target["model"].as_str()], |row| {
                Ok(json!({"id":row.get::<_,String>(0)?,"plan_digest":row.get::<_,String>(1)?,"score":row.get::<_,String>(2)?,"created_at":row.get::<_,String>(3)?}))
            })?;
            target["runs"] = Value::Array(runs.collect::<rusqlite::Result<Vec<_>>>()?);
        }
        Ok(Value::Array(targets))
    }

    fn projection_model(
        &self,
        target: &Value,
    ) -> Result<(datasets::Dataset, custom::Variable), ServiceError> {
        let dataset = self.dataset_record(target["dataset"].as_str().ok_or_else(mismatch)?)?;
        let model = &dataset.model;
        let (source, version): (String, String) = self
            .conn
            .query_row(
                "SELECT source,version FROM wb_models WHERE id=?1",
                params![model],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(mismatch)?;
        let root = Path::new(&source);
        let identity = self.input_identity(&dataset.id)?;
        if target
            .get("dataset_revision")
            .is_some_and(|id| id != &identity["revision"])
            || target["model"] != *model
            || target["version"] != version
            || target["plan_digest"].as_str() != dataset.plan_digest.as_deref()
            || custom::custom_version(root)? != version
        {
            return Err(ServiceError::new(
                "stale_preview",
                "Refresh the dataset or rebuild the changed SolverForge model",
            ));
        }
        let sources = custom::engine_sources().ok_or_else(engine_missing)?;
        let project = custom::inspect(root, &custom::host_solverforge(&sources)?)?;
        let [var] = <[custom::Variable; 1]>::try_from(project.variables).map_err(|_| mismatch())?;
        if var.list || var.target.is_none() {
            return Err(mismatch());
        }
        Ok((dataset, var))
    }

    pub(crate) fn run_projection(
        &self,
        target: &Value,
        selected: &Value,
        table: &Value,
    ) -> Result<Value, ServiceError> {
        let (dataset, var) = self.projection_model(target)?;
        let mut run = run_record(self, selected["id"].as_str().ok_or_else(mismatch)?)?;
        let engine = run["config"]
            .as_object_mut()
            .and_then(|c| c.remove("engine"));
        let digest = run["plan_digest"].as_str().ok_or_else(mismatch)?;
        if run["dataset"] != dataset.id
            || run["model"] != dataset.model
            || run["kind"] != "solve"
            || engine != Some(json!(engine_for(&self.conn, &dataset.model)?))
            || run["config"]["build_digest"]
                != engine_digest(&engine_for(&self.conn, &dataset.model)?)?
            || !matches!(run["status"].as_str(), Some("completed" | "incomplete"))
            || selected["plan_digest"] != digest
            || !run["score"].is_string()
        {
            return Err(ServiceError::new(
                "stale_preview",
                "Select a finished solve for this dataset and plan digest",
            ));
        }
        let plan = self.artifact_json(digest)?;
        // Compare inputs, not solver output: serialization can add default
        // fields to an otherwise unchanged assignment.
        let prepared = run["prepared_digest"].as_str().ok_or_else(|| {
            ServiceError::new(
                "missing_evidence",
                "This solve has no retained starting plan",
            )
        })?;
        if domain(self.artifact_json(prepared)?, &var)?
            != domain(self.dataset_plan(dataset.plan_digest.as_deref())?, &var)?
        {
            return Err(ServiceError::new(
                "incompatible_input",
                "This solve uses different facts from the selected input revision",
            ));
        }
        let decisions = Self::scalar_decisions(&plan, &var)?;
        let entries = table["decisions"].as_array().ok_or_else(mismatch)?;
        let range = positions(&plan, var.target.as_ref().ok_or_else(mismatch)?)?;
        if table["unmapped"] != json!([])
            || entries.len() != decisions.as_array().ok_or_else(mismatch)?.len()
            || !entries.iter().all(|d| matches_variable(d, &var, &range))
        {
            return Err(mismatch());
        }
        Ok(
            json!({"id":run["id"],"plan_digest":digest,"score":run["score"],"feasible":run["feasible"],"config":run["config"],"decisions":decisions}),
        )
    }

    fn scalar_decisions(plan: &Value, var: &custom::Variable) -> Result<Value, ServiceError> {
        let range = var.target.as_ref().ok_or_else(mismatch)?;
        let entities = positions(plan, &var.entity)?;
        let values = positions(plan, range)?;
        let mut decisions = Vec::with_capacity(entities.len());
        for (id, row) in entities {
            let slot = plan[&var.entity.plural][row][&var.field]
                .as_u64()
                .and_then(|v| usize::try_from(v).ok())
                .ok_or_else(mismatch)?;
            let value = plan[&range.plural]
                .get(slot)
                .and_then(|v| v[range.id_field.as_deref()?].as_str())
                .ok_or_else(mismatch)?;
            if values.get(value) != Some(&slot) {
                return Err(mismatch());
            }
            decisions.push(json!({"id":id,"value":value}));
        }
        Ok(Value::Array(decisions))
    }

    pub(crate) fn evaluate_projection(
        &self,
        target: &Value,
        table: &Value,
        original: Option<&Value>,
    ) -> Result<(Value, Value), ServiceError> {
        let (dataset, var) = self.projection_model(target)?;
        let model = &dataset.model;
        let version = &target["version"];
        let range = var.target.as_ref().ok_or_else(mismatch)?;
        let mut plan = self.dataset_plan(dataset.plan_digest.as_deref())?;
        let mut entities = positions(&plan, &var.entity)?;
        let values = positions(&plan, range)?;
        let decisions = table["decisions"].as_array().ok_or_else(mismatch)?;
        let mut bindings = Vec::new();
        let mut locations = BTreeMap::new();
        for d in decisions {
            let id = d["id"].as_str().ok_or_else(mismatch)?;
            let row = entities.remove(id).ok_or_else(mismatch)?;
            let value = d["decoded"].as_str().ok_or_else(mismatch)?;
            let slot = *values.get(value).ok_or_else(mismatch)?;
            let choices = d["choices"].as_array().ok_or_else(mismatch)?;
            if d["round_trip"] != true || !matches_variable(d, &var, &values) {
                return Err(mismatch());
            }
            let column = choices
                .iter()
                .find(|c| c["value"] == value)
                .ok_or_else(mismatch)?;
            locations.insert(id,json!({"row":d["row"],"column":column["index"],"line":d["line"],"symbol":column["column"]}));
            bindings.push(json!({"id":id,"row":row,"value":value,"slot":slot}));
        }
        if !entities.is_empty() || bindings.is_empty() || table["unmapped"] != json!([]) {
            return Err(mismatch());
        }
        for b in &bindings {
            let row = b["row"].as_u64().ok_or_else(mismatch)? as usize;
            let field = plan[&var.entity.plural][row]
                .get_mut(&var.field)
                .ok_or_else(mismatch)?;
            *field = json!(b["slot"]);
        }
        plan["score"] = Value::Null;
        if let Some(run) = original
            && Self::scalar_decisions(&plan, &var)? != run["decisions"]
        {
            return Err(ServiceError::new(
                "unmapped",
                "SolverForge decisions changed during round trip",
            ));
        }
        let exe = engine_for(&self.conn, model)?;
        let engine_digest = engine_digest(&exe)?;
        if target
            .get("engine_digest")
            .is_some_and(|expected| expected != &engine_digest)
        {
            return Err(ServiceError::new(
                "stale_preview",
                "The registered SolverForge binary differs from the saved check",
            ));
        }
        let answer = engine_answer(
            &exe,
            &json!({"command":"evaluate","model":model,"plan":plan}),
            Duration::from_secs(30),
        )?;
        if !answer["score"].is_string()
            || !answer["feasible"].is_boolean()
            || !answer["analysis"].is_array()
        {
            return Err(ServiceError::new(
                "engine_failed",
                "No SolverForge analysis returned",
            ));
        }
        // A fact may share a planning ID with a task. Only the entity type
        // owning the scalar variable identifies a decision in this mapping.
        let links = json!({"type":var.entity.type_name,"locations":locations});
        Ok((
            json!({"model":model,"version":version,"engine_digest":engine_digest,"dataset_revision":self.input_identity(&dataset.id)?["revision"],"dataset":dataset.id,"plan_digest":dataset.plan_digest,"entity":var.entity.plural,"variable":var.field,"range":range.plural,"bindings":bindings,"evaluation":answer,"plan":plan}),
            links,
        ))
    }
}
