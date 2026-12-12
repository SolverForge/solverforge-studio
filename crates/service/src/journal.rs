//! Event journal: durable `(job_id, attempt, sequence, monotonic, kind, payload)`
//! rows with cursor-based replay. Duplicates are ignored on insert, so
//! replays never double-count (PLAN §4).

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use std::time::Instant;

/// Monotonic nanoseconds since the process started: timelines sort by this.
fn monotonic_now() -> i64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_nanos() as i64
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Event {
    pub job_id: String,
    pub attempt: i64,
    pub sequence: i64,
    pub monotonic_ns: i64,
    pub kind: String,
    pub payload_ref: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum JournalError {
    #[error("db: {0}")]
    Db(#[from] rusqlite::Error),
}

pub struct Journal<'a> {
    conn: &'a Connection,
}

impl<'a> Journal<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    /// Append one event; the sequence is assigned per (job, attempt).
    /// Re-appending an identical (job, attempt, sequence) is a no-op.
    pub fn append(
        &self,
        job_id: &str,
        attempt: i64,
        kind: &str,
        payload_ref: Option<&str>,
    ) -> Result<i64, JournalError> {
        let sequence: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(sequence), 0) + 1 FROM events WHERE job_id = ?1 AND attempt = ?2",
            [job_id, &attempt.to_string()],
            |row| row.get(0),
        )?;
        let monotonic_ns = monotonic_now();
        self.conn.execute(
            "INSERT OR IGNORE INTO events (job_id, attempt, sequence, monotonic_ns, kind, payload_ref)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![job_id, attempt, sequence, monotonic_ns, kind, payload_ref],
        )?;
        Ok(sequence)
    }

    /// Replay events after `cursor` events for one job+attempt, in order.
    /// A cursor of `n` skips the first `n` events; duplicates in storage are
    /// impossible (PRIMARY KEY) and re-delivery is safe by idempotence of consumers.
    pub fn read_since(
        &self,
        job_id: &str,
        attempt: i64,
        cursor: usize,
    ) -> Result<Vec<Event>, JournalError> {
        let mut stmt = self.conn.prepare(
            "SELECT job_id, attempt, sequence, monotonic_ns, kind, payload_ref FROM events
             WHERE job_id = ?1 AND attempt = ?2 AND sequence > ?3 ORDER BY sequence",
        )?;
        let rows = stmt.query_map(rusqlite::params![job_id, attempt, cursor as i64], |row| {
            Ok(Event {
                job_id: row.get(0)?,
                attempt: row.get(1)?,
                sequence: row.get(2)?,
                monotonic_ns: row.get(3)?,
                kind: row.get(4)?,
                payload_ref: row.get(5)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store;

    #[test]
    fn append_assigns_sequences_and_replay_respects_cursor() {
        let dir = std::env::temp_dir().join(format!("studio-journal-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let conn = store::open(&dir.join("service.db")).unwrap();
        // The project row exists first: jobs reference it.
        conn.execute(
            "INSERT INTO projects (id, name, data_dir, created_at) VALUES ('p', 'n', 'd', 't')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO jobs (id, project_id, kind, status, created_at, updated_at)
             VALUES ('job-1', 'p', 'solve', 'queued', 't', 't')",
            [],
        )
        .unwrap();
        let journal = Journal::new(&conn);
        let s1 = journal.append("job-1", 1, "queued", None).unwrap();
        let s2 = journal.append("job-1", 1, "running", None).unwrap();
        assert_eq!((s1, s2), (1, 2));

        let all = journal.read_since("job-1", 1, 0).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].kind, "queued");
        let after = journal.read_since("job-1", 1, 1).unwrap();
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].kind, "running");
        std::fs::remove_dir_all(&dir).ok();
    }
}
