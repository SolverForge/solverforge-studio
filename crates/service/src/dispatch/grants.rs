//! Grants authorize a tightly described part of the shared catalog: one
//! stock dataset, or the Workbench catalog with files confined to the
//! project's folder. A local IPC peer is the desktop owner; the MCP boundary
//! never takes an actor, project, grant or operation name from a tool
//! argument. Deleting, removing a model or building a project on an agent's
//! behalf waits for the user to confirm it in Studio.
use super::{Command, Result, Service, ServiceError, now};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::path::{Component, Path, PathBuf};
use studio_project::RequestId;

const STOCK: &str = "model IN ('employee-scheduling','task-scheduling',
    'pickup-delivery-routing','field-service-routing')";

/// Every Workbench operation a catalog grant covers.
pub const CATALOG: [&str; 37] = [
    "workbench.experiment_create",
    "workbench.experiment",
    "workbench.experiments",
    "workbench.experiment_cancel",
    "workbench.experiment_delete",
    "workbench.trends",
    "workbench.status",
    "workbench.models",
    "workbench.model",
    "workbench.model_register",
    "workbench.model_build",
    "workbench.model_remove",
    "workbench.dataset_create",
    "workbench.dataset_check",
    "workbench.datasets",
    "workbench.dataset",
    "workbench.dataset_update",
    "workbench.changes",
    "workbench.edits",
    "workbench.dataset_patch",
    "workbench.dataset_delete",
    "workbench.profile_save",
    "workbench.profile_default",
    "workbench.profile_delete",
    "workbench.profile_export",
    "workbench.profile_import",
    "workbench.solve",
    "workbench.evaluate",
    "workbench.run",
    "workbench.runs",
    "workbench.run_update",
    "workbench.cancel",
    "workbench.explain",
    "workbench.fill",
    "workbench.fill_apply",
    "workbench.compare",
    "workbench.export",
];

/// Operations an agent may only ask for; the user confirms each in Studio.
pub const CONFIRMED: [&str; 5] = [
    "workbench.experiment_delete",
    "workbench.model_register",
    "workbench.model_remove",
    "workbench.dataset_delete",
    "workbench.profile_delete",
];

fn denied() -> ServiceError {
    ServiceError::new(
        "denied",
        "No active grant for this project, operation and dataset",
    )
}

fn outside() -> ServiceError {
    ServiceError::new(
        "protected_path",
        "Agents may only use files inside the project folder",
    )
}

fn count(n: i64, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}

