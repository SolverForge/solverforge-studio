//! Freeze the reviewed trial matrix before any solver can start.
use super::*;
#[cfg(target_os = "linux")]
mod comparison;
#[cfg(target_os = "linux")]
mod evidence;
#[cfg(target_os = "linux")]
mod execution;
#[cfg(target_os = "linux")]
mod selection;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Contract {
    #[serde(default, rename = "hypothesis")]
    _hypothesis: String,
    #[serde(default, rename = "family")]
    _family: String,
    interval: Option<bool>,
    guard_median: Option<bool>,
    #[serde(default)]
    hybrid: bool,
    baseline: String,
    #[serde(default)]
    competitor: String,
    variants: Vec<String>,
    judge: String,
    #[serde(default)]
    versions: BTreeMap<String, String>,
    training: Vec<String>,
    #[serde(default)]
    protected: Vec<String>,
    holdout: Vec<String>,
    seeds: Vec<u32>,
    files: Vec<String>,
    budget: Budget,
}

impl Contract {
    fn references(&self) -> impl Iterator<Item = &String> {
        std::iter::once(&self.baseline)
            .chain((!self.competitor.is_empty()).then_some(&self.competitor))
    }

    // Only installed siblings and the reviewed project snapshots can identify a build.
    fn capture(&mut self, manifest: &Value) -> Result<()> {
        let host = std::env::current_exe().map_err(storage)?;
        let installed = |name: &str| -> Result<String> {
            let path = host.with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX));
            let mut file = std::fs::File::open(path)
                .map_err(|e| bad(format!("Cannot open installed {name}: {e}")))?;
            let mut hash = Sha256::new();
            std::io::copy(&mut file, &mut hash).map_err(storage)?;
            Ok(format!("{:x}", hash.finalize()))
        };
        let worker = installed("route-trial")?;
        self.versions
            .insert(self.judge.clone(), installed("studio-dispatch")?);
        if !self.competitor.is_empty() {
            self.versions
                .insert(self.competitor.clone(), installed("hgs")?);
        }
        for name in std::iter::once(&self.baseline).chain(&self.variants) {
            let file = format!("{name}.study.toml");
            let digest = manifest[&file]
                .as_str()
                .filter(|_| self.files.contains(&file))
                .ok_or_else(|| bad(format!("Select {file} as an algorithm")))?;
            self.versions.insert(
                name.clone(),
                format!("{:x}", Sha256::digest(format!("{worker}:{digest}"))),
            );
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Budget {
    trial_ms: u64,
    watchdog_ms: Option<u64>,
    wall_ms: u64,
    cpu_ms: u64,
    threads: u32,
    memory_mib: u64,
    disk_mib: u64,
}

// Old projects carried agent settings in the study. Strip them from editable
// copies only; saved reviews and historical evidence keep their original hashes.
fn solver_contract(mut input: Value) -> Value {
    if let Some(fields) = input.as_object_mut() {
        fields.remove("custodian");
        fields.entry("holdout").or_insert_with(|| json!([]));
        if let Some(budget) = fields.get_mut("budget").and_then(Value::as_object_mut) {
            budget.remove("model_calls");
            budget.remove("tool_calls");
        }
    }
    input
}

fn bad(message: impl Into<String>) -> ServiceError {
    ServiceError::new("invalid_study", message)
}
fn sha(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

impl Service {
    // Read-only support for reports saved by earlier versions.
    #[cfg(target_os = "linux")]
    pub(super) fn returned(&self, selection: &str) -> Result<Option<Value>> {
        let key:Option<String>=self.conn.query_row("SELECT json_extract(response,'$.artifact') FROM receipts WHERE json_extract(response,'$.state')='holdout_received' AND json_extract(response,'$.selection')=?1 LIMIT 1",[selection],|r|r.get(0)).optional()?;
        key.map(|id| self.record(&id)).transpose()
    }

    // Every project and prior revision shares the same readable artifact store.
    // Check membership by digest without retrieving any holdout bytes.
    fn holdout_exposed(&self, contract: &Value) -> Result<bool> {
        let mut known = self
            .conn
            .prepare_cached("SELECT EXISTS(SELECT 1 FROM artifacts WHERE sha256=?1)")?;
        for entry in contract["holdout"].as_array().ok_or_else(stale)? {
            let id = entry.as_str().filter(|id| sha(id)).ok_or_else(stale)?;
            if known.query_row([id], |row| row.get::<_, bool>(0))?
                || self
                    .artifacts
                    .contains(id)
                    .map_err(|e| ServiceError::new("storage", e.to_string()))?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    // Derived from verified bytes, outside the review hash so existing frozen
    // plans retain their identity. Sealed data is never opened for estimation.
    fn study_capacity(&self, record: &Value) -> Result<Value> {
        let b: Budget =
            serde_json::from_value(solver_contract(record["contract"].clone())["budget"].take())
                .map_err(|e| bad(e.to_string()))?;
        let bytes = |mib: u64| {
            mib.checked_mul(1 << 20)
                .filter(|&n| n <= i64::MAX as u64)
                .ok_or_else(|| bad("Resource limit exceeds the supported byte range"))
        };
        let disk = bytes(b.disk_mib)?;
        let memory = bytes(b.memory_mib)?;
        let mut input_bytes = 0u64;
        for digest in record["inputs"].as_object().ok_or_else(stale)?.values() {
            let size = self
                .verified_bytes(digest.as_str().ok_or_else(stale)?)?
                .len();
            input_bytes = input_bytes.checked_add(size as u64).ok_or_else(stale)?;
        }
        let remaining = disk.checked_sub(input_bytes).filter(|&n| n > 0)
            .ok_or_else(|| bad(format!("Selected inputs use {input_bytes} bytes. Raise the disk limit above this or exclude files.")))?;
        #[cfg(target_os = "linux")]
        let reserve = crate::trial::disk::Disk::for_path(
            std::path::Path::new(self.conn.path().ok_or_else(stale)?),
            remaining,
        )
        .map_err(|e| bad(e.to_string()))?
        .reserve;
        #[cfg(not(target_os = "linux"))]
        let reserve = 0u64;
        let total = record["trials"].as_u64().ok_or_else(stale)?;
        let mut count = b
            .wall_ms
            .min(b.cpu_ms)
            .checked_div(b.watchdog_ms.unwrap_or(b.trial_ms))
            .ok_or_else(stale)?
            .min(total);
        if record["contract"]["hybrid"] == true {
            let mut remaining_ms = b.wall_ms.min(b.cpu_ms);
            count = 0;
            let contract = &record["contract"];
            let seeds = contract["seeds"].as_array().ok_or_else(stale)?.len();
            let open = record["matrix"].as_array().ok_or_else(stale)?;
            let pooled = open.iter().map(|slot| slot["pool_start"] == true);
            let reserved = (0..record["sealed_trials"].as_u64().unwrap_or(0) as usize)
                .map(|i| i % (2 * seeds) >= seeds);
            for pool_start in pooled.chain(reserved) {
                let cost = b.watchdog_ms.unwrap_or(b.trial_ms) + if pool_start { 1000 } else { 0 };
                let Some(next) = remaining_ms.checked_sub(cost) else {
                    break;
                };
                remaining_ms = next;
                count += 1;
            }
        }
        let limiting = if count == total {
            None
        } else {
            Some(match b.wall_ms.cmp(&b.cpu_ms) {
                std::cmp::Ordering::Less => "wall_ms",
                std::cmp::Ordering::Equal => "both",
                std::cmp::Ordering::Greater => "cpu_ms",
            })
        };
        Ok(
            json!({"input_bytes":input_bytes,"journal_reserve_bytes":reserve,"remaining_disk_bytes":remaining-reserve,
            "memory_bytes":memory,"full_trials":count,"limiting_resource":limiting}),
        )
    }

    pub(super) fn study(&self, cmd: &Command, manifest: &Value) -> Result<Value> {
        #[cfg(target_os = "linux")]
        if cmd.op == "study.findings" {
            return self.findings(cmd);
        }
        if matches!(
            cmd.op.as_str(),
            "study.sources"
                | "study.select"
                | "study.compare"
                | "study.plan"
                | "study.findings"
                | "study.save_finding"
                | "study.export"
        ) {
            let files = manifest.as_object().ok_or_else(stale)?;
            let mut draft = Value::Null;
            if let Some(key) = files.get("experiment.study.json").and_then(Value::as_str) {
                let bytes = self.verified_bytes(key)?;
                if bytes.len() > 262144 {
                    return Err(bad("Investigation draft exceeds 256 KiB"));
                }
                draft = serde_json::from_slice(&bytes)
                    .map_err(|e| bad(format!("experiment.study.json: {e}")))?;
                draft = solver_contract(draft);
                serde_json::from_value::<Contract>(draft.clone())
                    .map_err(|e| bad(format!("experiment.study.json: {e}")))?;
            }
            let latest = self
                .conn
                .query_row(
                    "SELECT json_extract(response,'$.artifact') FROM receipts
                 WHERE project_id=?1 AND json_extract(response,'$.state')='frozen'
                 AND json_extract(response,'$.revision')=?2 ORDER BY rowid DESC LIMIT 1",
                    params![
                        cmd.project.as_ref().ok_or_else(stale)?.as_str(),
                        cmd.expected_revision.as_ref().ok_or_else(stale)?.as_str()
                    ],
                    |row| row.get::<_, String>(0),
                )
                .optional()?;
            let mut frozen = Value::Null;
            if let Some(key) = latest {
                let record = self.record(&key)?;
                if record["schema"] != "studio-study/1"
                    || record["project"] != json!(cmd.project)
                    || record["revision"] != json!(cmd.expected_revision)
                {
                    return Err(stale());
                }
                frozen = json!({"review":key,"study":record,"capacity":self.study_capacity(&record)?,
                    "holdout_exposed":self.holdout_exposed(&record["contract"])?});
                #[cfg(target_os = "linux")]
                {
                    frozen["execution"] = self.studies.status(&key);
                    frozen["selection"] = self.selection(&key)?;
                    let mut scheduled = record.clone();
                    let selected = frozen["selection"]["artifact"]
                        .as_str()
                        .map(|id| self.record(id))
                        .transpose()?;
                    if let Some(plan) = &selected {
                        if plan["review"] != key {
                            return Err(stale());
                        }
                        scheduled["matrix"]
                            .as_array_mut()
                            .ok_or_else(stale)?
                            .extend(plan["matrix"].as_array().ok_or_else(stale)?.iter().cloned());
                    }
                    let (mut coverage, remaining) = self.study_coverage(&key, &scheduled)?;
                    frozen["usage"] = json!({"valid":coverage["valid"],"attempted":coverage["attempted"],
                        "cpu_us":(["measured_cpu_us","staging_cpu_us","judge_cpu_us"].iter().filter_map(|field|coverage[*field].as_u64()).sum::<u64>()),
                        "missing_cpu":coverage["missing_cpu"],"pending_stage":coverage["pending_stage"],"pending_check":coverage["pending_check"]});
                    if let Some(plan) = selected {
                        let open = self.record(plan["evidence"].as_str().ok_or_else(stale)?)?;
                        let count = record["matrix"].as_array().ok_or_else(stale)?.len();
                        let all = coverage["rows"].as_array_mut().ok_or_else(stale)?;
                        if all.get(..count) != open["rows"].as_array().map(Vec::as_slice) {
                            return Err(stale());
                        }
                        let rows = all.split_off(count);
                        let valid = rows.iter().filter(|r| r["state"] == "valid").count();
                        frozen["reserved"] = json!({"matrix":plan["matrix"],"next":count+rows.len()+1,
                            "attempted":rows.len(),"valid":valid,"remaining":coverage["remaining_open"],
                            "rows":rows,"closed":coverage["closed"],"exhausted":coverage["exhausted"]});
                        coverage = open;
                    }
                    frozen["coverage"] = coverage;
                    if record["sealed_trials"] != 0 {
                        frozen["holdout_budget"] = remaining;
                    }
                    if let Some(id) = frozen["selection"]["artifact"].as_str()
                        && let Some(report) = self.returned(id)?
                    {
                        frozen["holdout_result"] = json!({"verified_sender":false,"report":report});
                    }
                }
            }
            #[cfg(target_os = "linux")]
            if cmd.op == "study.compare" {
                return self.report(cmd, &frozen);
            }
            #[cfg(target_os = "linux")]
            if cmd.op == "study.plan" {
                return self.study_plan(cmd, &frozen);
            }
            #[cfg(target_os = "linux")]
            if cmd.op == "study.export" {
                return self.export_report(cmd, &frozen);
            }
            #[cfg(target_os = "linux")]
            if cmd.op == "study.save_finding" {
                return self.save_finding(cmd, &frozen);
            }
            #[cfg(target_os = "linux")]
            if cmd.op == "study.select" {
                return self.freeze_candidate(cmd, &frozen);
            }
            let editable = frozen
                .get("study")
                .map(|study| solver_contract(study["contract"].clone()));
            return Ok(
                json!({"ok":true,"editable":editable,"revision":cmd.expected_revision,"files":files.keys().collect::<Vec<_>>(),"draft":draft,"frozen":frozen}),
            );
        }
        let mut input = solver_contract(cmd.args["contract"].clone());
        let mut c: Contract =
            serde_json::from_value(input.clone()).map_err(|e| bad(e.to_string()))?;
        if c.training.is_empty() || c.variants.is_empty() {
            return Err(bad("Select at least one case and a variant to compare"));
        }
        if c.hybrid && (!c.competitor.is_empty() || !(2..=32).contains(&c.seeds.len())) {
            return Err(bad(
                "Route pooling requires a construction baseline, 2–32 seeds and no external competitor",
            ));
        }
        if c.seeds.is_empty() || c.seeds.iter().collect::<BTreeSet<_>>().len() != c.seeds.len() {
            return Err(bad("Use one or more distinct paired seeds"));
        }
        if !c.holdout.is_empty()
            && (c.guard_median == Some(false)
                || c.interval == Some(false)
                || c.protected.is_empty()
                || c.seeds.len() < 5)
        {
            return Err(bad(
                "Reserved evaluations require protected cases, median checks, intervals and at least five seeds",
            ));
        }
        if c.versions.is_empty() {
            c.capture(manifest)?;
            input["versions"] = json!(c.versions);
        }
        let b = &c.budget;
        if b.threads != 1
            || b.watchdog_ms
                .is_some_and(|ms| ms < b.trial_ms || ms > b.wall_ms.min(b.cpu_ms))
            || [b.trial_ms, b.wall_ms, b.cpu_ms, b.memory_mib, b.disk_mib].contains(&0)
            || b.trial_ms > b.wall_ms.min(b.cpu_ms)
            || b.wall_ms > 604800000
            || b.cpu_ms > 604800000
        {
            return Err(bad(
                "Specify positive limits, one worker and at most seven days per investigation",
            ));
        }
        let mut arms: Vec<_> = c.references().collect();
        arms.extend(&c.variants);
        let mut identities = BTreeSet::new();
        for name in arms.iter().copied().chain([&c.judge]) {
            let version = c
                .versions
                .get(name)
                .ok_or_else(|| bad(format!("Missing build digest for {name}")))?;
            if name.trim().is_empty() || !sha(version) || !identities.insert(version) {
                return Err(bad(
                    "Use distinct SHA-256 identities for the judge and each build",
                ));
            }
        }
        if identities.len() != c.versions.len() {
            return Err(bad("Unexpected build identity"));
        }
        let sealed = c.holdout.len() * (c.references().count() + 1) * c.seeds.len();
        let rows = (c.training.len() + c.protected.len()) * arms.len() * c.seeds.len() + sealed;
        if rows > 10000 {
            return Err(bad("The investigation exceeds 10,000 trials"));
        }
        let mut inputs = BTreeMap::new();
        let mut cases = BTreeSet::new();
        for name in c.training.iter().chain(&c.protected).chain(&c.files) {
            let digest = manifest[name]
                .as_str()
                .ok_or_else(|| bad(format!("No snapshot for {name}")))?;
            if inputs.insert(name, digest).is_some() {
                return Err(bad("Repeated file or dataset"));
            }
            if !c.files.contains(name) && !cases.insert(digest) {
                return Err(bad("Duplicate case content across splits"));
            }
        }
        let exposed: BTreeSet<_> = manifest
            .as_object()
            .ok_or_else(stale)?
            .values()
            .filter_map(Value::as_str)
            .collect();
        for id in &c.holdout {
            if !sha(id)
                || identities.contains(id)
                || exposed.contains(id.as_str())
                || !cases.insert(id)
            {
                return Err(bad(
                    "Holdouts require unique sealed digests outside this project",
                ));
            }
        }
        if self.holdout_exposed(&input)? {
            return Err(bad(
                "A holdout was already imported into Studio. Use a new sealed case.",
            ));
        }
        let mut matrix = Vec::with_capacity(rows);
        for (split, group) in [("training", &c.training), ("protected", &c.protected)] {
            for (case_index, case) in group.iter().enumerate() {
                if c.hybrid {
                    for arm in std::iter::once(&c.baseline).chain(&c.variants) {
                        for seed in &c.seeds {
                            matrix.push(json!({"split":split,"case":case,"seed":seed,"arm":arm,"pool_start":arm!=&c.baseline}));
                        }
                    }
                    continue;
                }
                for (i, seed) in c.seeds.iter().enumerate() {
                    for j in 0..arms.len() {
                        let arm = arms[(i + j + case_index) % arms.len()];
                        matrix.push(json!({"split":split,"case":case,"seed":seed,"arm":arm}));
                    }
                }
            }
        }
        let master_ms = if c.hybrid {
            let improvements = matrix
                .iter()
                .filter(|slot| slot["pool_start"] == true)
                .count();
            (improvements + sealed / 2) as u64 * 1000
        } else {
            0
        };
        let nominal_ms = rows as u64 * b.trial_ms + master_ms;
        let record = json!({"schema":"studio-study/1","project":cmd.project,"revision":cmd.expected_revision,"contract":input,"inputs":inputs,"matrix":matrix,"sealed_trials":sealed,"trials":rows,"nominal_ms":nominal_ms,"fits_before_overhead":nominal_ms<=b.wall_ms.min(b.cpu_ms),"promotion":{"paired_seeds":c.seeds.len(),"no_feasibility_loss":true,"no_protected_median_loss":c.guard_median.unwrap_or(true),"positive_family_median":true,"held_out_instance_bootstrap":c.interval.unwrap_or(true).then_some(0.95)}});
        let capacity = self.study_capacity(&record)?;
        let review = format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&record).map_err(storage)?)
        );
        if cmd.op == "study.preview" {
            return Ok(json!({"ok":true,"review":review,"study":record,"capacity":capacity}));
        }
        if cmd.args["review"] != review {
            return Err(stale());
        }
        let artifact = self.save_record(&record)?;
        Ok(
            json!({"ok":true,"artifact":artifact,"revision":cmd.expected_revision,"trials":rows,"state":"frozen"}),
        )
    }
}
