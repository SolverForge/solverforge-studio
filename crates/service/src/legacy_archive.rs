//! Read the pre-Experiments records without starting a service or recovering jobs.
use crate::artifact::ArtifactStore;
use rusqlite::{Connection, OpenFlags};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn record(store: &ArtifactStore, key: &Value) -> Result<Value> {
    let digest = key.as_str().ok_or("Missing record identifier")?;
    let bytes = store
        .get_verified(digest)?
        .ok_or_else(|| format!("Missing or altered record {digest}"))?;
    Ok(serde_json::from_slice(&bytes)?)
}

// The journal lives beside the main database, one file per frozen review.
// Preserve unfinished attempts, and distinguish an absent verdict from a null cost.
fn journal(root: &Path, review: &str) -> Result<Value> {
    let path = root.join("investigations").join(format!("{review}.db"));
    if root.join("investigations").is_symlink() || path.is_symlink() {
        return Err("Cannot archive a linked journal".into());
    }
    let lock = path.with_extension("lock");
    let _guard = if lock.try_exists()? {
        let file = File::open(lock)?;
        file.try_lock_shared().map_err(io::Error::from)?;
        Some(file)
    } else {
        None
    };
    if !path.try_exists()? {
        return Ok(Value::Null);
    }
    let mut db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let tx = db.transaction()?;
    journal_contents(&tx, review)
}

fn journal_contents(tx: &Connection, review: &str) -> Result<Value> {
    if tx.table_exists(None, "archived_results")? {
        let saved: String = tx.query_row(
            "SELECT payload FROM archived_results WHERE review=?1",
            [review],
            |r| r.get(0),
        )?;
        return Ok(serde_json::from_str(&saved)?);
    }
    let owner: String = tx.query_row("SELECT review FROM study WHERE id=1", [], |r| r.get(0))?;
    if owner != review {
        return Err(format!("Journal does not belong to {review}").into());
    }
    let mut result = json!({});
    for table in ["budget", "attempts", "verdict", "staging", "checks"] {
        // Early journals did not meter staging or checks. Leave them absent,
        // distinct from a measured phase with no entries.
        if matches!(table, "staging" | "checks") && !tx.table_exists(None, table)? {
            continue;
        }
        let mut query = tx.prepare(&format!("SELECT * FROM {table} ORDER BY rowid"))?;
        let names = query
            .column_names()
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let mut rows = query.query([])?;
        let mut records = Vec::new();
        while let Some(row) = rows.next()? {
            let mut item = json!({});
            for (i, name) in names.iter().enumerate() {
                item[name] = match row.get_ref(i)? {
                    rusqlite::types::ValueRef::Null => Value::Null,
                    rusqlite::types::ValueRef::Integer(n) => json!(n),
                    rusqlite::types::ValueRef::Text(s)
                        if matches!(name.as_str(), "receipt" | "limits") =>
                    {
                        serde_json::from_slice(s)?
                    }
                    rusqlite::types::ValueRef::Text(s) => json!(std::str::from_utf8(s)?),
                    _ => return Err(format!("Unexpected value in {table}.{name}").into()),
                };
            }
            records.push(item);
        }
        result[table] = Value::Array(records);
    }
    Ok(result)
}

// Each sidecar has its own commit boundary. Keep a read-only snapshot in the
// same transaction as the drops so a retry can reconstruct the entire export
// even if the service database has rolled back or the JSON has been moved.
fn retire(root: &Path, entry: &Value) -> Result<()> {
    let review = entry["review"].as_str().ok_or("Missing review")?;
    let path = root.join("investigations").join(format!("{review}.db"));
    if root.join("investigations").is_symlink() || path.is_symlink() {
        return Err("Cannot retire a linked journal".into());
    }
    if entry["results"].is_null() && !path.try_exists()? {
        return Ok(());
    }
    let lock = path.with_extension("lock");
    let _guard = if lock.try_exists()? {
        let file = File::open(lock)?;
        file.try_lock().map_err(io::Error::from)?;
        Some(file)
    } else {
        None
    };
    let mut db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    db.pragma_update(None, "synchronous", "FULL")?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Exclusive)?;
    if journal_contents(&tx, review)? != entry["results"] {
        return Err(format!("Journal changed while archiving {review}").into());
    }
    if !tx.table_exists(None, "archived_results")? {
        tx.execute_batch(
            "CREATE TABLE archived_results(review TEXT PRIMARY KEY, payload TEXT NOT NULL);",
        )?;
        tx.execute(
            "INSERT INTO archived_results VALUES(?1,?2)",
            [review, &entry["results"].to_string()],
        )?;
        tx.execute_batch(
            "DROP TABLE IF EXISTS checks; DROP TABLE IF EXISTS staging;
             DROP TABLE verdict; DROP TABLE attempts; DROP TABLE budget; DROP TABLE study;",
        )?;
    }
    tx.commit()?;
    Ok(())
}