impl Service {
    pub(super) fn grant(&self, cmd: &Command) -> Result<Value> {
        let project = cmd.project.as_ref().ok_or_else(denied)?.as_str();
        match cmd.op.as_str() {
            "grant.issue" => {
                if cmd.args["confirmed"] != true {
                    return Err(denied());
                }
                let revision = if cmd.args["scope"] == "load" {
                    let reviewed = cmd.args["revision"].as_str().ok_or_else(denied)?;
                    let current = self.conn.query_row(
                        "SELECT id FROM revisions WHERE project_id=?1 ORDER BY rowid DESC LIMIT 1",
                        [project], |r| r.get::<_, String>(0),
                    ).optional()?.ok_or_else(denied)?;
                    if reviewed != current
                        || !self.conn.query_row(
                            "SELECT EXISTS(SELECT 1 FROM investigations WHERE revision=?1)",
                            [reviewed],
                            |r| r.get::<_, bool>(0),
                        )?
                    {
                        return Err(ServiceError::new(
                            "stale_preview",
                            "Open the current load before sharing it",
                        ));
                    }
                    Some(current)
                } else {
                    None
                };
                let dataset = match cmd.args["scope"].as_str() {
                    Some("catalog" | "load") => None,
                    _ => {
                        let dataset = cmd.args["dataset"].as_str().ok_or_else(denied)?;
                        let stock: bool = self.conn.query_row(
                            &format!(
                                "SELECT EXISTS(SELECT 1 FROM wb_datasets WHERE id=?1 AND {STOCK})"
                            ),
                            [dataset],
                            |r| r.get(0),
                        )?;
                        if !stock {
                            return Err(denied());
                        }
                        Some(dataset)
                    }
                };
                let scope = if revision.is_some() {
                    "load"
                } else if dataset.is_some() {
                    "dataset"
                } else {
                    "catalog"
                };
                let id = RequestId::generate();
                let added = self.conn.execute(
                    "INSERT OR IGNORE INTO agent_grants(id,project,scope,dataset,created_at,revision)
                     VALUES(?1,?2,?3,?4,?5,?6)",
                    params![id.as_str(), project, scope, dataset, now(), revision],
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
                self.conn.execute(
                    "UPDATE agent_requests SET status='denied', decided_at=?1
                     WHERE grant_id=?2 AND status='pending'",
                    params![now(), id],
                )?;
            }
            _ => {}
        }
        let grant = self
            .conn
            .query_row(
                "SELECT g.id,g.scope,g.dataset,d.name,d.model,g.revision FROM agent_grants g
                 LEFT JOIN wb_datasets d ON d.id=g.dataset
                 WHERE g.project=?1 AND g.revoked_at IS NULL",
                [project],
                |r| {
                    Ok(json!({
                        "id":r.get::<_,String>(0)?, "scope":r.get::<_,String>(1)?, "revision":r.get::<_,Option<String>>(5)?,
                        "dataset":r.get::<_,Option<String>>(2)?,
                        "name":r.get::<_,Option<String>>(3)?, "model":r.get::<_,Option<String>>(4)?
                    }))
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

    /// Checks an agent command against its grant. Returns the arguments
    /// the operation runs with when a file path had to be resolved.
    pub(super) fn authorize_agent(&mut self, cmd: &Command) -> Result<Option<Value>> {
        let grant = cmd.actor.strip_prefix("mcp:").ok_or_else(denied)?;
        let project = cmd.project.as_ref().ok_or_else(denied)?.as_str();
        let (dataset, folder, revision): (Option<String>, String, Option<String>) = self
            .conn
            .query_row(
                "SELECT g.dataset,p.data_dir,g.revision FROM agent_grants g JOIN projects p ON p.id=g.project
                 WHERE g.id=?1 AND g.project=?2 AND g.revoked_at IS NULL",
                params![grant, project],
                |r| Ok((r.get(0)?, r.get(1)?,r.get(2)?)),
            )
            .optional()?
            .ok_or_else(denied)?;
        if matches!(cmd.op.as_str(), "grant.scope" | "grant.request") {
            return Ok(None);
        }
        if let Some(rev) = revision {
            if !matches!(
                cmd.op.as_str(),
                "dispatch.current" | "dispatch.capture" | "preview_move" | "apply" | "discard"
            ) || cmd.expected_revision.as_ref().map(|r| r.as_str()) != Some(rev.as_str())
            {
                return Err(denied());
            }
            return Ok(None);
        }
        let Some(dataset) = dataset else {
            if !CATALOG.contains(&cmd.op.as_str()) {
                return Err(denied());
            }
            let Some(path) = cmd.args["path"].as_str() else {
                return Ok(None);
            };
            let real = confine(
                Path::new(&folder),
                path,
                cmd.op == "workbench.model_register",
                matches!(
                    cmd.op.as_str(),
                    "workbench.export" | "workbench.profile_export"
                ),
            )?;
            let mut args = cmd.args.to_owned();
            args["path"] = json!(real);
            return Ok(Some(args));
        };
        self.authorize_dataset(cmd, &dataset)?;
        Ok(None)
    }

    fn authorize_dataset(&mut self, cmd: &Command, dataset: &str) -> Result<()> {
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

    /// Records an agent's request for an operation the user confirms.
    pub(super) fn request_confirmation(&mut self, cmd: &Command) -> Result<Value> {
        let grant = cmd.actor.strip_prefix("mcp:").ok_or_else(denied)?;
        let text = if cmd.op == "apply" {
            self.transfer_confirmation(cmd)?
        } else {
            self.confirmation_text(&cmd.op, &cmd.args)?
        };
        let id = RequestId::generate();
        self.conn.execute(
            "INSERT INTO agent_requests(id,grant_id,op,args,text,status,created_at)
             VALUES(?1,?2,?3,?4,?5,'pending',?6)",
            params![
                id.as_str(),
                grant,
                cmd.op,
                cmd.args.to_string(),
                text,
                now()
            ],
        )?;
        Ok(
            json!({"ok":false,"code":"awaiting_confirmation","request":id.as_str(),"text":text,
            "error":"Waiting for the user to confirm in Studio"}),
        )
    }

    /// An agent's own request, or every pending one for the desktop.
    pub(super) fn grant_requests(&self, cmd: &Command) -> Result<Value> {
        if let Some(grant) = cmd.actor.strip_prefix("mcp:") {
            let id = cmd.args["request"].as_str().ok_or_else(denied)?;
            let (status, result): (String, Option<String>) = self
                .conn
                .query_row(
                    "SELECT status,result FROM agent_requests WHERE id=?1 AND grant_id=?2",
                    params![id, grant],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?
                .ok_or_else(denied)?;
            let result = result.and_then(|r| serde_json::from_str::<Value>(&r).ok());
            return Ok(json!({"ok":true,"status":status,"result":result}));
        }
        let mut query = self.conn.prepare(
            "SELECT r.id,r.text,r.created_at,p.name,p.data_dir,g.revision,t.proposal FROM agent_requests r
             JOIN agent_grants g ON g.id=r.grant_id JOIN projects p ON p.id=g.project
             LEFT JOIN proposals t ON r.op='apply' AND t.revision=g.revision
                AND t.actor='mcp:' || g.id AND t.id=json_extract(r.args,'$.preview')
                AND t.proposal=json_extract(r.args,'$.digest') AND t.state='open'
                AND t.expires>unixepoch()
             WHERE r.status='pending' AND g.revoked_at IS NULL
             ORDER BY CAST(r.created_at AS INTEGER) DESC, r.rowid DESC",
        )?;
        let rows = query.query_map([], |r| {
            Ok(json!({
                "id":r.get::<_,String>(0)?, "text":r.get::<_,String>(1)?,
                "created_at":r.get::<_,String>(2)?, "project":r.get::<_,String>(3)?,
                "path":r.get::<_,String>(4)?, "revision":r.get::<_,Option<String>>(5)?,
                "proposal":r.get::<_,Option<String>>(6)?
            }))
        })?;
        let mut requests = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        for request in &mut requests {
            if let Some(sha) = request["proposal"].as_str() {
                request["diff"] = self.record(sha)?;
            }
        }
        Ok(json!({"ok":true,"requests":requests}))
    }

    /// The desktop's answer: run the operation as asked, or refuse it.
    pub(super) fn grant_decide(&mut self, cmd: &Command) -> Result<Value> {
        if cmd.actor != "ui" {
            return Err(denied());
        }
        let id = cmd.args["request"].as_str().ok_or_else(denied)?;
        let (op, args, project, grant, revision): (String, String, String, String, Option<String>) =
            self.conn
                .query_row(
                    "SELECT r.op,r.args,g.project,g.id,g.revision FROM agent_requests r
                 JOIN agent_grants g ON g.id=r.grant_id
                 WHERE r.id=?1 AND r.status='pending' AND g.revoked_at IS NULL",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .optional()?
                .ok_or_else(|| ServiceError::new("not_found", "No pending request"))?;
        let approved = cmd.args["approve"] == true;
        let result = if approved {
            let mut args: Value = serde_json::from_str(&args)
                .map_err(|e| ServiceError::new("storage", e.to_string()))?;
            if op == "workbench.experiment_delete" {
                args["confirmed"] = json!(true);
            }
            let revision_bound = revision.is_some();
            let run = Command {
                v: 1,
                id: id.to_owned(),
                project: Some(studio_project::id::ProjectId(project)),
                expected_revision: revision
                    .as_ref()
                    .map(|r| studio_project::RevisionId(r.to_owned())),
                op,
                args,
                actor: if revision_bound {
                    format!("mcp:{grant}")
                } else {
                    "ui".into()
                },
            };
            if revision_bound {
                self.investigate(&run)
            } else {
                self.workbench(&run)
            }
            .unwrap_or_else(|e| e.to_json())
        } else {
            json!({"ok":false,"code":"denied","error":"The user declined this request"})
        };
        self.conn.execute(
            "UPDATE agent_requests SET status=?1,result=?2,decided_at=?3 WHERE id=?4",
            params![
                if approved { "approved" } else { "denied" },
                result.to_string(),
                now(),
                id
            ],
        )?;
        Ok(json!({"ok":true,"result":result,"revision":revision}))
    }

    /// The sentence the user confirms, naming what would be lost or run.
    fn confirmation_text(&self, op: &str, args: &Value) -> Result<String> {
        let text = |key: &str| args[key].as_str().unwrap_or_default();
        let one = |sql: &str, keys: &[&str]| -> Result<(Option<String>, i64)> {
            Ok(self
                .conn
                .query_row(sql, rusqlite::params_from_iter(keys), |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })
                .optional()?
                .unwrap_or((None, 0)))
        };
        Ok(match op {
            "workbench.model_register" => format!(
                "Build the solverforge-cli project at {} and register it as a model? Building runs \
                 the project's own code (build scripts and macros) on this machine.",
                text("path")
            ),
            // Nothing to ask about a target that is missing or cannot go:
            // the refusal is the operation's own.
            "workbench.model_remove" => {
                let (Some(name), n) = one(
                    "SELECT m.name,(SELECT count(*) FROM wb_datasets d WHERE d.model=m.id)
                     FROM wb_models m WHERE m.id=?1",
                    &[text("model")],
                )?
                else {
                    return Err(ServiceError::new(
                        "stock_model",
                        format!(
                            "{} is not a custom model; only custom models can be removed",
                            text("model")
                        ),
                    ));
                };
                format!(
                    "Remove the custom model “{name}” with its {} and their runs? The project's files stay.",
                    count(n, "dataset")
                )
            }
            "workbench.experiment_delete" => {
                let (Some(name), n) = one(
                    "SELECT e.name,(SELECT count(*) FROM wb_runs WHERE experiment=e.id) FROM wb_experiments e WHERE e.id=?1",
                    &[text("experiment")],
                )?
                else {
                    return Err(ServiceError::new(
                        "unknown_experiment",
                        "Experiment not found",
                    ));
                };
                format!(
                    "Delete the experiment “{name}” and its {}?",
                    count(n, "run")
                )
            }
            "workbench.dataset_delete" => {
                let (Some(name), n) = one(
                    "SELECT d.name,(SELECT count(*) FROM wb_runs r WHERE r.dataset=d.id)
                     FROM wb_datasets d WHERE d.id=?1",
                    &[text("dataset")],
                )?
                else {
                    return Err(ServiceError::new("not_found", "No such dataset"));
                };
                format!("Delete the dataset “{name}” and its {}?", count(n, "run"))
            }
            _ => {
                let (Some(name), _) = one(
                    "SELECT name,0 FROM wb_profiles WHERE model=?1 AND (id=?2 OR name=?2)
                     ORDER BY id=?2 DESC LIMIT 1",
                    &[text("model"), text("profile")],
                )?
                else {
                    return Err(ServiceError::new("not_found", "No such profile"));
                };
                format!(
                    "Delete the profile “{name}” of {}? Runs made with it keep their results.",
                    text("model")
                )
            }
        })
    }
}

/// Resolves an agent's path against the project folder and refuses it
/// unless its real location stays inside. A file to write need not exist;
/// its directory must.
fn confine(folder: &Path, path: &str, directory: bool, write: bool) -> Result<String> {
    let root = folder.canonicalize().map_err(|_| outside())?;
    let given = Path::new(path);
    let joined = if given.is_absolute() {
        given.to_path_buf()
    } else {
        root.join(given)
    };
    if write
        && joined
            .components()
            .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(outside());
    }
    let real: PathBuf = if write {
        let name = joined.file_name().ok_or_else(outside)?;
        let parent = joined.parent().ok_or_else(outside)?;
        let real = parent.canonicalize().map_err(|_| outside())?.join(name);
        real.canonicalize().unwrap_or(real)
    } else {
        joined.canonicalize().map_err(|_| {
            ServiceError::new(
                "not_found",
                format!(
                    "no {} at {path}",
                    if directory { "directory" } else { "file" }
                ),
            )
        })?
    };
    if !real.starts_with(&root) {
        return Err(outside());
    }
    real.into_os_string()
        .into_string()
        .map_err(|_| ServiceError::new("invalid_path", "Expected a UTF-8 path"))
}
