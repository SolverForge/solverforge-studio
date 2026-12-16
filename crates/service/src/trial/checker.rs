//! The pinned, single-process judge runs outside the solver's unit. Account
//! only its own child, never unrelated jobs running in the same service.
use super::TrialBudget;
use rusqlite::{Connection, params};
use std::{
    fs::File,
    io,
    os::unix::process::{CommandExt, ExitStatusExt},
    process::{Command, ExitStatus, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

pub(super) fn usage(db: &Connection) -> io::Result<(u64, bool, bool)> {
    // Older, read-only journals contain worker measurements only.
    let exists: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='checks')",
            [],
            |r| r.get(0),
        )
        .map_err(io::Error::other)?;
    if !exists {
        return Ok((0, false, false));
    }
    db.query_row(
        "SELECT coalesce(sum(cpu_us),0),count(*)!=count(cpu_us),count(*) FILTER(WHERE success=0)>0 FROM checks",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
    .map_err(io::Error::other)
}

impl TrialBudget {
    pub(crate) fn check_case(
        &mut self,
        ordinal: usize,
        phase: &str,
        command: &mut Command,
        output: File,
        cancel: &AtomicBool,
    ) -> io::Result<bool> {
        let db = &self.journal.db;
        let start = Instant::now();
        let allowance = self.journal.wall_left()?.min(self.cpu);
        let memory = self.memory;
        let bytes = self.disk_left().min(16 << 20);
        let core = self.core as usize;
        let parent = std::process::id();
        let mut isolate = super::address_space::judge()?;
        command
            .stdin(Stdio::null())
            .stdout(output)
            .stderr(Stdio::null());
        // SAFETY: the post-fork hook uses only local values and Linux syscalls.
        // The core index has been checked against CPU_SETSIZE on admission.
        unsafe {
            command.pre_exec(move || {
                let mut cpus = std::mem::zeroed::<libc::cpu_set_t>();
                libc::CPU_SET(core, &mut cpus);
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0
                    || libc::sched_setaffinity(0, std::mem::size_of_val(&cpus), &cpus) != 0
                {
                    return Err(io::Error::last_os_error());
                }
                if libc::getppid() as u32 != parent {
                    return Err(io::Error::from_raw_os_error(libc::ESRCH));
                }
                for (resource, cap) in [
                    (libc::RLIMIT_AS, memory),
                    (libc::RLIMIT_FSIZE, bytes),
                    (libc::RLIMIT_CORE, 0),
                ] {
                    let limit = libc::rlimit {
                        rlim_cur: cap,
                        rlim_max: cap,
                    };
                    if libc::setrlimit(resource, &limit) != 0 {
                        return Err(io::Error::last_os_error());
                    }
                }
                isolate()
            });
        }
        // A crash before wait4 leaves unknown usage. Never refund it on reopen.
        db.execute(
            "INSERT INTO checks(ordinal,phase) VALUES(?1,?2)",
            params![ordinal, phase],
        )
        .map_err(io::Error::other)?;
        let id = db.last_insert_rowid();
        if allowance.is_zero() || cancel.load(Ordering::Acquire) || start.elapsed() >= allowance {
            db.execute(
                "UPDATE checks SET cpu_us=0,elapsed_us=?1,success=0 WHERE id=?2",
                params![start.elapsed().as_micros() as u64, id],
            )
            .map_err(io::Error::other)?;
            return Ok(false);
        }
        let mut child = command.spawn()?;
        let mut stopped = false;
        let mut status = 0;
        let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
        loop {
            // SAFETY: wait only for this owned child. No other thread waits for it.
            let pid = unsafe {
                libc::wait4(
                    child.id() as _,
                    &mut status,
                    libc::WNOHANG,
                    usage.as_mut_ptr(),
                )
            };
            if pid > 0 {
                break;
            }
            if pid < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error);
            }
            if !stopped && (cancel.load(Ordering::Acquire) || start.elapsed() >= allowance) {
                child.kill()?;
                stopped = true;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        // SAFETY: wait4 returned the child's PID and filled both time values.
        let usage = unsafe { usage.assume_init() };
        let micros = |t: libc::timeval| t.tv_sec as u64 * 1_000_000 + t.tv_usec as u64;
        let cpu = micros(usage.ru_utime) + micros(usage.ru_stime);
        let elapsed = start.elapsed();
        let success = !stopped
            && !cancel.load(Ordering::Acquire)
            && elapsed < allowance
            && Duration::from_micros(cpu) <= self.cpu
            && ExitStatus::from_raw(status).success();
        db.execute(
            "UPDATE checks SET cpu_us=?1,elapsed_us=?2,success=?3 WHERE id=?4",
            params![cpu, elapsed.as_micros() as u64, success, id],
        )
        .map_err(io::Error::other)?;
        self.cpu = self.cpu.saturating_sub(Duration::from_micros(cpu));
        Ok(success)
    }
}
