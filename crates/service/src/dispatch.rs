//! Command dispatch: one authority for every operation. The same handler
//! serves a button and an agent; effects persist identically.

mod investigation;
use crate::{artifact::ArtifactStore, store};
use investigation::Review;
use rusqlite::{Connection, OptionalExtension};
impl From<rusqlite::Error> for ServiceError {
    fn from(e: rusqlite::Error) -> Self {
        Self::new("storage", e.to_string())
    }
}
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use studio_project::id::{ProjectId, RevisionId};
use studio_project::revision::{Change, Part, Revision, RevisionDigest, RevisionGraph};

#[derive(Debug, thiserror::Error)]
#[error("{code}: {message}")]
pub struct ServiceError {
    pub code: String,
    pub message: String,
}

impl ServiceError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }

    pub fn to_json(&self) -> Value {
        serde_json::json!({ "ok": false, "code": self.code, "error": self.message })
    }
}

type Result<T> = std::result::Result<T, ServiceError>;

/// The command envelope. `expected_revision` rejects stale writes; the
/// idempotency key is scoped to the project across both clients.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Command {
    pub v: u32,
    pub id: String,
    #[serde(default)]
    pub project: Option<ProjectId>,
    #[serde(default)]
    pub expected_revision: Option<RevisionId>,
    pub op: String,
    #[serde(default)]
    pub args: Value,
    /// Caller attribution for the original effect.
    #[serde(default = "default_actor")]
    pub actor: String,
}

fn default_actor() -> String {
    "ui".into()
}

/// The service: owns the database, artifacts and in-memory revision graphs.
pub struct Service {
    pub(crate) conn: Connection,
    pub(crate) artifacts: ArtifactStore,
    graphs: std::collections::HashMap<ProjectId, RevisionGraph>,
    /// The engine's model catalog (describes never change
    /// for a pinned engine) and the solve queue.
    pub(crate) wb_describes: std::sync::Mutex<std::collections::HashMap<String, serde_json::Value>>,
    pub(crate) queue: std::sync::Arc<crate::workbench::Queue>,
    /// Set when a command queued Workbench solves: the queue is kicked
    /// once it commits.
    pub(crate) map_start: Option<Box<dyn FnOnce() + Send>>,
    pub(crate) removed_engine: Option<std::path::PathBuf>,
    pub(crate) wb_kick: Option<std::path::PathBuf>,
    /// Custom model builds a command queued: started once it commits.
    pub(crate) wb_builds: Vec<(String, String)>,
}

impl Service {
    /// Open a service rooted at `data_dir` (service.db + artifacts/ inside).
    pub fn open(data_dir: &std::path::Path) -> Result<Self> {
        let conn = store::open(&data_dir.join("service.db"))?;
        let artifacts = ArtifactStore::open(data_dir.join("artifacts"))
            .map_err(|e| ServiceError::new("storage", e.to_string()))?;
        crate::workbench::interrupt_orphans(&conn)?;
        crate::workbench::interrupt_builds(&conn)?;
        crate::receipts::schedule(&conn, &data_dir.join("service.db"))?;
        let mut service = Self::with_store(conn, artifacts);
        service.initialize_library()?;
        Ok(service)
    }

    pub(crate) fn with_store(conn: Connection, artifacts: ArtifactStore) -> Self {
        Self {
            conn,
            artifacts,
            graphs: std::collections::HashMap::new(),
            wb_describes: std::sync::Mutex::new(std::collections::HashMap::new()),
            queue: crate::workbench::Queue::new(0),
            map_start: None,
            removed_engine: None,
            wb_kick: None,
            wb_builds: Vec::new(),
        }
    }

    /// How many Workbench solves run at once; 0 is upstream's automatic
    /// policy (a quarter of the logical CPUs, at least one).
    pub fn set_parallel_solves(&self, parallel: usize) {
        self.queue.set_parallel(parallel);
    }

    /// A stored artifact's bytes, re-verified against its digest.
    pub(crate) fn artifact_bytes(&self, digest: &str) -> Result<Vec<u8>> {
        self.artifacts
            .get_verified(digest)
            .map_err(|e| ServiceError::new("storage", e.to_string()))?
            .ok_or_else(|| ServiceError::new("invalid_artifact", "missing artifact"))
    }

    /// A stored artifact parsed as JSON.
    pub(crate) fn artifact_json(&self, digest: &str) -> Result<serde_json::Value> {
        serde_json::from_slice(&self.artifact_bytes(digest)?)
            .map_err(|e| ServiceError::new("storage", format!("artifact {digest}: {e}")))
    }

    /// Dispatch one command and produce the JSON receipt. Idempotent per
    /// (project, key); a different body under the same key conflicts.
    pub fn dispatch(&mut self, cmd: &Command) -> Value {
        let receipt = self.transaction(cmd, &mut Review::Inline);
        if receipt.is_err() {
            self.graphs.clear();
        }
        match receipt {
            Ok(value) => value,
            Err(err) => err.to_json(),
        }
    }

