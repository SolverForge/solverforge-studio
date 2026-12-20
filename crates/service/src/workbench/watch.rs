//! Each desktop carries its own cursor. Polling one window must never consume
//! another window's updates, or require a receipt for a read.
use crate::dispatch::ServiceError;
use rusqlite::Connection;
use serde_json::{Map, Value, json};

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
    if let Some(old) = previous.as_object() {
        for (key, job) in old {
            if !cursor.contains_key(key) {
                events.push(
                    json!({"kind":job["kind"],"id":job["id"],"model":job["model"],"finished":true}),
                );
            }
        }
    }
    // Apply run transitions before build transitions, including completions.
    events.sort_by_key(|event| event["kind"] == "build");
    Ok(
        json!({"ok":true,"status":{"queued":queued,"solving":solving},
        "busy":!cursor.is_empty(),"cursor":cursor,"events":events}),
    )
}
