//! Charge synchronous preparation to the study, not to whichever other jobs
//! happen to share the service process. A stage never crosses a thread boundary.
use super::TrialBudget;
use rusqlite::{Connection, params};
use std::{io, time::Duration};

fn thread_cpu() -> io::Result<Duration> {
    let mut stamp = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: the kernel writes one timespec on success.
    if unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut stamp) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(Duration::new(stamp.tv_sec as u64, stamp.tv_nsec as u32))
}

pub(super) fn usage(db: &Connection) -> io::Result<(u64, bool)> {
    let exists: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='staging')",
            [],
            |r| r.get(0),
        )
        .map_err(io::Error::other)?;
    if !exists {
        return Ok((0, false));
    }
    db.query_row(
        "SELECT coalesce(sum(cpu_us),0),count(*)!=count(cpu_us) FROM staging",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .map_err(io::Error::other)
}

impl TrialBudget {
    /// Keep a failed identity check chargeable without consuming a matrix row.
    /// An interrupted measurement, unlike a known failure, prevents reuse.
    pub(crate) fn stage<T>(
        &mut self,
        ordinal: usize,
        phase: &str,
        work: impl FnOnce(&dyn Fn() -> io::Result<()>) -> T,
    ) -> io::Result<T> {
        let db = &self.journal.db;
        let start = super::journal::now_us()?;
        let cpu = thread_cpu()?;
        let wall = self.journal.wall_left()?.as_micros();
        let check = || {
            if thread_cpu()?.saturating_sub(cpu) >= self.cpu
                || u128::from(super::journal::now_us()?.saturating_sub(start)) >= wall
            {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Investigation budget exhausted during preparation",
                ));
            }
            Ok(())
        };
        check()?;
        db.execute(
            "INSERT INTO staging(ordinal,phase) VALUES(?1,?2)",
            params![ordinal, phase],
        )
        .map_err(io::Error::other)?;
        let id = db.last_insert_rowid();
        let result = check().map(|()| work(&check));
        let used = thread_cpu()?.saturating_sub(cpu).as_nanos().div_ceil(1000) as u64;
        let elapsed = super::journal::now_us()?.saturating_sub(start);
        db.execute(
            "UPDATE staging SET cpu_us=?1,elapsed_us=?2 WHERE id=?3",
            params![used, elapsed, id],
        )
        .map_err(io::Error::other)?;
        self.cpu = self.cpu.saturating_sub(Duration::from_micros(used));
        if self.cpu.is_zero() || self.journal.wall_left()?.is_zero() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Investigation budget exhausted during preparation",
            ));
        }
        result
    }
}