    /// Release both the service mutex and SQLite transaction for a long solve.
    /// Repeat receipt, revision and mapping checks before publishing its result.
    pub(crate) fn review_shared(service: &std::sync::Mutex<Self>, cmd: &Command) -> Result<Value> {
        let lock = || {
            service
                .lock()
                .map_err(|_| ServiceError::new("busy", "Service unavailable"))
        };
        let mut stage = Review::Prepare;
        let response = lock()?.transaction(cmd, &mut stage)?;
        let Review::Pending {
            snapshot,
            source,
            args,
        } = stage
        else {
            return Ok(response);
        };
        let result = Self::run_dossier(snapshot, &source, &args)?;
        lock()?.transaction(cmd, &mut Review::Ready { args, result })
    }

    fn transaction(&mut self, cmd: &Command, stage: &mut Review) -> Result<Value> {
        // Poll a consistent WAL snapshot without competing with workers for
        // the writer slot. Mutations reserve it before checking receipts.
        let begin = match cmd.op.as_str() {
            "workbench.models"
            | "workbench.model"
            | "workbench.impact"
            | "workbench.related"
            | "workbench.experiment"
            | "workbench.experiment_plan"
            | "workbench.experiments"
            | "workbench.run"
            | "workbench.runs"
            | "workbench.watch"
            | "workbench.status"
            | "settings.maps"
            | "settings.map_preview"
            | "settings.map_validate"
            | "settings.map_progress"
            | "settings.map_area"
            | "events.replay" => "BEGIN DEFERRED",
            _ => "BEGIN IMMEDIATE",
        };
        self.conn.execute_batch(begin)?;
        let result = self.dispatch_inner(cmd, stage).and_then(|v| {
            self.conn.execute_batch("COMMIT")?;
            Ok(v)
        });
        if result.is_err() {
            self.conn.execute_batch("ROLLBACK")?;
        }
        if let Some(start) = self.map_start.take()
            && result.is_ok()
        {
            start();
        }
        self.workbench_committed(result.is_ok());
        self.builds_committed(result.is_ok());
        result
    }

