//! Execute a complete one-hot assignment against a registered CLI model.
use super::*;
use std::collections::BTreeMap;

fn mismatch() -> ServiceError {
    ServiceError::new(
        "unmapped",
        "Expected one scalar variable, exact choices and matching unique entity and range IDs",
    )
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

impl Service {
    pub(crate) fn candidate_targets(&self) -> Result<Value, ServiceError> {
        let mut stmt = self.conn.prepare("SELECT d.id,d.name,d.model,d.plan_digest,m.version FROM wb_datasets d JOIN wb_models m ON m.id=d.model WHERE d.plan_digest IS NOT NULL ORDER BY d.rowid DESC")?;
        let rows = stmt.query_map([],|r| Ok(json!({"dataset":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,"model":r.get::<_,String>(2)?,"plan_digest":r.get::<_,String>(3)?,"version":r.get::<_,String>(4)?})))?;
        Ok(Value::Array(rows.collect::<rusqlite::Result<Vec<_>>>()?))
    }

    pub(crate) fn evaluate_projection(
        &self,
        target: &Value,
        table: &Value,
    ) -> Result<Value, ServiceError> {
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
        if target["model"] != *model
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
        let [var] = project.variables.as_slice() else {
            return Err(mismatch());
        };
        let range = var
            .target
            .as_ref()
            .filter(|_| !var.list)
            .ok_or_else(mismatch)?;
        let mut plan = self.dataset_plan(dataset.plan_digest.as_deref())?;
        let mut entities = positions(&plan, &var.entity)?;
        let values = positions(&plan, range)?;
        let decisions = table["decisions"].as_array().ok_or_else(mismatch)?;
        let mut bindings = Vec::new();
        for d in decisions {
            let id = d["id"].as_str().ok_or_else(mismatch)?;
            let row = entities.remove(id).ok_or_else(mismatch)?;
            let value = d["decoded"].as_str().ok_or_else(mismatch)?;
            let slot = *values.get(value).ok_or_else(mismatch)?;
            let choices = d["choices"].as_array().ok_or_else(mismatch)?;
            if d["variable"] != var.field
                || d["round_trip"] != true
                || choices.len() != values.len()
                || !choices
                    .iter()
                    .all(|c| c["value"].as_str().is_some_and(|v| values.contains_key(v)))
            {
                return Err(mismatch());
            }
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
        let exe = engine_for(&self.conn, model)?;
        let engine_digest = hex_digest(&std::fs::read(&exe).map_err(|_| engine_missing())?);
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
        Ok(
            json!({"model":model,"version":version,"engine_digest":engine_digest,"dataset":dataset.id,"plan_digest":dataset.plan_digest,"entity":var.entity.plural,"variable":var.field,"range":range.plural,"bindings":bindings,"evaluation":answer,"plan":plan}),
        )
    }
}
