//! Reserve database and rollback space separately from worker payloads.
use rusqlite::Connection;
use std::{io, os::unix::fs::MetadataExt, path::Path};

pub(crate) struct Disk {
    database: u64,
    pub(crate) reserve: u64,
}

impl Disk {
    pub(crate) fn for_path(path: &Path, available: u64) -> io::Result<Self> {
        let block = path.metadata()?.blksize().max(4096);
        // One eighth for the database, twice that for rollback pages, record
        // headers and alignment. Keep a block per scratch file and control file.
        let database = (available / 8 / block) * block;
        let reserve = database * 3 + 16 * block;
        if database < 24 * 4096 || reserve >= available {
            return Err(io::Error::other(
                "Study disk limit cannot fit the trial journal",
            ));
        }
        Ok(Self { database, reserve })
    }

    pub(super) fn configure(&self, db: &Connection) -> io::Result<()> {
        // max_page_count is connection-local. Reapply on every writer, including
        // recovery. Disabling spill keeps a single rollback header per transaction.
        db.execute_batch("PRAGMA temp_store=MEMORY; PRAGMA cache_spill=OFF;")
            .map_err(io::Error::other)?;
        let mode: String = db
            .query_row("PRAGMA journal_mode=DELETE", [], |r| r.get(0))
            .map_err(io::Error::other)?;
        let size: u64 = db
            .query_row("PRAGMA page_size", [], |r| r.get(0))
            .map_err(io::Error::other)?;
        let pages = (self.database / size).min(0xffff_fffe);
        let effective: u64 = db
            .query_row(&format!("PRAGMA max_page_count={pages}"), [], |r| r.get(0))
            .map_err(io::Error::other)?;
        if mode != "delete" || effective != pages {
            return Err(io::Error::other(
                "Study disk limit cannot contain the existing journal",
            ));
        }
        Ok(())
    }

    pub(super) fn room(&self, db: &Connection) -> io::Result<u64> {
        let used: u64 = db
            .query_row(
                "SELECT page_count * page_size FROM pragma_page_count, pragma_page_size",
                [],
                |r| r.get(0),
            )
            .map_err(io::Error::other)?;
        // Keep room for the pending receipt, checker, verdict and B-tree splits.
        // JSON string escaping can expand a raw output byte to six bytes.
        Ok(self.database.saturating_sub(used).saturating_sub(12 * 4096) / 6)
    }
}

#[test]
fn sqlite_rejects_growth_and_preserves_receipts_after_reopen() {
    let path = std::env::temp_dir().join(studio_project::RequestId::generate().as_str());
    for first in [true, false] {
        let db = Connection::open(&path).unwrap();
        let disk = Disk::for_path(&path, 1 << 20).unwrap();
        disk.configure(&db).unwrap();
        if first {
            db.execute_batch(
                "CREATE TABLE evidence(data BLOB); INSERT INTO evidence VALUES('saved');",
            )
            .unwrap();
        }
        let error = db
            .execute("INSERT INTO evidence VALUES(zeroblob(?1))", [disk.database])
            .unwrap_err();
        assert_eq!(
            error.sqlite_error_code(),
            Some(rusqlite::ErrorCode::DiskFull)
        );
        assert_eq!(
            db.query_row("SELECT data FROM evidence", [], |row| row
                .get::<_, String>(0))
                .unwrap(),
            "saved"
        );
        assert!(path.metadata().unwrap().len() <= disk.database);
    }
    std::fs::remove_file(path).unwrap();
}