    fn dispatch_inner(&mut self, cmd: &Command, stage: &mut Review) -> Result<Value> {
        if cmd.v != 1 {
            return Err(ServiceError::new("invalid_version", "v must be 1"));
        }
        // A transport may dispatch only the operations in its wire contract.
        if cmd.actor != "ui"
            && cmd.op != "service.handshake"
            && (cmd.actor != "cli" || !crate::commands::operation(&cmd.op))
        {
            return Err(ServiceError::new(
                "denied",
                "Unknown Studio client operation",
            ));
        }
        if cmd.op.starts_with("workbench.") && !cmd.args.is_object() {
            return Err(ServiceError::new(
                "invalid_argument",
                "Workbench arguments must be a JSON object",
            ));
        }
        // Reads answer from current state; only writes carry receipts.
        match cmd.op.as_str() {
            "service.handshake" | "project.list" | "artifact.get" | "conversation.current" => {
                return self.run(cmd, stage);
            }
            "problem.list"
            | "problem.get"
            | "problem.targets"
            | "problem.activity"
            | "formulation.list"
            | "formulation.versions" => {
                return self.problem_op(cmd);
            }
            "conversation.list" => return self.conversation_list(),
            "artifact.list" => return self.artifact_list(cmd),
            "workbench.experiments" => return self.experiment_list(cmd),
            "project.context" => {
                let project = cmd.project.as_ref().map(|p| p.as_str());
                return self
                    .conn
                    .query_row(
                        "SELECT p.data_dir, (SELECT id FROM revisions WHERE project_id=p.id
                     ORDER BY rowid DESC LIMIT 1) FROM projects p WHERE p.id=?1",
                        [project],
                        |row| {
                            Ok(serde_json::json!({
                                "ok": true, "folder": row.get::<_, String>(0)?,
                                "revision": row.get::<_, Option<String>>(1)?
                            }))
                        },
                    )
                    .optional()?
                    .ok_or_else(|| ServiceError::new("not_found", "Unknown Studio project"));
            }
            "check.current" | "formulation.source" | "formulation.current" => {
                return self.investigate(cmd, stage);
            }
            "settings.get"
            | "settings.map_style"
            | "settings.maps"
            | "settings.map_preview"
            | "settings.map_validate"
            | "settings.map_area"
            | "settings.map_progress" => {
                return self.preferences_op(&cmd.op, &cmd.args);
            }
            "events.replay" => return self.replay(cmd),
            // Workbench reads answer current state: a retried run listing
            // must show the solve that started in between.
            "workbench.status"
            | "workbench.watch"
            | "workbench.models"
            | "workbench.model"
            | "workbench.run"
            | "workbench.runs"
            | "workbench.explain"
            | "workbench.compare"
            | "workbench.trends"
            | "workbench.experiment"
            | "workbench.experiment_plan"
            | "workbench.roads"
            | "workbench.datasets"
            | "workbench.impact"
            | "workbench.related"
            | "workbench.compatible"
            | "workbench.drafts"
            | "workbench.dataset"
            | "workbench.dataset_check"
            | "workbench.model_build"
            | "workbench.model_preview"
            | "workbench.variant_source"
            | "workbench.variant_review"
            | "workbench.variant_drafts"
            | "workbench.optimizer_preview"
            | "workbench.dataset_table"
            | "workbench.settings"
            | "workbench.view"
            | "workbench.move_preview"
            | "workbench.changes"
            | "workbench.edits"
            | "workbench.fill" => {
                return self.workbench(cmd);
            }
            _ => {}
        }
        // Idempotency first: same key and body returns the original receipt.
        let project_key = cmd
            .project
            .as_ref()
            .map(ProjectId::as_str)
            .unwrap_or_default();
        // Actor probes use the existing primary key. Historical databases
        // may have two effects: preserve each original caller's own receipt.
        let existing: Option<(String, String, String, bool)> = self
            .conn
            .query_row(
                "SELECT actor, body_hash, response, report_ref FROM receipts
                 WHERE project_id = ?1 AND actor IN ('ui','cli','mcp:hermes') AND key = ?2
                 ORDER BY actor = ?3 DESC LIMIT 1",
                rusqlite::params![project_key, cmd.id, cmd.actor],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        if let Some((actor, stored_hash, response, reference)) = existing {
            // Legacy hashes include the actor. Compare under the identity
            // recorded at commit, without rewriting the audit trail.
            let mut original = cmd.clone();
            original.actor = actor;
            if stored_hash == body_hash(&original) {
                return crate::receipts::decode(&self.artifacts, &response, reference);
            }
            return Err(ServiceError::new(
                "conflict",
                "same idempotency key with a different body",
            ));
        }

        // The write transaction owns every revision appended since this watermark,
        // including branches created indirectly by an operation.
        let watermark: i64 = self.conn.query_row(
            "SELECT coalesce(max(rowid),0) FROM dataset_revision",
            [],
            |r| r.get(0),
        )?;
        let response = self.run(cmd, stage)?;
        self.associate_output(cmd, &response)?;
        self.conn.execute("INSERT INTO revision_request SELECT id,?1,?2,?3,?4,?5 FROM dataset_revision WHERE rowid>?6",
            rusqlite::params![cmd.id,cmd.op,now(),cmd.args["problem"].as_str(),cmd.args["problem_revision"].as_i64(),watermark])?;
        if matches!(stage, Review::Pending { .. }) {
            // No effect yet: never persist an admission as a completed review.
            return Ok(response);
        }
        let (stored, reference) = crate::receipts::encode(&self.artifacts, &cmd.op, &response);
        self.conn
            .execute(
                "INSERT INTO receipts (project_id, actor, key, body_hash, response, created_at, report_ref)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                rusqlite::params![
                    project_key,
                    cmd.actor,
                    cmd.id,
                    body_hash(cmd),
                    stored,
                    now(),
                    reference
                ],
            )
            .map_err(|e| ServiceError::new("storage", e.to_string()))?;
        Ok(response)
    }

    fn run(&mut self, cmd: &Command, stage: &mut Review) -> Result<Value> {
        match cmd.op.as_str() {
            "service.handshake" => Ok(serde_json::json!({
                "ok": true,
                "service": "solverforge-studio",
                "schema_version": store::SCHEMA_VERSION,
                "build": crate::server::BUILD,
            })),
            "problem.create" | "problem.update" | "problem.delete" | "problem.link"
            | "problem.unlink" | "problem.file" | "problem.prefer" | "formulation.link" => {
                self.problem_op(cmd)
            }
            "project.create" => self.project_create(cmd),
            "directory.select" | "project.open_folder" => self.open_folder(cmd),
            "project.open" => self.record_snapshot(&cmd.args),
            "project.list" => {
                let mut reply = self.project_list()?;
                if cmd.actor == "ui"
                    && let Some(path) = self
                        .conn
                        .query_row(
                            "SELECT value FROM meta WHERE key='comparison_archive'",
                            [],
                            |row| row.get::<_, String>(0),
                        )
                        .optional()?
                {
                    reply["comparison_archive"] = Value::String(path);
                }
                Ok(reply)
            }
            "project.rename" => {
                let id = cmd.args["id"]
                    .as_str()
                    .ok_or_else(|| ServiceError::new("invalid_argument", "Project required"))?;
                let name = cmd.args["name"].as_str().unwrap_or_default().trim();
                if name.is_empty() || name.chars().any(char::is_control) {
                    return Err(ServiceError::new(
                        "invalid_argument",
                        "Enter a project name",
                    ));
                }
                if self
                    .conn
                    .execute("UPDATE projects SET name=?1 WHERE id=?2", [name, id])?
                    == 0
                {
                    return Err(ServiceError::new("not_found", "Unknown project"));
                }
                Ok(serde_json::json!({"ok": true, "id": id, "name": name}))
            }
            op if op.starts_with("workbench.") => self.workbench(cmd),
            op if op.starts_with("settings.") => self.preferences_op(op, &cmd.args),
            "formulation.review"
            | "formulation.save_candidate"
            | "formulation.capture"
            | "formulation.replay"
            | "formulation.compare"
            | "check.inspect"
            | "check.import"
            | "check.preview"
            | "check.apply"
            | "check.discard"
            | "check.focus"
            | "check.capture" => self.investigate(cmd, stage),
            "revision.commit" => self.revision_commit(cmd),
            "artifact.put" => self.artifact_put(cmd),
            "artifact.get" => self.artifact_get(cmd),
            "conversation.current" => self.conversation_current(cmd),
            "conversation.reserve" => self.conversation_reserve(cmd),
            "conversation.bind" => self.conversation_bind(cmd),
            "conversation.title" => self.conversation_title(cmd),
            "conversation.model" => self.conversation_model(cmd),
            _ => Err(ServiceError::new(
                "unknown_op",
                format!("unknown op {}", cmd.op),
            )),
        }
    }

    fn conversation_owner<'a>(
        &self,
        cmd: &'a Command,
    ) -> Result<(Option<&'a str>, &'a str, &'static str)> {
        let project = cmd.project.as_ref().map(ProjectId::as_str);
        if let Some(id) = project
            && !self.conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM projects WHERE id=?1)",
                [id],
                |r| r.get::<_, bool>(0),
            )?
        {
            return Err(ServiceError::new("not_found", "Unknown project"));
        }
        let gateway = cmd.args["gateway_profile"]
            .as_str()
            .filter(|g| !g.is_empty())
            .ok_or_else(|| ServiceError::new("invalid_argument", "gateway_profile required"))?;
        let harness = match cmd.args.get("harness") {
            None => "hermes",
            Some(v) if v == "hermes" => "hermes",
            Some(v) if v == "pi" && gateway == "local" => "pi",
            _ => {
                return Err(ServiceError::new(
                    "invalid_argument",
                    "Unknown session owner",
                ));
            }
        };
        Ok((project, gateway, harness))
    }

    /// Only Studio-created bindings, never the gateway's other conversations.
    fn conversation_list(&self) -> Result<Value> {
        let mut query = self.conn.prepare(
            "SELECT c.request_id,c.session_id,c.gateway_profile,c.project_id,p.name,p.data_dir,c.created_at,c.title,c.harness,c.model, (SELECT json_group_array(problem) FROM problem_session WHERE target=c.request_id)
             FROM conversations c LEFT JOIN projects p ON p.id=c.project_id
             WHERE c.session_id IS NOT NULL
             ORDER BY CAST(c.created_at AS INTEGER) DESC,c.rowid DESC",
        )?;
        let rows = query.query_map([], |r| {
            let profile = r.get::<_, String>(2)?;
            let address = match profile.split_once("://") {
                None => Some(""),
                Some(("https" | "http", rest)) => {
                    rest.split_once('/').and_then(|(authority, identity)| {
                        (!authority.is_empty()
                            && !authority.contains(['@', '?', '#'])
                            && !identity.is_empty())
                        .then(|| &profile[..profile.len() - identity.len() - 1])
                    })
                }
                Some(_) => None,
            };
            Ok(serde_json::json!({
                "problems":serde_json::from_str::<Value>(&r.get::<_,String>(10)?).unwrap_or_default(),
                "request_id":r.get::<_,String>(0)?, "session_id":r.get::<_,String>(1)?,
                "harness":r.get::<_,String>(8)?,"model":r.get::<_,Option<String>>(9)?,"profile":profile, "address":address, "project":r.get::<_,Option<String>>(3)?,
                "name":r.get::<_,Option<String>>(4)?, "path":r.get::<_,Option<String>>(5)?,
                "created_at":r.get::<_,String>(6)?, "title":r.get::<_,Option<String>>(7)?
            }))
        })?;
        let sessions = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(serde_json::json!({"ok":true,"sessions":sessions}))
    }

    fn conversation_model(&mut self, cmd: &Command) -> Result<Value> {
        let (project, profile, harness) = self.conversation_owner(cmd)?;
        let Some(model) = cmd.args["model"].as_str().filter(|s| !s.is_empty()) else {
            return Err(ServiceError::new("invalid_argument", "model required"));
        };
        if self.conn.execute("UPDATE conversations SET model=?1 WHERE request_id=?2 AND project_id IS ?3 AND gateway_profile=?4 AND harness=?5 AND session_id=?6", rusqlite::params![model,cmd.args["request_id"].as_str(),project,profile,harness,cmd.args["session_id"].as_str()])?!=1 {return Err(ServiceError::new("not_found","Unknown conversation"));}
        Ok(serde_json::json!({"ok":true}))
    }

    /// Records the title reported by the owner.
    fn conversation_title(&mut self, cmd: &Command) -> Result<Value> {
        let (project, gateway, harness) = self.conversation_owner(cmd)?;
        let (Some(request_id), Some(title)) =
            (cmd.args["request_id"].as_str(), cmd.args["title"].as_str())
        else {
            return Err(ServiceError::new(
                "invalid_argument",
                "request_id and title required",
            ));
        };
        let changed = self.conn.execute(
            "UPDATE conversations SET title=?1, updated_at=?2
             WHERE request_id=?3 AND project_id IS ?4 AND gateway_profile=?5 AND harness=?6",
            rusqlite::params![title, now(), request_id, project, gateway, harness],
        )?;
        if changed != 1 {
            return Err(ServiceError::new("not_found", "Unknown conversation"));
        }
        Ok(serde_json::json!({"ok":true}))
    }

    /// The project's latest conversation on one gateway profile, if any.
    fn conversation_current(&self, cmd: &Command) -> Result<Value> {
        let (project, gateway, harness) = self.conversation_owner(cmd)?;
        let request = cmd.args["request_id"].as_str();
        let row=self.conn.query_row(
            "SELECT request_id, session_id FROM conversations
             WHERE project_id IS ?1 AND gateway_profile=?2 AND (?3 IS NULL OR request_id=?3) AND harness=?4
             ORDER BY CAST(created_at AS INTEGER) DESC,rowid DESC LIMIT 1",
            rusqlite::params![project,gateway,request,harness],
            |r|Ok(serde_json::json!({"request_id":r.get::<_,String>(0)?,"session_id":r.get::<_,Option<String>>(1)?})),
        ).optional()?;
        if request.is_some() && row.is_none() {
            return Err(ServiceError::new(
                "not_found",
                "Session not found on this gateway profile and project",
            ));
        }
        Ok(serde_json::json!({"ok":true,"conversation":row}))
    }

    /// Reserve the create request id for a new conversation. Idempotent by
    /// the command key: a retried reserve returns the same id.
    fn conversation_reserve(&mut self, cmd: &Command) -> Result<Value> {
        let (project, gateway, harness) = self.conversation_owner(cmd)?;
        if cmd.args.as_object().is_some_and(|args| {
            args.keys()
                .any(|k| !matches!(k.as_str(), "gateway_profile" | "harness"))
        }) {
            return Err(ServiceError::new(
                "invalid_argument",
                "Only a harness and profile are accepted; the project determines the session folder",
            ));
        }
        let request_id = format!("studio-{}", studio_project::RequestId::generate());
        self.conn.execute(
            "INSERT INTO conversations (request_id, project_id, gateway_profile, created_at, updated_at, harness)
             VALUES (?1, ?2, ?3, ?4, ?4, ?5)",
            rusqlite::params![request_id, project, gateway, now(),harness],
        )?;
        Ok(
            serde_json::json!({"ok": true, "conversation": {"request_id": request_id, "session_id": null}}),
        )
    }

    /// Record the session the gateway created for a reserved request id.
    fn conversation_bind(&mut self, cmd: &Command) -> Result<Value> {
        let (project, gateway, harness) = self.conversation_owner(cmd)?;
        let request_id = cmd.args["request_id"]
            .as_str()
            .ok_or_else(|| ServiceError::new("invalid_argument", "request_id required"))?;
        let session_id = cmd.args["session_id"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| ServiceError::new("invalid_argument", "session_id required"))?;
        let bound: Option<Option<String>> = self
            .conn
            .query_row(
                "SELECT session_id FROM conversations
                 WHERE request_id = ?1 AND project_id IS ?2 AND gateway_profile = ?3 AND harness = ?4",
                rusqlite::params![request_id, project, gateway,harness],
                |r| r.get(0),
            )
            .optional()?;
        match bound {
            None => Err(ServiceError::new("not_found", "Unknown conversation")),
            Some(Some(existing)) if existing != session_id => Err(ServiceError::new(
                "conflict",
                "This conversation is already bound to another session",
            )),
            _ => {
                self.conn.execute(
                    "UPDATE conversations SET session_id = ?1, updated_at = ?2 WHERE request_id = ?3",
                    rusqlite::params![session_id, now(), request_id],
                )?;
                Ok(
                    serde_json::json!({"ok": true, "conversation": {"request_id": request_id, "session_id": session_id}}),
                )
            }
        }
    }

    fn replay(&self, cmd: &Command) -> Result<Value> {
        let project = cmd
            .project
            .as_ref()
            .ok_or_else(|| ServiceError::new("missing_project", "Select a project"))?;
        let job = cmd.args["job"]
            .as_str()
            .ok_or_else(|| ServiceError::new("invalid_argument", "job required"))?;
        let cursor = cmd.args["cursor"]
            .as_u64()
            .filter(|n| *n <= i64::MAX as u64)
            .ok_or_else(|| ServiceError::new("invalid_argument", "Invalid cursor"))?;
        let attempt = cmd.args["attempt"]
            .as_i64()
            .filter(|n| *n > 0)
            .ok_or_else(|| ServiceError::new("invalid_argument", "Invalid attempt"))?;
        let last:Option<i64>=self.conn.query_row("SELECT MAX(sequence) FROM events JOIN jobs ON jobs.id=events.job_id WHERE project_id=?1 AND job_id=?2 AND events.attempt=?3",rusqlite::params![project.as_str(),job,attempt],|r|r.get(0))?;
        let last = last.ok_or_else(|| {
            ServiceError::new("not_found", "No events for this project and attempt")
        })?;
        let events = crate::journal::Journal::new(&self.conn)
            .read_since(job, attempt, cursor as usize)
            .map_err(|e| ServiceError::new("storage", e.to_string()))?;
        if cursor + events.len() as u64 != last as u64 {
            return Err(ServiceError::new("event_gap", "Reload the job snapshot"));
        }
        Ok(serde_json::json!({"ok":true,"cursor":last,"events":events}))
    }

    fn open_folder(&mut self, cmd: &Command) -> Result<Value> {
        use std::path::{Component, Path};
        let path = cmd.args["path"]
            .as_str()
            .map(Path::new)
            .filter(|p| p.is_absolute() && !p.components().any(|c| c == Component::ParentDir))
            .ok_or_else(|| {
                ServiceError::new(
                    "invalid_path",
                    "Use an absolute folder without parent traversal",
                )
            })?;
        let folder = path
            .canonicalize()
            .map_err(|_| ServiceError::new("invalid_path", "Choose an existing folder"))?;
        if !folder.is_dir() {
            return Err(ServiceError::new(
                "invalid_path",
                "Choose an existing folder",
            ));
        }
        let data = self
            .conn
            .path()
            .map(Path::new)
            .and_then(Path::parent)
            .and_then(|p| p.canonicalize().ok());
        // Studio-created projects live inside the application's own data directory.
        if let Some(relative) = data
            .as_ref()
            .and_then(|root| folder.strip_prefix(root.join("projects")).ok())
            .filter(|relative| !relative.as_os_str().is_empty())
        {
            crate::workbench::guards::check_path(relative, None)?;
        } else {
            crate::workbench::guards::check_path(&folder, data.as_deref())?;
        }
        if cmd.op == "directory.select" {
            let path = folder
                .to_str()
                .ok_or_else(|| ServiceError::new("invalid_path", "Expected a UTF-8 directory"))?;
            let (id, name) = self.directory_identity(path)?;
            return Ok(serde_json::json!({"ok":true,"id":id,"name":name,"path":path}));
        }
        let snapshot = crate::client::snapshot_folder(&folder)
            .map_err(|e| ServiceError::new("invalid_path", e.to_string()))?;
        let mut receipt = self.record_snapshot(&snapshot)?;
        receipt["formulations"] = snapshot["formulations"].clone();
        Ok(receipt)
    }

    fn directory_identity(&self, path: &str) -> Result<(ProjectId, String)> {
        let name = std::path::Path::new(path)
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| ServiceError::new("invalid_path", "Select a project folder"))?;
        let id = self
            .conn
            .query_row(
                "SELECT id,name FROM projects WHERE data_dir=?1",
                [path],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?;
        let (project, name) = match id {
            Some((id, saved)) => (ProjectId(id), saved),
            None => {
                let id = ProjectId::generate();
                self.conn.execute(
                    "INSERT INTO projects(id,name,data_dir,created_at) VALUES (?1,?2,?3,?4)",
                    rusqlite::params![id.as_str(), name, path, now()],
                )?;
                (id, name.to_owned())
            }
        };
        Ok((project, name))
    }

    fn record_snapshot(&mut self, args: &Value) -> Result<Value> {
        use serde_json::json;
        let path = args["path"]
            .as_str()
            .filter(|p| std::path::Path::new(p).is_absolute())
            .ok_or_else(|| ServiceError::new("invalid_path", "Absolute project folder required"))?;
        let (project, name) = self.directory_identity(path)?;
        let mut files = std::collections::BTreeMap::new();
        for (file, value) in args["files"]
            .as_object()
            .ok_or_else(|| ServiceError::new("invalid_argument", "files object required"))?
        {
            let bytes = value
                .as_str()
                .ok_or_else(|| ServiceError::new("invalid_argument", "UTF-8 input required"))?
                .as_bytes();
            let sha = self
                .artifacts
                .put(bytes)
                .map_err(|e| ServiceError::new("storage", e.to_string()))?;
            self.conn.execute(
                "INSERT OR IGNORE INTO artifacts VALUES (?1,?2,?3)",
                rusqlite::params![sha, bytes.len(), now()],
            )?;
            files.insert(file, sha);
        }
        let manifest = json!(files).to_string();
        let digest = self
            .artifacts
            .put(manifest.as_bytes())
            .map_err(|e| ServiceError::new("storage", e.to_string()))?;
        self.conn.execute(
            "INSERT OR IGNORE INTO artifacts VALUES (?1,?2,?3)",
            rusqlite::params![digest, manifest.len(), now()],
        )?;
        let head = self
            .conn
            .query_row(
                "SELECT id,digest FROM revisions WHERE project_id=?1 ORDER BY rowid DESC LIMIT 1",
                [project.as_str()],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?;
        let revision = match head {
            Some((id, old)) if old == digest => id,
            previous => {
                let parents = previous.map_or_else(|| json!([]), |(p, _)| json!([p]));
                let id = RevisionId::generate();
                self.conn.execute("INSERT INTO revisions(id,project_id,digest,parents,changes,created_at) VALUES (?1,?2,?3,?4,?5,?6)",rusqlite::params![id.as_str(),project.as_str(),digest,parents.to_string(),json!([Change::Formulation]).to_string(),now()])?;
                self.graphs.remove(&project);
                id.0
            }
        };
        let job = format!("snapshot-{revision}");
        let inserted=self.conn.execute("INSERT INTO jobs(id,project_id,kind,status,created_at,updated_at) VALUES (?1,?2,'snapshot','completed',?3,?3) ON CONFLICT(id) DO NOTHING",rusqlite::params![job,project.as_str(),now()])?;
        if inserted == 1 {
            crate::journal::Journal::new(&self.conn)
                .append(&job, 1, "completed", Some(&digest))
                .map_err(|e| ServiceError::new("storage", e.to_string()))?;
        }
        let mapped = investigation::mapped_files(&args["files"])?;
        Ok(
            json!({"ok":true,"job":job,"project":{"id":project,"name":name,"path":path},"revision":{"id":revision,"digest":digest},"files":files.len(),"dispatch_case":!mapped.is_empty(),"mapped_files":mapped}),
        )
    }

    fn project_create(&mut self, cmd: &Command) -> Result<Value> {
        let name = cmd
            .args
            .get("name")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| ServiceError::new("invalid_argument", "name is required"))?;
        let data_dir: PathBuf = cmd
            .args
            .get("data_dir")
            .and_then(Value::as_str)
            .map(PathBuf::from)
            .ok_or_else(|| ServiceError::new("invalid_argument", "data_dir is required"))?;
        std::fs::create_dir_all(&data_dir)
            .map_err(|e| ServiceError::new("invalid_path", e.to_string()))?;
        let project = ProjectId::generate();
        self.conn
            .execute(
                "INSERT INTO projects (id, name, data_dir, created_at) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![project.as_str(), name, data_dir.to_string_lossy(), now()],
            )
            .map_err(|e| ServiceError::new("storage", e.to_string()))?;
        self.graphs
            .insert(project.clone(), RevisionGraph::default());
        Ok(serde_json::json!({
            "ok": true,
            "project": { "id": project.as_str(), "name": name }
        }))
    }

    fn project_list(&self) -> Result<Value> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, data_dir, created_at FROM projects ORDER BY CAST(created_at AS INTEGER) DESC, rowid DESC")
            .map_err(|e| ServiceError::new("storage", e.to_string()))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(serde_json::json!({
                    "id": row.get::<_, String>(0)?,
                    "name": row.get::<_, String>(1)?,
                    "data_dir": row.get::<_, String>(2)?,
                    "created_at": row.get::<_, String>(3)?,
                }))
            })
            .map_err(|e| ServiceError::new("storage", e.to_string()))?;
        let projects: Vec<Value> = rows.filter_map(|r| r.ok()).collect();
        Ok(serde_json::json!({ "ok": true, "projects": projects }))
    }

    fn revision_commit(&mut self, cmd: &Command) -> Result<Value> {
        let project = cmd
            .project
            .clone()
            .ok_or_else(|| ServiceError::new("missing_project", "project is required"))?;
        // Stale writes are rejected against the current head.
        let graph = self.load_graph(&project)?;
        let head = graph.head();
        match (&cmd.expected_revision, head) {
            (Some(expected), Some(actual)) if expected != &actual.id => {
                return Err(ServiceError::new(
                    "stale",
                    format!("expected revision {} but head is {}", expected, actual.id),
                ));
            }
            _ => {}
        }
        let parts: Vec<Part> = cmd
            .args
            .get("parts")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .map(|p| {
                        Part::bytes(
                            p.get("kind").and_then(Value::as_str).unwrap_or("bytes"),
                            p.get("bytes")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .as_bytes()
                                .to_vec(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let changes: Vec<Change> = cmd
            .args
            .get("changes")
            .cloned()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        let created_at = now();
        let revision = match head {
            Some(parent) => Revision::child(parent, &parts, changes, created_at),
            None => Revision::root(&parts, created_at),
        };
        self.conn
            .execute(
                "INSERT INTO revisions (id, project_id, digest, parents, changes, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params![
                    revision.id.as_str(),
                    project.as_str(),
                    revision.digest.as_str(),
                    serde_json::to_string(&revision.parents).unwrap(),
                    serde_json::to_string(&revision.changes).unwrap(),
                    revision.created_at
                ],
            )
            .map_err(|e| ServiceError::new("storage", e.to_string()))?;
        self.graphs.remove(&project);
        Ok(serde_json::json!({
            "ok": true,
            "revision": {
                "id": revision.id.as_str(),
                "digest": revision.digest.as_str(),
                "parents": revision.parents.iter().map(|p| p.as_str()).collect::<Vec<_>>(),
            }
        }))
    }

    /// Store a payload by content; the returned SHA-256 addresses it from
    /// events and revisions (payload_ref). Used by jobs for evidence.
    fn experiment_list(&self, cmd: &Command) -> Result<Value> {
        let mut query = self.conn.prepare(
            "SELECT e.id,e.name,e.model,e.created_at,e.repeats,count(r.id),
                    count(CASE WHEN r.status='completed' THEN 1 END),
                    count(CASE WHEN r.status NOT IN ('queued','solving') THEN 1 END),
                    count(CASE WHEN r.status IN ('completed','incomplete') AND r.score IS NOT NULL AND r.judge_error IS NULL AND (r.judged_score IS NULL OR r.judged_feasible IS NULL) THEN 1 END)
                    ,o.problem,(SELECT name FROM problem_revisions WHERE problem=o.problem ORDER BY revision DESC LIMIT 1)
                    ,json_array_length(e.versions)*(json_array_length(e.datasets)*e.repeats + CASE WHEN e.final_run_at IS NULL THEN 0 ELSE json_array_length(e.held_out_datasets) END)
                    ,json_array_length(e.versions),json_array_length(e.datasets)+json_array_length(e.held_out_datasets)
                    ,count(CASE WHEN r.status='failed' THEN 1 END)
             FROM wb_experiments e LEFT JOIN wb_runs r ON r.experiment=e.id LEFT JOIN experiment_owner o ON o.experiment=e.id
             WHERE (?1 IS NULL OR e.model=?1) AND (?2 IS NULL OR o.problem=?2) AND (NOT ?3 OR o.problem IS NULL) GROUP BY e.rowid
             ORDER BY CAST(e.created_at AS INTEGER) DESC,e.rowid DESC",
        )?;
        let rows=query.query_map(rusqlite::params![cmd.args["model"].as_str(),cmd.args["problem"].as_str(),cmd.args["unfiled"].as_bool().unwrap_or(false)],|r|Ok(serde_json::json!({
            "problem":r.get::<_,Option<String>>(9)?, "problem_name":r.get::<_,Option<String>>(10)?,
            "id":r.get::<_,String>(0)?, "name":r.get::<_,String>(1)?, "model":r.get::<_,String>(2)?,
            "created_at":r.get::<_,String>(3)?, "repeats":r.get::<_,i64>(4)?,
            "runs":r.get::<_,i64>(5)?, "completed":r.get::<_,i64>(6)?,"model_id":r.get::<_,String>(2)?,
            "expected_runs":r.get::<_,i64>(11)?,
            "versions":r.get::<_,i64>(12)?, "inputs":r.get::<_,i64>(13)?, "failed":r.get::<_,i64>(14)?,
            "finished":r.get::<_,i64>(7)?,"done":r.get::<_,i64>(5)?>0 && r.get::<_,i64>(5)?==r.get::<_,i64>(11)? && r.get::<_,i64>(5)?==r.get::<_,i64>(7)? && r.get::<_,i64>(8)?==0
        })))?;
        let experiments = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(serde_json::json!({"ok":true,"experiments":experiments}))
    }

    fn artifact_list(&self, cmd: &Command) -> Result<Value> {
        let mut query = self.conn.prepare(
            "SELECT sha256,size,created_at FROM artifacts WHERE instr(sha256,lower(?1))>0
             ORDER BY CAST(created_at AS INTEGER) DESC,rowid DESC LIMIT 101 OFFSET ?2",
        )?;
        let rows=query.query_map(rusqlite::params![cmd.args["query"].as_str().unwrap_or_default(),cmd.args["offset"].as_u64().unwrap_or_default()],|r|Ok(serde_json::json!({
            "sha256":r.get::<_,String>(0)?, "size":r.get::<_,i64>(1)?, "created_at":r.get::<_,String>(2)?
        })))?;
        let mut artifacts = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        let more = artifacts.len() > 100;
        artifacts.truncate(100);
        Ok(serde_json::json!({"ok":true,"artifacts":artifacts,"more":more}))
    }

    fn artifact_put(&mut self, cmd: &Command) -> Result<Value> {
        let bytes = cmd
            .args
            .get("bytes")
            .and_then(Value::as_str)
            .ok_or_else(|| ServiceError::new("invalid_argument", "bytes is required"))?
            .as_bytes();
        let sha = self
            .artifacts
            .put(bytes)
            .map_err(|e| ServiceError::new("storage", e.to_string()))?;
        self.conn.execute(
            "INSERT OR IGNORE INTO artifacts VALUES (?1,?2,?3)",
            rusqlite::params![sha, bytes.len(), now()],
        )?;
        Ok(serde_json::json!({ "ok": true, "sha256": sha }))
    }

    fn artifact_get(&mut self, cmd: &Command) -> Result<Value> {
        let sha = cmd
            .args
            .get("sha256")
            .and_then(Value::as_str)
            .ok_or_else(|| ServiceError::new("invalid_argument", "sha256 is required"))?;
        let bytes = self
            .artifacts
            .get_verified(sha)
            .map_err(|e| ServiceError::new("storage", e.to_string()))?;
        match bytes {
            Some(bytes) if cmd.args["preview"] == true => {
                const LIMIT: usize = 32 * 1024;
                let size = bytes.len();
                let text = String::from_utf8_lossy(&bytes[..size.min(LIMIT)]);
                let pretty = (size <= LIMIT)
                    .then(|| serde_json::from_str::<Value>(&text).ok())
                    .flatten()
                    .and_then(|value| serde_json::to_string_pretty(&value).ok())
                    .filter(|s| s.len() <= LIMIT);
                Ok(serde_json::json!({
                    "ok": true, "sha256": sha, "size": size, "truncated": size > LIMIT,
                    "preview": pretty.as_deref().unwrap_or(&text),
                }))
            }
            Some(bytes) => Ok(serde_json::json!({
                "ok": true,
                "bytes": String::from_utf8_lossy(&bytes),
            })),
            None => Err(ServiceError::new(
                "not_found",
                "no artifact with that digest",
            )),
        }
    }

    fn load_graph(&mut self, project: &ProjectId) -> Result<&RevisionGraph> {
        if !self.graphs.contains_key(project) {
            let mut graph = RevisionGraph::default();
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT id, digest, parents, changes, created_at FROM revisions
                     WHERE project_id = ?1 ORDER BY rowid",
                )
                .map_err(|e| ServiceError::new("storage", e.to_string()))?;
            let rows = stmt
                .query_map([project.as_str()], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                    ))
                })
                .map_err(|e| ServiceError::new("storage", e.to_string()))?;
            for row in rows.filter_map(|r| r.ok()) {
                let (id, digest, parents, changes, created_at) = row;
                graph.add(Revision {
                    id: RevisionId(id),
                    digest: RevisionDigest(digest),
                    parents: serde_json::from_str(&parents).unwrap_or_default(),
                    changes: serde_json::from_str(&changes).unwrap_or_default(),
                    created_at,
                });
            }
            self.graphs.insert(project.clone(), graph);
        }
        Ok(self.graphs.get(project).unwrap())
    }
}

fn body_hash(cmd: &Command) -> String {
    let mut hasher = Sha256::new();
    hasher.update(serde_json::to_vec(cmd).expect("serialize command"));
    hex(&hasher.finalize())
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub(crate) fn now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}
