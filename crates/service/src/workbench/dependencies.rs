use super::*;

impl Service {
    pub(super) fn impact(&self, args: &Value) -> Result<Value, ServiceError> {
        let kind = args["kind"]
            .as_str()
            .filter(|k| {
                matches!(
                    *k,
                    "dataset" | "model" | "experiment" | "problem" | "profile"
                )
            })
            .ok_or_else(|| invalid_argument("a removable record kind"))?;
        let id = args["id"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| invalid_argument("a record id"))?;
        let mut stmt = self.conn.prepare_cached(include_str!("impact.sql"))?;
        let rows = stmt
            .query_map([kind, id], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut counts = std::collections::BTreeMap::new();
        for row in &rows {
            let item: Value =
                serde_json::from_str(row).map_err(|_| invalid_argument("invalid dependency"))?;
            *counts
                .entry(item[0].as_str().unwrap_or_default().to_owned())
                .or_insert(0usize) += 1;
        }
        if !counts.contains_key(kind) {
            return Err(ServiceError::new(
                "unknown_record",
                "Record no longer available",
            ));
        }
        let action = if kind == "problem" {
            "archive"
        } else {
            "delete"
        };
        let links = self.blockers(kind, id)?;
        let blockers = self.dependent_records(kind, id)?;
        let token = hex_digest(
            json!([action, kind, id, rows, blockers])
                .to_string()
                .as_bytes(),
        );
        Ok(
            json!({"ok":true,"action":action,"counts":counts,"protected_by":blockers,"blockers":links,"impact_token":token}),
        )
    }

    pub(super) fn verify_impact(
        &self,
        args: &Value,
        kind: &str,
        id: &str,
    ) -> Result<(), ServiceError> {
        if let Some(expected) = args.get("impact_token")
            && *expected != self.impact(&json!({"kind":kind,"id":id}))?["impact_token"]
        {
            return Err(ServiceError::new(
                "stale",
                "Affected records changed. Review the impact again.",
            ));
        }
        Ok(())
    }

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
            "owner":r.get::<_,Option<String>>(6)?,"available":r.get::<_,bool>(7)?,
            "created_at":r.get::<_,Option<String>>(8)?,"status":r.get::<_,Option<String>>(9)?,
            "optimizer":r.get::<_,Option<String>>(10)?,"owner_name":r.get::<_,Option<String>>(11)?,
            "score":r.get::<_,Option<String>>(12)?,"feasible":r.get::<_,Option<bool>>(13)?,
            "profile_name":r.get::<_,Option<String>>(14)?,"profile_revision":r.get::<_,Option<i64>>(15)?
        })))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let more = items.len() > 12;
        items.truncate(12);
        Ok(json!({"ok":true,"items":items,"next":more.then_some(offset+12)}))
    }

    pub(super) fn dependent_records(
        &self,
        kind: &str,
        id: &str,
    ) -> Result<Vec<String>, ServiceError> {
        Ok(self
            .blockers(kind, id)?
            .iter()
            .filter_map(|b| b["text"].as_str().map(str::to_owned))
            .collect())
    }

    /// Every record that keeps this one from being removed, in words and as a
    /// link. A held-out input has no run until the final stage, so this checks
    /// the selection as well as actual executions, including variant and judge
    /// references.
    fn blockers(&self, kind: &str, id: &str) -> Result<Vec<Value>, ServiceError> {
        let mut query = self.conn.prepare(
            "WITH affected AS (
                SELECT id,model,experiment,status,judge_config,judged_score,score,judge_error FROM wb_runs
                WHERE (?1='dataset' AND dataset=?2) OR (?1='model' AND model=?2)
                   OR (?1='experiment' AND experiment=?2) OR (?1='profile' AND profile=?2)
             ), links(problem) AS (
                SELECT problem FROM problem_dataset WHERE ?1='dataset' AND target=?2
                UNION SELECT problem FROM problem_dataset WHERE ?1='model' AND target IN (SELECT id FROM wb_datasets WHERE model=?2)
                UNION SELECT problem FROM problem_builds WHERE ?1='model' AND build IN (SELECT id FROM wb_builds WHERE model=?2)
                UNION SELECT problem FROM problem_profile WHERE ?1='profile' AND profile=?2
                UNION SELECT problem FROM problem_model WHERE ?1='model' AND target=?2
                UNION SELECT problem FROM problem_profile WHERE ?1='model' AND model=?2
             )
             SELECT 'Experiment: '||e.name,'experiment',e.id,e.model FROM wb_experiments e WHERE
                (?1='dataset' AND e.id IN (SELECT experiment FROM experiment_input WHERE dataset=?2))
                OR (?1='model' AND (e.model=?2 OR EXISTS(SELECT 1 FROM json_each(e.versions) v WHERE v.value->>'model'=?2)))
                OR (?1='profile' AND (e.judge=?2 OR EXISTS(SELECT 1 FROM json_each(e.versions) v WHERE v.value->>'profile'=?2)))
                OR (?1!='experiment' AND e.id IN (SELECT experiment FROM affected))
             UNION SELECT 'Problem: '||(SELECT name FROM problem_revisions n WHERE n.problem=l.problem ORDER BY revision DESC LIMIT 1),'problem',l.problem,NULL FROM links l
             UNION SELECT 'Build: '||id,'model',model,model FROM wb_builds WHERE ?1='model' AND model=?2 AND status IN ('queued','building')
             UNION SELECT 'Checked input: '||d.name,'dataset',d.id,d.model FROM revision_check c JOIN dataset_revision v ON v.id=c.revision JOIN wb_datasets d ON d.id=v.dataset
                WHERE (?1='model' AND d.model=?2) OR (?1='dataset' AND d.id=?2)
             UNION SELECT 'Filed run: '||o.run,'run',o.run,a.model FROM run_owner o JOIN affected a ON a.id=o.run WHERE ?1!='experiment'
             UNION SELECT 'Finding: '||claim,'experiment',experiment,NULL FROM wb_findings WHERE ?1='experiment' AND experiment=?2
             UNION SELECT 'Variant: '||model,'model',model,model FROM wb_builds WHERE ?1='model' AND parent_model=?2
             UNION SELECT 'Run: '||id,'run',id,model FROM affected WHERE ?1='profile' OR status IN ('queued','solving') OR (status IN ('completed','incomplete')
                AND judge_config IS NOT NULL AND score IS NOT NULL AND judged_score IS NULL AND judge_error IS NULL)
             UNION SELECT 'Derived dataset: '||d.name,'dataset',d.id,d.model FROM wb_datasets d JOIN dataset_revision v ON v.dataset=d.id
                WHERE v.source_run IN (SELECT id FROM affected)
             ORDER BY 1",
        )?;
        Ok(query
            .query_map([kind, id], |r| {
                Ok(
                    json!({"text":r.get::<_,String>(0)?,"kind":r.get::<_,String>(1)?,
                    "id":r.get::<_,String>(2)?,"model":r.get::<_,Option<String>>(3)?}),
                )
            })?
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
