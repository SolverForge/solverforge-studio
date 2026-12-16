//! Offline custodian entry point. No project service, MCP transport or model access.
use super::*;
use crate::dispatch::study_job::{installed_builds, study_core};
use crate::trial::{TrialBudget, disk::Disk};
use std::{
    fs::File,
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    sync::atomic::AtomicBool,
};

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn field<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v[key].as_str().filter(|s| !s.is_empty()).ok_or_else(stale)
}
fn number(v: &Value, key: &str) -> Result<u64> {
    v[key].as_u64().ok_or_else(stale)
}

fn private_case(path: &Path, uid: u32, id: &str) -> Result<Vec<u8>> {
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path.join(id))
        .map_err(storage)?;
    let m = file.metadata().map_err(storage)?;
    if !m.is_file() || m.uid() != uid || m.mode() & 0o077 != 0 || m.nlink() != 1 {
        return Err(bad("Expected a private, custodian-owned case file"));
    }
    let mut bytes = Vec::new();
    file.take(1048577)
        .read_to_end(&mut bytes)
        .map_err(storage)?;
    if bytes.len() > 1048576 || digest(&bytes) != id {
        return Err(bad("Sealed case size or digest mismatch"));
    }
    Ok(bytes)
}

// A retry may resume the same request, never spend a case on another selection.
fn claim(root: &Path, cases: &[String], key: &str) -> Result<()> {
    let mut db = rusqlite::Connection::open(root.join("custody.db"))?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS cases(digest TEXT PRIMARY KEY, request TEXT NOT NULL)",
    )?;
    let tx = db.transaction()?;
    for id in cases {
        tx.execute(
            "INSERT OR IGNORE INTO cases VALUES(?1,?2)",
            [id.as_str(), key],
        )?;
        let owner: String =
            tx.query_row("SELECT request FROM cases WHERE digest=?1", [id], |r| {
                r.get(0)
            })?;
        if owner != key {
            return Err(bad("Case already committed to another request"));
        }
    }
    tx.commit()?;
    Ok(())
}

