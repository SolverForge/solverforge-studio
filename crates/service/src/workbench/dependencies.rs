use super::*;

impl Service {
    pub(super) fn related(&self, args: &Value) -> Result<Value, ServiceError> {
        let kind = args["kind"]
            .as_str()
            .filter(|k| {
                matches!(
                    *k,
                    "dataset" | "model" | "artifact" | "experiment" | "problem" | "profile" | "run"
                )
            })
            .ok_or_else(|| invalid_argument("a record kind"))?;
        let id = args["id"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| invalid_argument("a record id"))?;
        let offset = match args.get("offset") {
            None => 0,
            Some(n) => n
                .as_u64()
                .filter(|n| *n <= i64::MAX as u64)
                .ok_or_else(|| invalid_argument("a nonnegative offset"))?,
        };
        let mut stmt = self.conn.prepare_cached(include_str!("related.sql"))?;
        let mut items = stmt.query_map(params![kind,id,args["revision"].as_str(),offset], |r| Ok(json!({
            "kind":r.get::<_,String>(0)?,"id":r.get::<_,Option<String>>(1)?,"revision":r.get::<_,Option<String>>(2)?,
            "number":r.get::<_,Option<i64>>(3)?,"role":r.get::<_,String>(4)?,"name":r.get::<_,Option<String>>(5)?,
            "owner":r.get::<_,Option<String>>(6)?,"available":r.get::<_,bool>(7)?
        })))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let more = items.len() > 12;
        items.truncate(12);
        Ok(json!({"ok":true,"items":items,"next":more.then_some(offset+12)}))
    }

    /// A held-out input has no run until the final stage. Check the selection
    /// as well as actual executions, including variant and judge references.
    pub(super) fn dependent_records(
        &self,
        kind: &str,
        id: &str,
    ) -> Result<Vec<String>, ServiceError> {
        let mut query = self.conn.prepare(
            "WITH affected AS (
                SELECT id,experiment,status,judge_config,judged_score,score,judge_error FROM wb_runs
                WHERE (?1='dataset' AND dataset=?2) OR (?1='model' AND model=?2)
                   OR (?1='experiment' AND experiment=?2) OR (?1='profile' AND profile=?2)
             )
             SELECT 'Experiment: '||e.name FROM wb_experiments e WHERE
                (?1='dataset' AND e.id IN (SELECT experiment FROM experiment_input WHERE dataset=?2))
                OR (?1='model' AND (e.model=?2 OR EXISTS(SELECT 1 FROM json_each(e.versions) v WHERE v.value->>'model'=?2)))
                OR (?1='profile' AND (e.judge=?2 OR EXISTS(SELECT 1 FROM json_each(e.versions) v WHERE v.value->>'profile'=?2)))
                OR (?1!='experiment' AND e.id IN (SELECT experiment FROM affected))
             UNION SELECT 'Problem: '||problem FROM problem_dataset WHERE ?1='dataset' AND target=?2
             UNION SELECT 'Problem: '||problem FROM problem_model WHERE ?1='model' AND target=?2
             UNION SELECT 'Problem: '||problem FROM problem_profile WHERE ?1='model' AND model=?2
             UNION SELECT 'Filed run: '||run FROM run_owner WHERE ?1!='experiment' AND run IN (SELECT id FROM affected)
             UNION SELECT 'Finding: '||claim FROM wb_findings WHERE ?1='experiment' AND experiment=?2
             UNION SELECT 'Variant: '||model FROM wb_builds WHERE ?1='model' AND parent_model=?2
             UNION SELECT 'Run: '||id FROM affected WHERE ?1='profile' OR (status IN ('completed','incomplete')
                AND judge_config IS NOT NULL AND score IS NOT NULL AND judged_score IS NULL AND judge_error IS NULL)
             UNION SELECT 'Derived dataset: '||d.name FROM wb_datasets d,json_each(d.patch) p
                WHERE p.value->>'from_run' IN (SELECT id FROM affected)
                   OR (?1='dataset' AND d.id=?2 AND p.value->>'op'='formulation')
             ORDER BY 1",
        )?;
        Ok(query
            .query_map([kind, id], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub(super) fn require_disposable(&self, kind: &str, id: &str) -> Result<(), ServiceError> {
        let uses = self.dependent_records(kind, id)?;
        if !uses.is_empty() {
            return Err(ServiceError::new(
                "in_use",
                format!("Cannot delete {kind}. Used by {}", uses.join(", ")),
            ));
        }
        Ok(())
    }
}
