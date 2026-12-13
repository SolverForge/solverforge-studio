//! Grants authorize a tightly described subset of the shared catalog. A local
//! IPC peer is the desktop owner; the MCP boundary never takes an actor, project,
//! grant, operation name or filesystem path from a tool argument.
use super::{Command, Result, Service, ServiceError, now};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use studio_project::RequestId;

const STOCK: &str = "model IN ('employee-scheduling','task-scheduling',
    'pickup-delivery-routing','field-service-routing')";

fn denied() -> ServiceError {
    ServiceError::new(
        "denied",
        "No active grant for this project, operation and dataset",
    )
}

impl Service {
    pub(super) fn grant(&self, cmd: &Command) -> Result<Value> {
        let project = cmd.project.as_ref().ok_or_else(denied)?.as_str();
        match cmd.op.as_str() {
            "grant.issue" => {
                let dataset = cmd.args["dataset"].as_str().ok_or_else(denied)?;
                let stock: bool = self.conn.query_row(
                    &format!("SELECT EXISTS(SELECT 1 FROM wb_datasets WHERE id=?1 AND {STOCK})"),
                    [dataset],
                    |r| r.get(0),
                )?;
                if cmd.args["confirmed"] != true || !stock {
                    return Err(denied());
                }
                let id = RequestId::generate();
                let added = self.conn.execute(
                    "INSERT OR IGNORE INTO agent_grants(id,project,dataset,created_at)
                     VALUES(?1,?2,?3,?4)",
                    params![id.as_str(), project, dataset, now()],
                )?;
                if added == 0 {
                    return Err(ServiceError::new(
                        "grant_exists",
                        "Revoke the current grant first",
                    ));
                }
            }
            "grant.revoke" => {
                let id = cmd.args["grant"].as_str().ok_or_else(denied)?;
                let changed = self.conn.execute(
                    "UPDATE agent_grants SET revoked_at=?1
                     WHERE id=?2 AND project=?3 AND revoked_at IS NULL",
                    params![now(), id, project],
                )?;
                if changed != 1 {
                    return Err(denied());
                }
            }
            _ => {}
        }
        let grant = self
            .conn
            .query_row(
                "SELECT g.id,g.dataset,d.name,d.model FROM agent_grants g
             JOIN wb_datasets d ON d.id=g.dataset
             WHERE g.project=?1 AND g.revoked_at IS NULL",
                [project],
                |r| {
                    Ok(
                        json!({"id":r.get::<_,String>(0)?,"dataset":r.get::<_,String>(1)?,
                "name":r.get::<_,String>(2)?,"model":r.get::<_,String>(3)?}),
                    )
                },
            )
            .optional()?;
        let mut choices = Vec::new();
        if grant.is_none() && cmd.actor == "ui" {
            let mut query = self.conn.prepare(&format!(
                "SELECT id,model,name FROM wb_datasets WHERE {STOCK} ORDER BY model,name,id"
            ))?;
            let rows = query.query_map([], |row| {
                Ok(json!({
                    "id":row.get::<_,String>(0)?, "model":row.get::<_,String>(1)?,
                    "name":row.get::<_,String>(2)?
                }))
            })?;
            choices = rows.collect::<rusqlite::Result<_>>()?;
        }
        Ok(json!({"ok":true,"grant":grant,"choices":choices}))
    }

    pub(super) fn authorize_agent(&mut self, cmd: &Command) -> Result<()> {
        let grant = cmd.actor.strip_prefix("mcp:").ok_or_else(denied)?;
        let project = cmd.project.as_ref().ok_or_else(denied)?.as_str();
        let dataset:String = self.conn.query_row(
            "SELECT dataset FROM agent_grants WHERE id=?1 AND project=?2 AND revoked_at IS NULL",
            params![grant,project],|r|r.get(0),
        ).optional()?.ok_or_else(denied)?;
        if cmd.op == "grant.scope" {
            return Ok(());
        }
        let args = cmd.args.as_object().ok_or_else(denied)?;
        let fields: &[&str] = match cmd.op.as_str() {
            "workbench.run" | "workbench.explain" | "workbench.cancel" | "workbench.run_update" => {
                let run = cmd.args["run"].as_str().ok_or_else(denied)?;
                if !self.conn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM wb_runs WHERE id=?1 AND dataset=?2)",
                    params![run, dataset],
                    |r| r.get::<_, bool>(0),
                )? {
                    return Err(denied());
                }
                match cmd.op.as_str() {
                    "workbench.run" => &["run", "include_plan", "max_matches"],
                    "workbench.explain" => &["run", "constraint", "entity", "limit"],
                    "workbench.run_update" => &["run", "label"],
                    _ => &["run"],
                }
            }
            _ if cmd.args["dataset"] != dataset => return Err(denied()),
            "workbench.dataset" => &["dataset", "include_plan"],
            "workbench.runs" => &["dataset", "status"],
            "workbench.evaluate" => &["dataset"],
            "workbench.solve" => {
                let overrides = cmd.args["overrides"].as_object().ok_or_else(denied)?;
                let solve = cmd.args["overrides"]["solve"]
                    .as_object()
                    .ok_or_else(denied)?;
                if overrides.len() != 1
                    || solve.len() != 1
                    || !solve
                        .get("seconds")
                        .and_then(Value::as_u64)
                        .is_some_and(|s| (1..=60).contains(&s))
                {
                    return Err(denied());
                }
                &["dataset", "overrides"]
            }
            _ => return Err(denied()),
        };
        if args.keys().any(|k| !fields.contains(&k.as_str())) {
            return Err(denied());
        }
        if cmd.op == "workbench.solve" {
            let effective = self.workbench_op("workbench.settings", &cmd.args)?;
            if !effective["settings"]["solve"]["seconds"]
                .as_u64()
                .is_some_and(|s| (1..=60).contains(&s))
            {
                return Err(denied());
            }
        }
        Ok(())
    }
}
