//! Command dispatch: one authority for every operation. The same handler
//! serves a button and an agent; effects persist identically (PLAN §4).

use crate::{artifact::ArtifactStore, store};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use studio_project::id::{ProjectId, RevisionId};
use studio_project::revision::{Change, Part, Revision, RevisionDigest, RevisionGraph};

#[derive(Debug, thiserror::Error)]
#[error("{code}: {message}")]
pub struct ServiceError {
    pub code: &'static str,
    pub message: String,
}

impl ServiceError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn to_json(&self) -> Value {
        serde_json::json!({ "ok": false, "code": self.code, "error": self.message })
    }
}

type Result<T> = std::result::Result<T, ServiceError>;

/// The command envelope. `expected_revision` rejects stale writes; the
/// idempotency key is scoped to project and actor (PLAN §4).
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
    /// Caller identity; UI and agent flows must not share receipts.
    #[serde(default = "default_actor")]
    pub actor: String,
}

fn default_actor() -> String {
    "ui".into()
}

/// The service: owns the database, artifacts and in-memory revision graphs.
pub struct Service {
    conn: Connection,
    artifacts: ArtifactStore,
    graphs: std::collections::HashMap<ProjectId, RevisionGraph>,
}

impl Service {
    /// Open a service rooted at `data_dir` (service.db + artifacts/ inside).
    pub fn open(data_dir: &std::path::Path) -> Result<Self> {
        let conn = store::open(&data_dir.join("service.db"))
            .map_err(|e| ServiceError::new("storage", e.to_string()))?;
        let artifacts = ArtifactStore::open(data_dir.join("artifacts"))
            .map_err(|e| ServiceError::new("storage", e.to_string()))?;
        Ok(Self {
            conn,
            artifacts,
            graphs: std::collections::HashMap::new(),
        })
    }

    /// Dispatch one command and produce the JSON receipt. Idempotent per
    /// (project, actor, key); a different body under the same key conflicts.
    pub fn dispatch(&mut self, cmd: &Command) -> Value {
        let receipt = self.dispatch_inner(cmd);
        match receipt {
            Ok(value) => value,
            Err(err) => err.to_json(),
        }
    }

    fn dispatch_inner(&mut self, cmd: &Command) -> Result<Value> {
        if cmd.v != 1 {
            return Err(ServiceError::new("invalid_version", "v must be 1"));
        }
        // Idempotency first: same key and body returns the original receipt.
        let body_hash = body_hash(cmd);
        let project_key = cmd
            .project
            .clone()
            .map(|p| p.to_string())
            .unwrap_or_default();
        let existing: Option<(String, String)> = self
            .conn
            .query_row(
                "SELECT body_hash, response FROM receipts WHERE project_id = ?1 AND actor = ?2 AND key = ?3",
                rusqlite::params![project_key, cmd.actor, cmd.id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .ok();
        if let Some((stored_hash, response)) = existing {
            if stored_hash == body_hash {
                return serde_json::from_str(&response)
                    .map_err(|e| ServiceError::new("storage", e.to_string()));
            }
            return Err(ServiceError::new(
                "conflict",
                "same idempotency key with a different body",
            ));
        }

        let response = self.run(cmd)?;
        self.conn
            .execute(
                "INSERT INTO receipts (project_id, actor, key, body_hash, response, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params![
                    project_key,
                    cmd.actor,
                    cmd.id,
                    body_hash,
                    response.to_string(),
                    now()
                ],
            )
            .map_err(|e| ServiceError::new("storage", e.to_string()))?;
        Ok(response)
    }

    fn run(&mut self, cmd: &Command) -> Result<Value> {
        match cmd.op.as_str() {
            "service.handshake" => Ok(serde_json::json!({
                "ok": true,
                "service": "solverforge-studio",
                "schema_version": store::SCHEMA_VERSION,
            })),
            "project.create" => self.project_create(cmd),
            "project.list" => self.project_list(),
            "revision.commit" => self.revision_commit(cmd),
            "artifact.put" => self.artifact_put(cmd),
            "artifact.get" => self.artifact_get(cmd),
            _ => Err(ServiceError::new(
                "unknown_op",
                format!("unknown op {}", cmd.op),
            )),
        }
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
            .prepare("SELECT id, name, data_dir, created_at FROM projects ORDER BY created_at")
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
        self.graphs.get_mut(&project).unwrap().add(revision.clone());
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
                     WHERE project_id = ?1 ORDER BY created_at, id",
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

fn now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}
