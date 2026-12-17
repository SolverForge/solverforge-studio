//! Ordinals address the immutable, rotated open matrix. Only independent
//! verdicts count as checked; a crash between solving and judging stays visible.
use super::TrialBudget;
use rusqlite::{Connection, OpenFlags, params};
use serde_json::{Value, json};
use std::{io, path::Path, time::Duration};

fn mismatch() -> io::Error {
    io::Error::other("Trial journal does not match the frozen study")
}

impl TrialBudget {
    pub(crate) fn record_master(&self, ordinal: usize, master: &Value) -> io::Result<()> {
        let changed = self.journal.db.execute(
            "UPDATE attempts SET receipt=json_set(receipt,'$.master',json(?2)) WHERE ordinal=?1 AND json_type(receipt,'$.master') IS NULL AND json_extract(receipt,'$.state')='unjudged'",
            params![ordinal,master.to_string()]).map_err(io::Error::other)?;
        if changed != 1 {
            return Err(mismatch());
        }
        Ok(())
    }

    pub(crate) fn bind(&self, review: &str, ordinal: usize) -> io::Result<()> {
        let db = &self.journal.db;
        db.execute_batch("CREATE TABLE IF NOT EXISTS study(id INTEGER PRIMARY KEY CHECK(id=1), review TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS verdict(ordinal INTEGER PRIMARY KEY, cost INTEGER);").map_err(io::Error::other)?;
        db.execute(
            "INSERT OR IGNORE INTO study SELECT 1,?1 WHERE NOT EXISTS(SELECT 1 FROM attempts)",
            [review],
        )
        .map_err(io::Error::other)?;
        let (key, next): (String, usize) = db
            .query_row(
                "SELECT review, (SELECT count(*)+1 FROM attempts) FROM study WHERE id=1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(io::Error::other)?;
        if key != review || next != ordinal {
            return Err(mismatch());
        }
        Ok(())
    }

    pub(crate) fn judged(&self, ordinal: usize, cost: Option<i64>) -> io::Result<()> {
        let changed=self.journal.db.execute("INSERT INTO verdict SELECT ordinal,?2 FROM attempts WHERE ordinal=?1 AND json_extract(receipt,'$.state')='unjudged'",params![ordinal,cost]).map_err(io::Error::other)?;
        if changed != 1 {
            return Err(mismatch());
        }
        Ok(())
    }

    pub(crate) fn coverage(path: &Path, review: &str, study: &Value) -> io::Result<(Value, Value)> {
        let matrix = study["matrix"].as_array().ok_or_else(mismatch)?;
        let mut rows = Vec::new();
        let mut checked = 0;
        let mut measured = 0u64;
        let mut judge_cpu = 0;
        let mut staging_cpu = 0;
        let mut pending_stage = false;
        let mut pending_check = false;
        let mut failed_check = false;
        let mut missing = 0;
        let mut closed = false;
        let mut exhausted = None;
        let mut remaining = Value::Null;
        if path.try_exists()? {
            let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(io::Error::other)?;
            let key: String = db
                .query_row("SELECT review FROM study WHERE id=1", [], |r| r.get(0))
                .map_err(io::Error::other)?;
            if key != review {
                return Err(mismatch());
            }
            let mut query=db.prepare("SELECT a.ordinal,a.seed,json_extract(receipt,'$.state'),json_extract(receipt,'$.elapsed_us'),json_extract(receipt,'$.cpu_us'),v.ordinal,v.cost,json_extract(receipt,'$.closed') FROM attempts a LEFT JOIN verdict v USING(ordinal) ORDER BY a.ordinal").map_err(io::Error::other)?;
            let mut results = query.query([]).map_err(io::Error::other)?;
            while let Some(row) = results.next().map_err(io::Error::other)? {
                let ordinal: usize = row.get(0).map_err(io::Error::other)?;
                let seed: u32 = row.get(1).map_err(io::Error::other)?;
                let expected = matrix.get(rows.len()).ok_or_else(mismatch)?;
                if ordinal != rows.len() + 1 || expected["seed"] != seed {
                    return Err(mismatch());
                }
                let state: Option<String> = row.get(2).map_err(io::Error::other)?;
                let elapsed: Option<u64> = row.get(3).map_err(io::Error::other)?;
                let cpu: Option<u64> = row.get(4).map_err(io::Error::other)?;
                let verdict: Option<usize> = row.get(5).map_err(io::Error::other)?;
                let cost: Option<i64> = row.get(6).map_err(io::Error::other)?;
                closed |= row
                    .get::<_, Option<bool>>(7)
                    .map_err(io::Error::other)?
                    .unwrap_or(false);
                let status = match (state.as_deref(), verdict, cost) {
                    (Some("unjudged"), Some(_), Some(_)) => {
                        checked += 1;
                        "valid"
                    }
                    (Some("unjudged"), Some(_), None) => "rejected",
                    (Some(s), None, None) => s,
                    (None, None, None) => "reserved",
                    _ => return Err(mismatch()),
                };
                if let Some(us) = cpu {
                    measured = measured.checked_add(us).ok_or_else(mismatch)?;
                } else {
                    missing += 1;
                }
                rows.push(json!({"ordinal":ordinal,"state":status,"elapsed_us":elapsed,"cpu_us":cpu,"cost":cost}));
            }
            if study["contract"]["hybrid"] == true {
                let mut phases = db.prepare("SELECT ordinal,phase,sum(elapsed_us),sum(cpu_us) FROM (SELECT * FROM staging UNION ALL SELECT id,ordinal,phase,cpu_us,elapsed_us FROM checks) GROUP BY ordinal,phase").map_err(io::Error::other)?;
                let mut results = phases.query([]).map_err(io::Error::other)?;
                while let Some(phase) = results.next().map_err(io::Error::other)? {
                    let ordinal: usize = phase.get(0).map_err(io::Error::other)?;
                    if let Some(row) = rows.get_mut(ordinal.checked_sub(1).ok_or_else(mismatch)?) {
                        let name: String = phase.get(1).map_err(io::Error::other)?;
                        row["phases"][name] = json!({"elapsed_us":phase.get::<_,Option<u64>>(2).map_err(io::Error::other)?,"cpu_us":phase.get::<_,Option<u64>>(3).map_err(io::Error::other)?});
                    }
                }
                let mut generation = std::collections::BTreeMap::new();
                for (slot, row) in matrix.iter().zip(&mut rows) {
                    if row["state"] != "valid" {
                        continue;
                    }
                    let elapsed = row["phases"]
                        .as_object()
                        .ok_or_else(mismatch)?
                        .values()
                        .try_fold(
                            row["elapsed_us"].as_u64().ok_or_else(mismatch)?,
                            |t, phase| {
                                t.checked_add(phase["elapsed_us"].as_u64().ok_or_else(mismatch)?)
                                    .ok_or_else(mismatch)
                            },
                        )?;
                    let case = slot["case"].as_str().ok_or_else(mismatch)?;
                    let total = generation.entry(case).or_insert(0_u64);
                    if slot["pool_start"] == true {
                        row["generation_us"] = json!(*total);
                        row["branch_us"] = json!(total.checked_add(elapsed).ok_or_else(mismatch)?);
                    } else {
                        *total = total.checked_add(elapsed).ok_or_else(mismatch)?;
                        row["branch_us"] = json!(elapsed);
                    }
                }
            }
            (judge_cpu, pending_check, failed_check) = super::checker::usage(&db)?;
            (staging_cpu, pending_stage) = super::staging::usage(&db)?;
            closed |= pending_stage || pending_check || failed_check;
            // A successful last receipt can still leave too little for the next
            // watchdog. Reconstruct the same admission decision after restart.
            if !closed && missing == 0 {
                let (limits, used): (String, u64) = db.query_row(
                    "SELECT limits, (SELECT coalesce(sum(json_extract(receipt,'$.output_bytes')),0) FROM attempts) FROM budget WHERE id=1",
                    [], |r| Ok((r.get(0)?, r.get(1)?)),
                ).map_err(io::Error::other)?;
                let limits: Value = serde_json::from_str(&limits)?;
                let cpu: Duration = serde_json::from_value(limits["cpu"].clone())?;
                let available = limits["output"].as_u64().ok_or_else(mismatch)?;
                let disk = super::disk::Disk::for_path(path, available)?;
                let wall = super::journal::Journal::remaining_wall(&db)?;
                let cpu = cpu.saturating_sub(Duration::from_micros(
                    measured
                        .saturating_add(judge_cpu)
                        .saturating_add(staging_cpu),
                ));
                let payload = (available - disk.reserve).saturating_sub(used);
                let trial = serde_json::from_value(limits["trial"].clone())?;
                if rows.len()
                    >= study["trials"]
                        .as_u64()
                        .ok_or_else(mismatch)?
                        .saturating_sub(study["sealed_trials"].as_u64().ok_or_else(mismatch)?)
                        as usize
                {
                    // Wall time keeps ticking after selection. Never hash it into evidence.
                    remaining = json!({"wall_us":wall.as_micros(),"cpu_us":cpu.as_micros(),
                        "payload_bytes":payload,"exhausted":Self::exhausted(wall,cpu,payload,trial)});
                }
                if rows.len() < matrix.len() {
                    exhausted = Self::exhausted(wall, cpu, payload.min(disk.room(&db)?), trial);
                    closed = exhausted.is_some();
                }
            }
        }
        Ok((
            json!({"planned":study["trials"],"sealed":study["sealed_trials"],"remaining_open":matrix.len()-rows.len(),"attempted":rows.len(),"valid":checked,"measured_cpu_us":measured,"judge_cpu_us":judge_cpu,"staging_cpu_us":staging_cpu,"pending_stage":pending_stage,"pending_check":pending_check,"failed_check":failed_check,"missing_cpu":missing,"rows":rows,"closed":closed,"exhausted":exhausted}),
            remaining,
        ))
    }
}
