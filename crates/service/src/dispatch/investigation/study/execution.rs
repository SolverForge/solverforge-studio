//! Local trial execution. Executable paths come from the trusted host,
//! never from a project file, model response or investigation command.
mod master;
use super::*;
use crate::trial::TrialBudget;
use std::{
    fs::File,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

type PreparedTrial = Box<dyn FnOnce(&AtomicBool) -> Result<Value> + Send>;
struct Scratch(PathBuf);
impl Scratch {
    // Cover staging and judging too: neither phase necessarily owns a trial
    // journal yet. A second opener must leave a live owner's files alone.
    fn lock(path: &Path) -> std::io::Result<File> {
        use std::os::unix::fs::OpenOptionsExt;
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(path.with_extension("lock"))?;
        file.try_lock().map_err(std::io::Error::from)?;
        Ok(file)
    }

    fn clean(path: &Path) -> std::io::Result<()> {
        if path.is_symlink() {
            return Err(std::io::Error::other("Unexpected scratch symlink"));
        }
        for name in [
            "worker",
            "competitor",
            "judge",
            "trial.toml",
            "case.vrp",
            "input",
            "plan",
            "verdict",
        ] {
            match std::fs::remove_file(path.join(name)) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                result => result?,
            }
        }
        std::fs::remove_dir(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = Self::clean(&self.0);
    }
}

fn charge(left: &mut u64, bytes: usize) -> Result<()> {
    *left = left
        .checked_sub(bytes as u64)
        .filter(|n| *n > 0)
        .ok_or_else(|| bad("Study disk limit reached while staging files"))?;
    Ok(())
}

fn write_scratch(path: &Path, data: &[u8], left: &mut u64) -> Result<()> {
    charge(left, data.len())?;
    std::fs::write(path, data).map_err(storage)
}

fn pin(
    source: &Path,
    target: &Path,
    left: &mut u64,
    check: &dyn Fn() -> std::io::Result<()>,
) -> Result<String> {
    use std::{
        io::{Read, Write},
        os::unix::fs::OpenOptionsExt,
    };
    let mut input = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(source)
        .map_err(storage)?;
    if !input.metadata().map_err(storage)?.is_file() {
        return Err(bad("Expected a regular study file"));
    }
    let mut output = File::options()
        .create_new(true)
        .write(true)
        .mode(if target.ends_with("case.vrp") {
            0o600
        } else {
            0o700
        })
        .open(target)
        .map_err(storage)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 128 * 1024];
    loop {
        check().map_err(storage)?;
        let n = input.read(&mut buffer).map_err(storage)?;
        if n == 0 {
            break;
        }
        charge(left, n)?;
        output.write_all(&buffer[..n]).map_err(storage)?;
        hash.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

impl Service {
    pub(crate) fn recover_studies(&self) -> Result<()> {
        // Only a recorded freeze grants authority to reconcile a unit. Never
        // discover workers by scanning arbitrary files in a project folder.
        let mut query=self.conn.prepare("SELECT DISTINCT json_extract(response,'$.artifact') FROM receipts WHERE json_extract(response,'$.state')='frozen' AND json_type(response,'$.artifact')='text'")?;
        for key in query.query_map([], |row| row.get::<_, String>(0))? {
            let key = key?;
            if !sha(&key) {
                continue;
            }
            let path = self.trial_path(&key)?;
            let scratch = path.with_extension("work");
            if !path.exists() && !scratch.exists() {
                continue;
            }
            let _guard = match Scratch::lock(&path) {
                Ok(guard) => guard,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
                Err(e) => {
                    eprintln!("studio-service: cannot lock study {key}: {e}");
                    continue;
                }
            };
            if let Err(error) = TrialBudget::recover_study(&path, &key) {
                // A failed reconciliation must not lock users out of unrelated projects.
                eprintln!("studio-service: cannot reconcile study {key}: {error}");
            } else if scratch.exists()
                && let Err(error) = Scratch::clean(&scratch)
            {
                eprintln!("studio-service: cannot clear study scratch {key}: {error}");
            }
        }
        Ok(())
    }

    pub(super) fn trial_path(&self, key: &str) -> Result<PathBuf> {
        if !sha(key) {
            return Err(stale());
        }
        let parent = Path::new(self.conn.path().ok_or_else(stale)?)
            .parent()
            .ok_or_else(stale)?;
        Ok(parent.join("investigations").join(format!("{key}.db")))
    }

    pub(super) fn study_coverage(&self, key: &str, record: &Value) -> Result<(Value, Value)> {
        TrialBudget::coverage(&self.trial_path(key)?, key, record).map_err(storage)
    }

    /// Run one exact ordinal from a frozen project. The arm pin covers both
    /// executable and configuration, in that order, as lowercase SHA-256 text.
    pub fn run_route_trial(
        &mut self,
        request: &Command,
        worker: &Path,
        judge: &Path,
        core: u32,
        cancel: &AtomicBool,
    ) -> Result<Value> {
        if request.op != "study.trial" {
            return Err(bad("Expected a study.trial command"));
        }
        self.prepare_route_trial(request, core, |_| Ok((worker.to_owned(), judge.to_owned())))?(
            cancel,
        )
    }

    pub(crate) fn prepare_route_trial(
        &mut self,
        request: &Command,
        core: u32,
        resolve: impl Fn(bool) -> Result<(PathBuf, PathBuf)>,
    ) -> Result<PreparedTrial> {
        if request.v != 1
            || !matches!(
                request.op.as_str(),
                "study.trial" | "study.run" | "study.evaluate"
            )
        {
            return Err(bad("Expected a study execution command"));
        }
        let key = request.args["review"]
            .as_str()
            .filter(|v| sha(v))
            .ok_or_else(stale)?;
        let ordinal = request.args["ordinal"]
            .as_u64()
            .filter(|n| (1..=10000).contains(n))
            .ok_or_else(stale)? as usize;
        let mut sources = request.clone();
        sources.op = "study.sources".into();
        let mut source = self.investigate(&sources)?;
        let frozen = &source["frozen"];
        if frozen["review"] != key {
            return Err(stale());
        }
        let reserved = request.op == "study.evaluate";
        if reserved {
            let phase = &frozen["reserved"];
            if frozen["holdout_exposed"] != false
                || !frozen["holdout_result"].is_null()
                || phase["next"] != ordinal
                || phase["closed"] != false
                || phase["remaining"] == 0
                || frozen["selection"]["artifact"] != request.args["selection"]
            {
                return Err(bad(
                    "Expected the frozen selection and next unused reserved trial",
                ));
            }
            let slots = phase["matrix"].as_array().ok_or_else(stale)?.clone();
            source["frozen"]["study"]["matrix"]
                .as_array_mut()
                .ok_or_else(stale)?
                .extend(slots);
        } else if frozen["coverage"]["attempted"] != ordinal - 1 {
            return Err(stale());
        }
        let study = &source["frozen"]["study"];
        let matrix = study["matrix"].as_array().ok_or_else(stale)?;
        let end = if request.op == "study.run" || reserved {
            matrix.len()
        } else {
            ordinal
        };
        let selected = matrix
            .get(ordinal - 1..end)
            .filter(|r| !r.is_empty())
            .ok_or_else(|| bad("No open trial at that ordinal"))?;
        let c: Contract =
            serde_json::from_value(solver_contract(study["contract"].clone())).map_err(storage)?;
        let b = &c.budget;
        if !b.trial_ms.is_multiple_of(1000) {
            return Err(bad("Route trials require whole seconds"));
        }
        let path = self.trial_path(key)?;
        let parent = path.parent().ok_or_else(stale)?;
        std::fs::create_dir_all(parent).map_err(storage)?;
        let _guard = Scratch::lock(&path).map_err(storage)?;
        let capacity = &source["frozen"]["capacity"];
        let mut budget = TrialBudget::open_study(
            &path,
            Duration::from_millis(b.wall_ms),
            Duration::from_millis(b.cpu_ms),
            Duration::from_millis(b.watchdog_ms.unwrap_or(b.trial_ms)),
            capacity["memory_bytes"].as_u64().ok_or_else(stale)?,
            (
                capacity["remaining_disk_bytes"]
                    .as_u64()
                    .ok_or_else(stale)?,
                capacity["journal_reserve_bytes"]
                    .as_u64()
                    .ok_or_else(stale)?,
            ),
            core,
        )
        .map_err(storage)?;
        budget.bind(key, ordinal).map_err(storage)?;
        budget.check_admission().map_err(storage)?;
        let scratch = path.with_extension("work");
        std::fs::create_dir(&scratch).map_err(storage)?;
        let dir = Scratch(scratch);
        let solver = dir.0.join("worker");
        let competitor = dir.0.join("competitor");
        let mut configs = BTreeMap::new();
        let mut binaries = BTreeMap::new();
        let mut judge_path = None;
        let toml = dir.0.join("trial.toml");
        let mut left = budget.disk_left();
        let (judge, pinned) = budget
            .stage(ordinal, "builds", |check| -> Result<_> {
                // Verify every participating build before spending the first seed.
                for row in selected {
                    check().map_err(storage)?;
                    let arm = row["arm"].as_str().ok_or_else(stale)?;
                    let hgs = arm == c.competitor;
                    if let std::collections::btree_map::Entry::Vacant(slot) = binaries.entry(hgs) {
                        let (worker, judge) = resolve(hgs)?;
                        judge_path = Some(judge);
                        let exe = if hgs { &competitor } else { &solver };
                        slot.insert(pin(&worker, exe, &mut left, check)?);
                    }
                    let binary = &binaries[&hgs];
                    let pin = c.versions.get(arm).ok_or_else(stale)?;
                    if hgs {
                        if binary != pin {
                            return Err(bad("Competitor build changed"));
                        }
                    } else if !configs.contains_key(arm) {
                        let config = c
                            .files
                            .iter()
                            .filter(|name| name.ends_with(".study.toml"))
                            .find_map(|name| {
                                let id = study["inputs"][name].as_str()?;
                                let combined =
                                    format!("{:x}", Sha256::digest(format!("{binary}:{id}")));
                                (combined == *pin).then_some(id)
                            })
                            .ok_or_else(|| {
                                bad("Worker and allowed configuration do not match the frozen arm")
                            })?;
                        configs.insert(arm.to_owned(), config.to_owned());
                    }
                }
                let judge = judge_path.ok_or_else(stale)?;
                let pinned = dir.0.join("judge");
                let digest = pin(&judge, &pinned, &mut left, check)?;
                if c.versions.get(&c.judge) != Some(&digest) {
                    return Err(bad("Independent judge build changed"));
                }
                Ok((judge, pinned))
            })
            .map_err(storage)??;
        budget
            .reserve_scratch(budget.disk_left() - left)
            .map_err(storage)?;
        budget.check_admission().map_err(storage)?;
        let instance = dir.0.join("case.vrp");
        let input = dir.0.join("input");
        let plan = dir.0.join("plan");
        let verdict = dir.0.join("verdict");
        let artifacts = self.artifacts.clone();
        let key = key.to_owned();
        Ok(Box::new(move |cancel| {
            let (_owner, _scratch) = (_guard, dir);
            let study = &source["frozen"]["study"];
            let b = &c.budget;
            let checker = || {
                let mut command = std::process::Command::new(&pinned);
                command.env_clear();
                // Staging changes $ORIGIN. Resolve HiGHS from the installed judge's directory.
                if let Some(bin) = judge.parent()
                    && bin.join("libhighs.so.1").is_file()
                {
                    command.env("LD_LIBRARY_PATH", bin);
                } else if let Some(paths) = std::env::var_os("LD_LIBRARY_PATH") {
                    command.env("LD_LIBRARY_PATH", paths);
                }
                command
            };
            let load = |id: &str| {
                artifacts
                    .get_verified(id)
                    .map_err(storage)?
                    .ok_or_else(stale)
            };
            for ordinal in ordinal..=end {
                if !budget.can_admit().map_err(storage)? {
                    break;
                }
                let row = &study["matrix"][ordinal - 1];
                let arm = row["arm"].as_str().ok_or_else(stale)?;
                let hgs = arm == c.competitor;
                let seed = serde_json::from_value(row["seed"].clone()).map_err(storage)?;
                let case = row["case"].as_str().ok_or_else(stale)?;
                let mut left = budget.disk_left();
                budget
                    .stage(ordinal, "inputs", |check| -> Result<()> {
                        if reserved {
                            if !sha(case) || !c.holdout.iter().any(|id| id == case) {
                                return Err(stale());
                            }
                            let file = path
                                .parent()
                                .and_then(Path::parent)
                                .ok_or_else(stale)?
                                .join("reserved")
                                .join(format!("{case}.vrp"));
                            if !file.is_file() {
                                return Err(bad(format!(
                                    "Missing reserved/{case}.vrp in the Studio data directory"
                                )));
                            }
                            if pin(&file, &instance, &mut left, check)? != case {
                                return Err(bad("Reserved case differs from the frozen digest"));
                            }
                        } else {
                            write_scratch(
                                &instance,
                                &load(study["inputs"][case].as_str().ok_or_else(stale)?)?,
                                &mut left,
                            )?;
                        }
                        if !hgs {
                            write_scratch(
                                &toml,
                                &load(configs.get(arm).ok_or_else(stale)?)?,
                                &mut left,
                            )?;
                        }
                        Ok(())
                    })
                    .map_err(storage)??;
                let mut temporary = budget.disk_left() - left;
                budget.reserve_scratch(temporary).map_err(storage)?;
                if !budget.can_admit().map_err(storage)? {
                    break;
                }
                let mut prepare = checker();
                prepare.arg(&instance);
                let pool = if row["pool_start"] == true {
                    Some(master::Pool::prepare(
                        &mut budget,
                        ordinal,
                        study,
                        &path,
                        &mut prepare,
                    )?)
                } else {
                    prepare.args(["routes", "input"]);
                    None
                };
                let prepared = budget
                    .check_case(
                        ordinal,
                        if pool.is_some() { "master" } else { "input" },
                        &mut prepare,
                        File::create(&input).map_err(storage)?,
                        cancel,
                    )
                    .map_err(storage)?;
                if !prepared && cancel.load(std::sync::atomic::Ordering::Acquire) {
                    break;
                }
                if !prepared {
                    if pool.is_some() {
                        return Err(bad(
                            "Restricted master failed; checked baseline plans are preserved",
                        ));
                    }
                    return Err(bad("Judge could not decode the frozen case"));
                }
                let master = pool
                    .map(|pool| pool.finish(&mut budget, ordinal, &input))
                    .transpose()?;
                if !budget.can_admit().map_err(storage)? {
                    break;
                }
                let converted = input.metadata().map_err(storage)?.len();
                budget.reserve_scratch(converted).map_err(storage)?;
                temporary += converted;
                let attempt = if hgs {
                    let data: Value = serde_json::from_reader(File::open(&input).map_err(storage)?)
                        .map_err(storage)?;
                    let fleet = data["nodes"]
                        .as_array()
                        .and_then(|nodes| nodes.len().checked_sub(1))
                        .ok_or_else(stale)?;
                    budget.run_hgs(
                        &competitor,
                        &instance,
                        fleet,
                        seed,
                        b.trial_ms / 1000,
                        cancel,
                    )
                } else {
                    budget.run(
                        &solver,
                        &toml,
                        File::open(&input).map_err(storage)?,
                        seed,
                        b.trial_ms / 1000,
                        cancel,
                    )
                }
                .map_err(storage)?;
                std::fs::remove_file(&input).map_err(storage)?;
                if !hgs {
                    std::fs::remove_file(&toml).map_err(storage)?;
                }
                let case_bytes = instance.metadata().map_err(storage)?.len();
                budget.release_scratch(temporary - case_bytes);
                if let Some(output) = attempt.output {
                    if let Some(record) = master {
                        budget.record_master(ordinal, &record).map_err(storage)?;
                        if !master::consumed(&record, &output) {
                            budget.judged(ordinal, None).map_err(storage)?;
                            return Err(bad(
                                "Improvement did not consume or preserve the checked pool solution",
                            ));
                        }
                    }
                    let mut left = budget.disk_left();
                    let op = budget
                        .stage(ordinal, "plan", |_| -> Result<_> {
                            let op = if hgs {
                                write_scratch(
                                    &plan,
                                    output.as_str().ok_or_else(stale)?.as_bytes(),
                                    &mut left,
                                )?;
                                "decode"
                            } else {
                                write_scratch(
                                    &plan,
                                    &serde_json::to_vec(&output).map_err(storage)?,
                                    &mut left,
                                )?;
                                if output.get("snapshots").is_some() {
                                    "check-trace"
                                } else {
                                    "check"
                                }
                            };
                            Ok(op)
                        })
                        .map_err(storage)??;
                    let plan_bytes = budget.disk_left() - left;
                    budget.reserve_scratch(plan_bytes).map_err(storage)?;
                    let checked = budget
                        .check_case(
                            ordinal,
                            op,
                            checker().arg(&instance).args(["routes", op]).arg(&plan),
                            File::create(&verdict).map_err(storage)?,
                            cancel,
                        )
                        .map_err(storage)?;
                    if !checked && cancel.load(std::sync::atomic::Ordering::Acquire) {
                        break;
                    }
                    if checked {
                        let result: Value =
                            serde_json::from_reader(File::open(&verdict).map_err(storage)?)
                                .map_err(storage)?;
                        let cost = result["cost"].as_i64().ok_or_else(stale)?;
                        budget.judged(ordinal, Some(cost)).map_err(storage)?;
                        std::fs::remove_file(&verdict).map_err(storage)?;
                        std::fs::remove_file(&plan).map_err(storage)?;
                        budget.release_scratch(plan_bytes);
                    } else {
                        return Err(ServiceError::new(
                            "judge_unknown",
                            "Independent check failed; the trial remains unjudged",
                        ));
                    }
                }
                std::fs::remove_file(&instance).map_err(storage)?;
                budget.release_scratch(case_bytes);
                if matches!(attempt.state, "cancelled" | "output_limit" | "unaccounted") {
                    break;
                }
            }
            TrialBudget::coverage(&path, &key, study)
                .map(|(coverage, _)| coverage)
                .map_err(storage)
        }))
    }
}