pub(crate) fn snapshot(root: &Path, db: &Connection) -> Result<Value> {
    let store = ArtifactStore::read_only(root.join("artifacts"));
    let mut reviews = BTreeMap::new();
    let mut related = Vec::new();
    let mut query = db.prepare("SELECT response FROM receipts WHERE json_extract(response,'$.state') IN ('frozen','candidate_frozen','finding_saved','holdout_received') ORDER BY rowid")?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let receipt: Value = serde_json::from_str(row.get_ref(0)?.as_str()?)?;
        let data = record(&store, &receipt["artifact"])?;
        if receipt["state"] == "frozen" {
            if data["schema"] != "studio-study/1" || !data["matrix"].is_array() {
                return Err("Unrecognized frozen matrix".into());
            }
            let key = receipt["artifact"].as_str().ok_or("Missing review")?;
            if !reviews.contains_key(key) {
                reviews.insert(
                    key.to_owned(),
                    json!({"review":key,"study":data,"results":journal(root,key)?}),
                );
            }
        } else {
            let mut entry = json!({"receipt":receipt,"record":data});
            if receipt["state"] == "candidate_frozen" {
                entry["coverage"] = record(&store, &data["evidence"])?;
            } else if receipt["state"] == "finding_saved" {
                entry["report"] = record(&store, &data["report"])?;
            }
            related.push(entry);
        }
    }
    Ok(
        json!({"schema":"studio-studies/1","studies":reviews.into_values().collect::<Vec<_>>(),"related":related}),
    )
}

pub(crate) fn publish(path: &Path, archive: &Value) -> Result<()> {
    let tmp = path.with_file_name(format!(
        ".{}.tmp",
        studio_project::RequestId::generate().as_str()
    ));
    let mut file = File::create_new(&tmp)?;
    let result = (|| -> Result<()> {
        serde_json::to_writer(&mut file, archive)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        drop(file);
        // Publish the complete file without replacing an existing user export.
        std::fs::hard_link(&tmp, path)?;
        Ok(())
    })();
    let _ = std::fs::remove_file(tmp);
    result
}

/// A failed database commit may leave a complete file. Reuse it only if the
/// contents match; never replace a different export made on the same date.
pub(crate) fn archive_once(db: &Connection, previous_upgrade: bool) -> Result<()> {
    let Some(root) = db
        .path()
        .filter(|p| !p.is_empty())
        .and_then(|p| Path::new(p).parent())
    else {
        return Ok(());
    };
    let archive = snapshot(root, db)?;
    if archive["studies"] == json!([]) && archive["related"] == json!([]) {
        return Ok(());
    }
    let dir = root.join("exports");
    if dir.is_symlink() {
        return Err("The exports directory cannot be a symbolic link".into());
    }
    std::fs::create_dir_all(&dir)?;
    let date: String = db.query_row("SELECT date('now')", [], |row| row.get(0))?;
    let mut path = dir.join(format!("studies-{date}.json"));
    let mut reusable = false;
    for item in std::fs::read_dir(&dir)? {
        let item = item?;
        let name = item.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("studies-")
            && name.ends_with(".json")
            && item.file_type()?.is_file()
            && File::open(item.path())
                .ok()
                .and_then(|f| serde_json::from_reader::<_, Value>(f).ok())
                .as_ref()
                == Some(&archive)
        {
            reusable = true;
            path = item.path();
            break;
        }
    }
    if !reusable {
        if path.try_exists()? || path.is_symlink() {
            path = dir.join(format!(
                "studies-{date}-{}.json",
                studio_project::RequestId::generate().as_str()
            ));
        }
        publish(&path, &archive)?;
    }
    #[cfg(unix)]
    {
        File::open(&dir)?.sync_all()?;
        File::open(root)?.sync_all()?;
    }
    for entry in archive["studies"].as_array().ok_or("Missing matrices")? {
        retire(root, entry)?;
    }
    if reusable && previous_upgrade {
        return Ok(());
    }
    db.execute(
        "INSERT OR REPLACE INTO meta(key,value) VALUES ('comparison_archive',?1)",
        [path.to_str().ok_or("Archive path is not UTF-8")?],
    )?;
    Ok(())
}

pub fn export(root: &Path, path: &Path) -> Result<()> {
    let db =
        Connection::open_with_flags(root.join("service.db"), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    publish(path, &snapshot(root, &db)?)
}
