//! Each desktop carries its own cursor. Polling one window must never consume
//! another window's updates, or require a receipt for a read.
use crate::dispatch::ServiceError;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Map, Value, json};

/// The cursor's record of the newest finished build.
const FINISHED_BUILDS: &str = "builds:finished";

pub(super) fn poll(conn: &Connection, args: &Value) -> Result<Value, ServiceError> {
    // One SQLite snapshot for the job counters, progress and terminal transitions.
    let mut statement = conn.prepare(
        "SELECT 'run', id, model, status, score,
            (SELECT count(*) FROM wb_run_points p WHERE p.run = r.id), 0
         FROM wb_runs r WHERE status IN ('queued','solving')
            OR (status IN ('completed','incomplete') AND score IS NOT NULL AND judge_config IS NOT NULL AND judged_score IS NULL AND judge_error IS NULL)
         UNION ALL
         SELECT 'build', id, model, status, phase, compiled, total
         FROM wb_builds WHERE status IN ('queued','building')
         ORDER BY 1 DESC, 2",
    )?;
    let mut rows = statement.query([])?;
    let mut cursor = Map::new();
    let mut events = Vec::new();
    let mut queued = 0;
    let mut solving = 0;
    let previous = &args["cursor"];
    while let Some(row) = rows.next()? {
        let kind: String = row.get(0)?;
        let id: String = row.get(1)?;
        let model: String = row.get(2)?;
        let status: String = row.get(3)?;
        let detail: Option<String> = row.get(4)?;
        let count: i64 = row.get(5)?;
        let key = format!("{kind}:{id}");
        let mut job = json!({"kind":kind,"id":id,"model":model,"status":status});
        if kind == "run" {
            if status == "queued" {
                queued += 1;
            } else if status == "solving" {
                solving += 1;
            }
            job["score"] = json!(detail);
            job["points"] = json!(count);
        } else {
            job["phase"] = json!(detail);
            job["compiled"] = json!(count);
            job["total"] = json!(row.get::<_, i64>(6)?);
        }
        if previous[&key] != job {
            events.push(job.clone());
        }
        cursor.insert(key, job);
    }
    let busy = !cursor.is_empty();
    if let Some(old) = previous.as_object() {
        for (key, job) in old {
            if !cursor.contains_key(key) && key != FINISHED_BUILDS {
                events.push(
                    json!({"kind":job["kind"],"id":job["id"],"model":job["model"],"finished":true}),
                );
            }
        }
    }
    // A build can start and finish between two polls (an incremental
    // rebuild takes a second), so no poll ever sees it running. The count of
    // finished builds still moves; report the newest one finished.
    let finished: Option<(String, String, i64)> = conn
        .query_row(
            "SELECT id, model, (SELECT count(*) FROM wb_builds WHERE status IN ('done','failed'))
             FROM wb_builds WHERE status IN ('done','failed')
             ORDER BY finished_at DESC, rowid DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    if let Some((id, model, count)) = finished {
        let marker = json!({"id": id, "model": model, "count": count});
        let reported = events
            .iter()
            .any(|e| e["kind"] == "build" && e["finished"] == true && e["id"] == marker["id"]);
        if previous
            .get(FINISHED_BUILDS)
            .is_some_and(|seen| seen != &marker)
            && !reported
        {
            events.push(json!({"kind":"build","id":id,"model":model,"finished":true}));
        }
        cursor.insert(FINISHED_BUILDS.into(), marker);
    }
    // Apply run transitions before build transitions, including completions.
    events.sort_by_key(|event| event["kind"] == "build");
    Ok(
        json!({"ok":true,"status":{"queued":queued,"solving":solving},
        "busy":busy,"cursor":cursor,"events":events}),
    )
}
