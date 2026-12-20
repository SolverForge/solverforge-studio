//! Durable experiment admission. A claim is refundable until the worker starts.
use super::*;
use rusqlite::Connection;

pub(super) fn claim(
    conn: &Connection,
    id: &str,
    limits: &mut Allocation,
    seconds: u64,
) -> rusqlite::Result<bool> {
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    let budget = tx
        .query_row(
            "SELECT e.disk_exhausted,e.budget_cpu_s-e.charged_cpu_s-
        (SELECT coalesce(sum(reserved_cpu_s),0) FROM wb_runs WHERE experiment=e.id),
        e.deadline_ms-CAST(unixepoch('subsec')*1000 AS INTEGER),e.memory_mb_per_run
        FROM wb_runs r JOIN wb_experiments e ON r.experiment=e.id
        WHERE r.id=?1 AND r.status='queued' AND e.budget_cpu_s IS NOT NULL",
            [id],
            |r| {
                Ok((
                    r.get::<_, bool>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, u64>(3)?,
                ))
            },
        )
        .optional()?;
    let mut cost = 0;
    let mut memory = 0;
    if let Some((full, left, ms, cap)) = budget {
        cost = seconds.saturating_mul(limits.cores.len() as u64);
        if full || seconds == 0 || cost > left.max(0) as u64 || ms <= 0 {
            let error =
                json!({"code":"budget_spent","message":"Remaining budget cannot cover this run"});
            tx.execute("UPDATE wb_runs SET status='incomplete', termination='budget_spent',error=?1,finished_at=?2 WHERE id=?3 AND status='queued'",params![error.to_string(),now(),id])?;
            tx.commit()?;
            return Ok(false);
        }
        limits.set_deadline(Duration::from_millis(ms as u64));
        memory = limits.cap_memory(cap);
    }
    let claimed=tx.execute("UPDATE wb_runs SET status='solving',reserved_cpu_s=?2,reserved_memory_mb=?3 WHERE id=?1 AND status='queued'",params![id,cost,memory])?;
    tx.commit()?;
    Ok(claimed == 1)
}

pub(super) fn start(conn: &Connection, id: &str) -> rusqlite::Result<bool> {
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    let n=tx.execute("UPDATE wb_runs SET started_at=?1,charged_cpu_s=reserved_cpu_s,reserved_cpu_s=0 WHERE id=?2 AND status='solving' AND started_at IS NULL",params![now(),id])?;
    if n == 1 {
        tx.execute("UPDATE wb_experiments SET charged_cpu_s=charged_cpu_s+(SELECT charged_cpu_s FROM wb_runs WHERE id=?1) WHERE id=(SELECT experiment FROM wb_runs WHERE id=?1)",[id])?;
        tx.execute("UPDATE wb_datasets SET held_out_runs=held_out_runs+1 WHERE id=(SELECT r.dataset FROM wb_runs r JOIN wb_experiments e ON r.experiment=e.id WHERE r.id=?1 AND e.final_run_at IS NOT NULL AND r.dataset IN (SELECT value FROM json_each(e.held_out_datasets)))",[id])?;
    }
    tx.commit()?;
    Ok(n == 1)
}

pub(super) fn attach(conn: &Connection, id: &str, report: &mut Value) -> rusqlite::Result<()> {
    let row=conn.query_row("SELECT e.budget_cpu_s,e.budget_wall_s,e.memory_mb_per_run,e.disk_mb,e.charged_cpu_s,
        coalesce(sum(r.reserved_cpu_s),0),coalesce(sum(r.reserved_memory_mb),0),coalesce(max(r.termination='budget_spent'),0) OR e.disk_exhausted,e.disk_used_bytes
        FROM wb_experiments e LEFT JOIN wb_runs r ON r.experiment=e.id WHERE e.id=?1 AND e.budget_cpu_s IS NOT NULL GROUP BY e.id",[id],|r|{
        let total=r.get::<_,u64>(0)?;
        let spent=r.get::<_,u64>(4)?;
        let reserved=r.get::<_,u64>(5)?;
        Ok((json!({"budget_cpu_s":total,"budget_wall_s":r.get::<_,u64>(1)?,"memory_mb_per_run":r.get::<_,u64>(2)?,"disk_mb":r.get::<_,u64>(3)?,"disk_used_bytes":r.get::<_,u64>(8)?,"spent_cpu_s":spent,"reserved_cpu_s":reserved,"left_cpu_s":total.saturating_sub(spent+reserved),"reserved_memory_mb":r.get::<_,u64>(6)?}),r.get::<_,bool>(7)?))
    }).optional()?;
    if let Some((budget, exhausted)) = row {
        report["budget"] = budget;
        report["status"] = json!(if exhausted {
            "budget_spent"
        } else if report["done"] == true {
            "completed"
        } else if report["statuses"]["queued"].is_number()
            || report["statuses"]["solving"].is_number()
            || report["awaiting_judge"] != 0
        {
            "running"
        } else {
            "failed"
        });
    }
    Ok(())
}

/// Account the engine payload before persisting it. SQLite pages and shared
/// cache files are not private to a run. A refused write closes admission
/// without claiming that the rejected bytes were stored.
pub(super) fn charge(conn: &Connection, id: &str, bytes: u64) -> Result<(), ServiceError> {
    let accepted = conn
        .prepare_cached(
            "UPDATE wb_experiments SET
        disk_exhausted = disk_exhausted OR disk_used_bytes + ?2 > disk_mb * 1048576,
        disk_used_bytes = CASE WHEN NOT disk_exhausted AND disk_used_bytes + ?2 <= disk_mb * 1048576
            THEN disk_used_bytes + ?2 ELSE disk_used_bytes END
        WHERE id=(SELECT experiment FROM wb_runs WHERE id=?1) AND disk_mb IS NOT NULL
        RETURNING NOT disk_exhausted",
        )?
        .query_row(params![id, bytes], |r| r.get::<_, bool>(0))
        .optional()?;
    if accepted == Some(false) {
        return Err(ServiceError::new(
            "budget_spent",
            "Experiment output budget exhausted",
        ));
    }
    Ok(())
}

/// Rechecking a saved result uses its original deadline and memory cap,
/// never a new search reservation.
pub(super) fn recover(
    conn: &Connection,
    id: &str,
    limits: &mut Allocation,
) -> rusqlite::Result<()> {
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    if let Some((ms,cap)) = tx.query_row("SELECT e.deadline_ms-CAST(unixepoch('subsec')*1000 AS INTEGER),e.memory_mb_per_run
        FROM wb_experiments e JOIN wb_runs r ON r.experiment=e.id WHERE r.id=?1 AND e.deadline_ms IS NOT NULL",[id],|r| Ok((r.get::<_,i64>(0)?,r.get::<_,u64>(1)?))).optional()? {
        limits.set_deadline(Duration::from_millis(ms.max(0) as u64));
        let memory = limits.cap_memory(cap);
        tx.execute("UPDATE wb_runs SET reserved_memory_mb=?1 WHERE id=?2",params![memory,id])?;
    }
    tx.commit()
}
