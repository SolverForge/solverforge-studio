//! Keep the immutable report in its artifact. Only the envelope belongs to the write.
use crate::{artifact::ArtifactStore, dispatch::ServiceError};
use rusqlite::{Connection, params};
use serde_json::Value;
use std::path::Path;

const INLINE: usize = 32 * 1024;
const FIELDS: [&str; 7] = [
    "artifact",
    "review",
    "regressions",
    "prior_checks",
    "candidate_targets",
    "version",
    "ok",
];

fn rebuild(store: &ArtifactStore, envelope: &Value) -> Result<Value, ServiceError> {
    let invalid = || ServiceError::new("invalid_artifact", "Missing or altered formulation report");
    let sha = envelope["artifact"].as_str().ok_or_else(invalid)?;
    let bytes = store
        .get_verified(sha)
        .map_err(|_| invalid())?
        .ok_or_else(invalid)?;
    let mut report: Value = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    let object = report.as_object_mut().ok_or_else(invalid)?;
    for key in FIELDS {
        if let Some(value) = envelope.get(key) {
            object.insert(key.into(), value.clone());
        }
    }
    Ok(report)
}

pub(crate) fn decode(
    store: &ArtifactStore,
    text: &str,
    reference: bool,
) -> Result<Value, ServiceError> {
    let value =
        serde_json::from_str(text).map_err(|e| ServiceError::new("storage", e.to_string()))?;
    if reference {
        rebuild(store, &value)
    } else {
        Ok(value)
    }
}

fn reference(store: &ArtifactStore, value: &Value) -> Option<String> {
    if !value["report"].is_object() || !value["artifact"].is_string() {
        return None;
    }
    let envelope = Value::Object(
        FIELDS
            .into_iter()
            .filter_map(|k| value.get(k).map(|v| (k.into(), v.clone())))
            .collect(),
    );
    (rebuild(store, &envelope).ok()?.eq(value)).then(|| envelope.to_string())
}

pub(crate) fn encode(store: &ArtifactStore, op: &str, value: &Value) -> (String, bool) {
    let text = value.to_string();
    if op.starts_with("formulation.")
        && text.len() > INLINE
        && let Some(small) = reference(store, value)
    {
        return (small, true);
    }
    (text, false)
}

// Both encodings remain readable. Only the socket owner schedules this pass;
// worker connections never race to upgrade. Restart safely skips converted rows.
pub(crate) fn schedule(conn: &Connection, path: &Path) -> Result<(), ServiceError> {
    use rusqlite::OptionalExtension;
    let last: Option<i64> = conn
        .query_row(
            "SELECT CAST(value AS INTEGER) FROM meta WHERE key='receipt_upgrade'",
            [],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(last) = last {
        let path = path.to_owned();
        std::thread::spawn(move || {
            if let Err(e) = upgrade(&path, last) {
                eprintln!("Studio: receipt maintenance deferred: {e}");
            }
        });
    }
    Ok(())
}

fn upgrade(path: &Path, last: i64) -> Result<(), ServiceError> {
    let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    let store = ArtifactStore::read_only(path.with_file_name("artifacts"));
    let mut cursor = i64::MIN;
    loop {
        // Release the read snapshot before verifying the report. The immutable
        // receipt is compared again when taking the writer slot for one row.
        let mut scan = conn.prepare("SELECT rowid, response FROM receipts WHERE rowid>?1 AND rowid<=?2 AND report_ref=0 AND length(CAST(response AS BLOB))>?3 ORDER BY rowid LIMIT 1")?;
        let mut rows = scan.query(params![cursor, last, INLINE])?;
        let Some(row) = rows.next()? else { break };
        cursor = row.get(0)?;
        let text = row.get_ref(1)?.as_bytes().unwrap_or_default().to_vec();
        drop(rows);
        if let Ok(value) = serde_json::from_slice(&text)
            && let Some(small) = reference(&store, &value)
        {
            conn.execute("UPDATE receipts SET response=?1, report_ref=1 WHERE rowid=?2 AND report_ref=0 AND CAST(response AS BLOB)=?3",params![small,cursor,text])?;
        }
    }
    if conn.query_row("PRAGMA freelist_count", [], |row| row.get::<_, u64>(0))? > 0 {
        compact(&conn, path);
    }
    conn.execute("DELETE FROM meta WHERE key='receipt_upgrade'", [])?;
    Ok(())
}

#[cfg(unix)]
pub(crate) fn available(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut info = std::mem::MaybeUninit::uninit();
    // SAFETY: NUL-terminated path, writable statvfs, read only on success.
    let info = unsafe {
        if libc::statvfs(path.as_ptr(), info.as_mut_ptr()) != 0 {
            return None;
        }
        info.assume_init()
    };
    #[allow(clippy::unnecessary_cast)]
    (info.f_bavail as u64).checked_mul(info.f_frsize as u64)
}

#[cfg(windows)]
pub(crate) fn available(path: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let path: Vec<_> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut bytes = 0;
    // SAFETY: path is terminated and bytes is a writable ULARGE_INTEGER.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut bytes,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(bytes)
}

pub(crate) fn compact(conn: &Connection, path: &Path) {
    if let Ok(meta) = path.metadata()
        && let Some(free) = path.parent().and_then(available)
        && free >= meta.len().saturating_mul(2)
    {
        // Reclamation is optional. A busy disk must not undo a successful upgrade.
        if let Err(error) = conn.execute_batch("VACUUM") {
            eprintln!("Studio: deferred database compaction: {error}");
        }
    }
}
