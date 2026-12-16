//! One writer for each investigation. Commit the reservation before starting
//! systemd; never infer that an interrupted trial spent zero CPU.
use super::{Attempt, stop};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::{
    fs::File,
    io,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    time::Duration,
};

pub(super) struct Journal {
    _owner: File,
    pub(super) db: Connection,
}

pub(super) fn now_us() -> io::Result<u64> {
    let mut stamp = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: stamp is valid for one timespec and is read only after success.
    if unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut stamp) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(stamp.tv_sec as u64 * 1_000_000 + stamp.tv_nsec as u64 / 1000)
}

pub(super) fn usage_file(unit: &str) -> io::Result<String> {
    let uid = std::fs::metadata("/proc/self")?.uid();
    Ok(format!("/run/user/{uid}/{unit}.usage"))
}

pub(super) fn measured(path: &str) -> Option<u64> {
    std::fs::read_to_string(path)
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix("usage_usec ")?.parse().ok())
}

fn validate_unit(unit: &str) -> io::Result<()> {
    let id = unit
        .strip_prefix("studio-req-")
        .and_then(|s| s.strip_suffix(".service"));
    if !id.is_some_and(|s| s.len() == 32 && s.bytes().all(|c| c.is_ascii_hexdigit())) {
        return Err(io::Error::other("Invalid investigation worker identity"));
    }
    Ok(())
}

pub(super) fn active(unit: &str) -> io::Result<bool> {
    validate_unit(unit)?;
    let result = super::manager("/usr/bin/systemctl")?
        .args(["--user", "show", unit, "-p", "ActiveState", "--value"])
        .output()?;
    if !result.status.success() || result.stdout.is_empty() {
        return Err(io::Error::other("Cannot reconcile investigation worker"));
    }
    Ok(!matches!(
        result.stdout.as_slice(),
        b"inactive\n" | b"failed\n"
    ))
}

