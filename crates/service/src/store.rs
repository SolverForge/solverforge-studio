//! SQLite store with schema versions and foreign keys.

/// Current schema version of the service database.
pub const SCHEMA_VERSION: u32 = 1;

pub fn migrations() -> &'static [&'static str] {
    &[
        // v1: projects, revisions, jobs, events, idempotency receipts, artifacts.
        "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE projects (
             id TEXT PRIMARY KEY,
             name TEXT NOT NULL,
             data_dir TEXT NOT NULL,
             created_at TEXT NOT NULL
         );
         CREATE TABLE revisions (
             id TEXT PRIMARY KEY,
             project_id TEXT NOT NULL REFERENCES projects(id),
             digest TEXT NOT NULL,
             parents TEXT NOT NULL DEFAULT '[]',
             changes TEXT NOT NULL DEFAULT '[]',
             created_at TEXT NOT NULL
         );
         CREATE INDEX revisions_project ON revisions(project_id);
         CREATE TABLE jobs (
             id TEXT PRIMARY KEY,
             project_id TEXT NOT NULL REFERENCES projects(id),
             kind TEXT NOT NULL,
             status TEXT NOT NULL,
             attempt INTEGER NOT NULL DEFAULT 1,
             created_at TEXT NOT NULL,
             updated_at TEXT NOT NULL
         );
         CREATE TABLE events (
             job_id TEXT NOT NULL REFERENCES jobs(id),
             attempt INTEGER NOT NULL,
             sequence INTEGER NOT NULL,
             monotonic_ns INTEGER NOT NULL,
             kind TEXT NOT NULL,
             payload_ref TEXT,
             PRIMARY KEY (job_id, attempt, sequence)
         );
         CREATE TABLE receipts (
             project_id TEXT NOT NULL,
             actor TEXT NOT NULL,
             key TEXT NOT NULL,
             body_hash TEXT NOT NULL,
             response TEXT NOT NULL,
             created_at TEXT NOT NULL,
             PRIMARY KEY (project_id, actor, key)
         );
         CREATE TABLE artifacts (
             sha256 TEXT PRIMARY KEY,
             size INTEGER NOT NULL,
             created_at TEXT NOT NULL
         );",
    ]
}