impl Service {
    /// The operator supplies a separately confirmed digest of the exported request.
    pub fn evaluate_holdout(
        root: &Path,
        expected: &str,
        bytes: &[u8],
        rehearsal: bool,
    ) -> Result<Value> {
        if digest(bytes) != expected {
            return Err(bad("Holdout request digest mismatch"));
        }
        let p: Value = serde_json::from_slice(bytes).map_err(storage)?;
        let plan = &p["plan"];
        if p["schema"] != "studio-handoff/1"
            || plan["schema"] != "studio-selection/1"
            || digest(&serde_json::to_vec(plan).map_err(storage)?) != p["selection"]
        {
            return Err(bad("Invalid frozen selection"));
        }
        let uid = std::fs::metadata("/proc/self").map_err(storage)?.uid();
        let studio = number(&p, "studio_uid")?;
        if uid == 0 || (!rehearsal && u64::from(uid) == studio) {
            return Err(bad("Use a separate unprivileged custodian account"));
        }
        if rehearsal && u64::from(uid) != studio {
            return Err(bad("Rehearsals use public data under the Studio account"));
        }
        let m = root.symlink_metadata().map_err(storage)?;
        if !m.is_dir() || m.uid() != uid || m.mode() & 0o077 != 0 {
            return Err(bad(
                "Custodian directory must be private and owned by this account",
            ));
        }
        let root = root.canonicalize().map_err(storage)?;
        let deadline = number(&p, "deadline_us")?;
        let cpu = number(&p, "cpu_us")?;
        let payload = number(&p, "payload_bytes")?;
        let b: Budget = serde_json::from_value(plan["budget"].clone()).map_err(storage)?;
        if p["boot"] != digest(&std::fs::read("/proc/sys/kernel/random/boot_id").map_err(storage)?)
            || b.threads != 1
            || b.trial_ms == 0
            || b.wall_ms > 604800000
            || b.cpu_ms > 604800000
            || cpu > b.cpu_ms * 1000
            || payload > b.disk_mib.saturating_mul(1 << 20)
            || b.watchdog_ms.is_some_and(|v| v < b.trial_ms)
        {
            return Err(bad("Invalid host or study allowance"));
        }
        let arms = [
            field(&p, "baseline")?,
            field(&p, "competitor")?,
            field(plan, "candidate")?,
        ];
        let matrix = plan["matrix"]
            .as_array()
            .filter(|m| !m.is_empty() && m.len() <= 10000 && m.len() % 15 == 0)
            .ok_or_else(stale)?;
        let cases = matrix
            .iter()
            .step_by(15)
            .map(|row| field(row, "case").map(str::to_owned))
            .collect::<Result<Vec<_>>>()?;
        let seeds: Vec<u32> = matrix[..15]
            .iter()
            .step_by(3)
            .map(|row| serde_json::from_value(row["seed"].clone()).map_err(storage))
            .collect::<Result<_>>()?;
        let mut versions = BTreeMap::new();
        for (arm, row) in arms.iter().zip(matrix) {
            versions.insert(arm.to_string(), field(row, "build")?.to_owned());
        }
        if cases.iter().any(|id| !sha(id))
            || cases.iter().collect::<BTreeSet<_>>().len() != cases.len()
            || seeds.iter().collect::<BTreeSet<_>>().len() != 5
            || versions.len() != 3
            || selection::schedule(arms, &cases, &seeds, &versions) != *matrix
        {
            return Err(bad("Unexpected holdout schedule"));
        }
        let judge = field(plan, "judge")?;
        if !sha(judge)
            || versions.values().any(|id| !sha(id) || id == judge)
            || versions.values().collect::<BTreeSet<_>>().len() != 3
        {
            return Err(bad("Expected distinct build and judge digests"));
        }
        versions.insert(String::new(), judge.to_owned());
        let mut inputs: BTreeMap<String, String> =
            cases.iter().map(|id| (id.clone(), id.clone())).collect();
        let mut configs = BTreeMap::new();
        let files = ["baseline.study.toml", "variant.study.toml"];
        for (arm, file) in [arms[0], arms[2]].into_iter().zip(files) {
            let text = field(&p["configs"], arm)?.as_bytes();
            let id = digest(text);
            if digest(format!("{}:{id}", field(&p, "worker")?).as_bytes()) != versions[arm]
                || inputs.contains_key(&id)
            {
                return Err(bad("Frozen configuration mismatch"));
            }
            inputs.insert(file.to_owned(), id.clone());
            configs.insert(id, text.to_vec());
        }
        let study = json!({"matrix":matrix,"inputs":inputs,"trials":matrix.len(),"sealed_trials":0,
            "contract":{"budget":plan["budget"],"files":files,"competitor":arms[1],"versions":versions,"judge":""}});
        let lock = File::open(&root).map_err(storage)?;
        lock.try_lock().map_err(|_| bad("Custodian busy"))?;
        let path = root.join(format!("{expected}.db"));
        TrialBudget::recover_study(&path, expected).map_err(storage)?;
        let scratch = path.with_extension("work");
        if scratch.exists() {
            execution::Scratch::clean(&scratch).map_err(storage)?;
        }
        let (mut coverage, _) = TrialBudget::coverage(&path, expected, &study).map_err(storage)?;
        let ordinal = number(&coverage, "attempted")? as usize + 1;
        if ordinal <= matrix.len() && coverage["closed"] == false && coverage["missing_cpu"] == 0 {
            if !TrialBudget::before_deadline(deadline).map_err(storage)? {
                return Err(bad("Study deadline reached"));
            }
            let reserve = Disk::for_path(&root, payload).map_err(storage)?.reserve;
            let memory = b.memory_mib.checked_mul(1 << 20).ok_or_else(stale)?;
            let capacity = json!({"remaining_disk_bytes":payload-reserve,"journal_reserve_bytes":reserve,"memory_bytes":memory});
            let batch = execution::RouteBatch {
                key: expected.to_owned(),
                path,
                study,
                capacity,
                ordinal,
                end: matrix.len(),
                transfer: Some((cpu, deadline)),
            };
            claim(&root, &cases, expected)?;
            let run = batch.prepare(study_core()?, installed_builds, move |id| {
                if let Some(text) = configs.get(id) {
                    return Ok(text.clone());
                }
                private_case(&root, uid, id)
            })?;
            coverage = run(&AtomicBool::new(false))?;
        }
        // Never return the journal's raw routes, converted inputs or solver output.
        Ok(
            json!({"schema":"studio-holdout-result/1","request":expected,"selection":p["selection"],"custodian_uid":uid,
            "scope":if rehearsal {"exploratory"} else {"separate_account"},"coverage":coverage}),
        )
    }
}