impl Journal {
    pub(super) fn recover_study(path: &Path, review: &str) -> io::Result<()> {
        let owner = match File::options()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(path)
        {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            result => result?,
        };
        match owner.try_lock() {
            Ok(()) => (),
            Err(std::fs::TryLockError::WouldBlock) => return Ok(()),
            Err(std::fs::TryLockError::Error(error)) => return Err(error),
        }
        let db = Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE | rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )
        .map_err(io::Error::other)?;
        let bound: String = db
            .query_row("SELECT review FROM study WHERE id=1", [], |r| r.get(0))
            .map_err(io::Error::other)?;
        if bound != review {
            return Err(io::Error::other("Study journal identity mismatch"));
        }
        Self { _owner: owner, db }.recover(Some(path))
    }

    pub(super) fn open(
        path: &Path,
        limits: Value,
        wall: Duration,
        disk: Option<&super::disk::Disk>,
    ) -> io::Result<Self> {
        let owner = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)?;
        owner
            .try_lock()
            .map_err(|_| io::Error::other("Investigation already running"))?;
        let db = Connection::open(path).map_err(io::Error::other)?;
        if let Some(disk) = disk {
            disk.configure(&db)?;
        }
        db.execute_batch("PRAGMA synchronous=FULL;
            CREATE TABLE IF NOT EXISTS budget(id INTEGER PRIMARY KEY CHECK(id=1), limits TEXT NOT NULL, boot TEXT NOT NULL, deadline INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS staging(id INTEGER PRIMARY KEY, ordinal INTEGER NOT NULL, phase TEXT NOT NULL, cpu_us INTEGER, elapsed_us INTEGER);
            CREATE TABLE IF NOT EXISTS checks(id INTEGER PRIMARY KEY, ordinal INTEGER NOT NULL, phase TEXT NOT NULL, cpu_us INTEGER, elapsed_us INTEGER, success INTEGER);
            CREATE TABLE IF NOT EXISTS attempts(ordinal INTEGER PRIMARY KEY, unit TEXT UNIQUE NOT NULL, seed INTEGER NOT NULL, started INTEGER NOT NULL, receipt TEXT);").map_err(io::Error::other)?;
        let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id")?;
        let deadline = now_us()?
            .checked_add(u64::try_from(wall.as_micros()).map_err(io::Error::other)?)
            .ok_or_else(|| io::Error::other("Invalid wall allowance"))?;
        let limits = limits.to_string();
        db.execute(
            "INSERT OR IGNORE INTO budget VALUES(1,?1,?2,?3)",
            params![limits, boot, deadline],
        )
        .map_err(io::Error::other)?;
        let stored: String = db
            .query_row("SELECT limits FROM budget WHERE id=1", [], |r| r.get(0))
            .map_err(io::Error::other)?;
        if stored != limits {
            return Err(io::Error::other("Investigation limits changed"));
        }
        let journal = Self { _owner: owner, db };
        journal.recover(None)?;
        Ok(journal)
    }

    fn recover(&self, study_path: Option<&Path>) -> io::Result<()> {
        let pending = self
            .db
            .query_row(
                "SELECT unit, started FROM attempts WHERE receipt IS NULL",
                [],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, u64>(1)?)),
            )
            .optional()
            .map_err(io::Error::other)?;
        if let Some((unit, start)) = pending {
            validate_unit(&unit)?;
            super::Permit::revoke(&usage_file(&unit)?)?;
            if active(&unit)? {
                stop(&unit)?;
            }
            if active(&unit)? {
                return Err(io::Error::other("Investigation worker still running"));
            }
            // Revoke and stop even if a legacy database exceeds the new cap.
            if let Some(path) = study_path {
                let db = &self.db;
                let available: u64 = db
                    .query_row(
                        "SELECT json_extract(limits,'$.output') FROM budget WHERE id=1",
                        [],
                        |row| row.get(0),
                    )
                    .map_err(io::Error::other)?;
                super::disk::Disk::for_path(path, available)?.configure(db)?;
            }
            let path = usage_file(&unit)?;
            let row = json!({"state":"interrupted","cpu_us":measured(&path),"elapsed_us":null,"reconciled_after_us":now_us()?.checked_sub(start),"output":null,"closed":true});
            self.finish(&unit, &row)?;
            let _ = std::fs::remove_file(path);
        }
        Ok(())
    }

    pub(super) fn wall_left(&self) -> io::Result<Duration> {
        Self::remaining_wall(&self.db).map(|(wall, _)| wall)
    }

    pub(super) fn remaining_wall(db: &Connection) -> io::Result<(Duration, u64)> {
        let (boot, deadline): (String, u64) = db
            .query_row("SELECT boot,deadline FROM budget WHERE id=1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .map_err(io::Error::other)?;
        if boot != std::fs::read_to_string("/proc/sys/kernel/random/boot_id")? {
            return Ok((Duration::ZERO, 0));
        }
        Ok((
            Duration::from_micros(deadline.saturating_sub(now_us()?)),
            deadline,
        ))
    }

    pub(super) fn restore(&self, cpu: &mut Duration, output: &mut u64) -> io::Result<()> {
        let (staged, pending) = super::staging::usage(&self.db)?;
        if pending {
            return Err(io::Error::other("Missing preparation CPU usage"));
        }
        *cpu = cpu.saturating_sub(Duration::from_micros(staged));
        let (used, incomplete, failed) = super::checker::usage(&self.db)?;
        if incomplete {
            return Err(io::Error::other("Missing independent judge usage"));
        }
        if failed {
            return Err(io::Error::other(
                "Independent judge stopped without a verdict",
            ));
        }
        *cpu = cpu.saturating_sub(Duration::from_micros(used));
        // Recovery must not deserialize the entire history of route plans.
        let mut statement = self
            .db
            .prepare(
                "SELECT json_extract(receipt,'$.closed'),
            json_extract(receipt,'$.cpu_us'),json_extract(receipt,'$.output_bytes') FROM attempts",
            )
            .map_err(io::Error::other)?;
        let mut rows = statement.query([]).map_err(io::Error::other)?;
        while let Some(row) = rows.next().map_err(io::Error::other)? {
            if row.get::<_, bool>(0).map_err(io::Error::other)? {
                *cpu = Duration::ZERO;
                break;
            }
            *cpu = cpu.saturating_sub(Duration::from_micros(row.get(1).map_err(io::Error::other)?));
            *output = output.saturating_sub(row.get(2).map_err(io::Error::other)?);
        }
        Ok(())
    }

    pub(super) fn reserve(&self, unit: &str, seed: u32) -> io::Result<()> {
        self.db
            .execute(
                "INSERT INTO attempts(unit,seed,started) VALUES(?1,?2,?3)",
                params![unit, seed, now_us()?],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn finish(&self, unit: &str, receipt: &Value) -> io::Result<()> {
        let changed = self
            .db
            .execute(
                "UPDATE attempts SET receipt=?2 WHERE unit=?1 AND receipt IS NULL",
                params![unit, receipt.to_string()],
            )
            .map_err(io::Error::other)?;
        if changed != 1 {
            return Err(io::Error::other("No pending trial reservation"));
        }
        Ok(())
    }

    pub(super) fn commit(
        &self,
        unit: &str,
        attempt: &Attempt,
        bytes: u64,
        closed: bool,
    ) -> io::Result<()> {
        let mut row = serde_json::to_value(attempt)?;
        row["output_bytes"] = json!(bytes);
        row["closed"] = json!(closed);
        self.finish(unit, &row)
    }

    pub(super) fn receipts(&self) -> io::Result<Vec<Value>> {
        let mut statement = self
            .db
            .prepare("SELECT ordinal,seed,unit,receipt FROM attempts ORDER BY ordinal")
            .map_err(io::Error::other)?;
        let mut rows = statement.query([]).map_err(io::Error::other)?;
        let mut result = Vec::new();
        while let Some(row) = rows.next().map_err(io::Error::other)? {
            let body: String = row.get(3).map_err(io::Error::other)?;
            let mut item: Value = serde_json::from_str(&body)?;
            item["ordinal"] = json!(row.get::<_, u64>(0).map_err(io::Error::other)?);
            item["seed"] = json!(row.get::<_, u32>(1).map_err(io::Error::other)?);
            item["unit"] = json!(row.get::<_, String>(2).map_err(io::Error::other)?);
            result.push(item);
        }
        Ok(result)
    }
}
