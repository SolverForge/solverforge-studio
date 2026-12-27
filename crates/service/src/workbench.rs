//! The model engine (`engine/`): one JSON request on stdin, JSON Lines events on stdout, exit
//! code 0 on success. This module drives that process and keeps the run
//! state the S04 operations answer from. Engine semantics are upstream's;
//! nothing here reformulates a model or re-scores a plan.

mod budget;
mod custom;
mod datasets;
mod demo_roads;
mod dependencies;
mod drafts;
mod experiments;
pub(crate) mod guards;
mod handoff;
mod insight;
mod map_transfer;
mod maps;
mod patching;
mod problems;
mod profiles;
mod projection;
mod ranking;
mod report;
mod settings;
mod streets;
mod tables;
pub(crate) mod tiles;
mod trends;
mod variant_check;
mod watch;

use crate::dispatch::{Command, Service, ServiceError, now};
use crate::limits::Allocation;
use crate::preferences::road_network_block;
use rusqlite::{OptionalExtension, params};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The engine's version (engine/ORIGIN.md).
const ENGINE_VERSION: &str = "0.3.0";
const DESCRIBE_TIMEOUT: Duration = Duration::from_secs(60);
const EVALUATE_TIMEOUT: Duration = Duration::from_secs(300);

/// The solve queue: every run in flight, keyed by run id, and how many
/// solves may run at once. Writing the cancel control line to a solving
/// engine asks it to stop and still emit its best plan; the run worker drops
/// the job, closing the pipe, when the run ends, then starts the next.
pub struct Queue {
    jobs: Mutex<HashMap<String, Job>>,
    maps: map_transfer::State,
    tile_readers: Arc<()>,
    /// Serializes claiming: the active count and the claim stay consistent.
    claim: Mutex<()>,
    /// Parallel solves; 0 delegates to upstream's automatic policy.
    parallel: std::sync::atomic::AtomicUsize,
}

impl Queue {
    fn reserve(&self, solve: &Value) -> Result<Option<Allocation>, ServiceError> {
        let busy = self
            .jobs
            .lock()
            .unwrap()
            .values()
            .flat_map(|job| job.cores.iter().copied())
            .collect::<Vec<_>>();
        Allocation::reserve(solve, &busy)
    }

    fn immediate(&self, solve: &Value) -> Result<Allocation, ServiceError> {
        self.reserve(solve)?
            .ok_or_else(|| ServiceError::new("busy", "No free cores for evaluation"))
    }

    pub fn new(parallel: usize) -> Arc<Self> {
        Arc::new(Self {
            jobs: Mutex::new(HashMap::new()),
            maps: Default::default(),
            tile_readers: Arc::new(()),
            claim: Mutex::new(()),
            parallel: parallel.into(),
        })
    }

    /// The parallel-solves setting; 0 restores the automatic policy. Runs
    /// already solving finish; new claims respect the new limit.
    pub fn set_parallel(&self, parallel: usize) {
        self.parallel
            .store(parallel, std::sync::atomic::Ordering::Relaxed);
    }

    /// Use the same CPU set as the allocator. A run reserving several cores
    /// leaves fewer cores for the next claim, regardless of the slot limit.
    pub fn slots(&self) -> usize {
        let parallel = self.parallel.load(std::sync::atomic::Ordering::Relaxed);
        let cpus = Allocation::available().map_or(1, |set| set.len());
        let capacity = std::thread::available_parallelism()
            .map_or(cpus, usize::from)
            .min(cpus);
        if parallel == 0 {
            capacity
        } else {
            parallel.min(capacity)
        }
    }
}

fn engine_path(_conn: &rusqlite::Connection) -> Result<PathBuf, ServiceError> {
    if let Some(path) = std::env::var_os("STUDIO_WORKBENCH_ENGINE") {
        let path = PathBuf::from(path);
        return path.is_file().then_some(path).ok_or_else(engine_missing);
    }
    let exe = std::env::current_exe().map_err(|_| engine_missing())?;
    let sibling = exe.with_file_name(format!(
        "solverforge-workbench{}",
        std::env::consts::EXE_SUFFIX
    ));
    sibling
        .is_file()
        .then_some(sibling)
        .ok_or_else(engine_missing)
}

fn engine_missing() -> ServiceError {
    ServiceError::new(
        "engine_missing",
        "The model engine is missing from this installation. Reinstall Studio or set STUDIO_WORKBENCH_ENGINE",
    )
}

fn invalid_argument(what: &str) -> ServiceError {
    ServiceError::new("invalid_argument", format!("Expected {what}"))
}

fn spawn_engine(exe: &Path, args: &[&str]) -> Result<Child, ServiceError> {
    let mut command = crate::process::background(exe);
    command
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    // Engines start without the caller's secrets (catalog behavior
    // `engine_install`); Windows still needs its system root.
    command.env_clear();
    #[cfg(windows)]
    for key in ["SystemRoot", "WINDIR"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    command.spawn().map_err(|_| engine_missing())
}

const MAX_OUTPUT_BYTES: u64 = 256 * 1024 * 1024;

/// Bound the read itself, including model console noise and unterminated lines.
/// Synchronous replies share one budget. Streaming solves retain one event at a time.
fn read_events(
    stdout: impl Read,
    budget: u64,
    streaming: bool,
    mut accept: impl FnMut(Value, u64) -> Result<(), ServiceError>,
) -> Result<(), ServiceError> {
    let mut reader = BufReader::new(stdout);
    let mut remaining = budget;
    let mut line = Vec::new();
    loop {
        line.clear();
        let bytes = reader
            .by_ref()
            .take(remaining + 1)
            .read_until(b'\n', &mut line)
            .map_err(|e| ServiceError::new("engine_io", e.to_string()))? as u64;
        if bytes == 0 {
            return Ok(());
        }
        if bytes > remaining {
            return Err(ServiceError::new(
                "engine_output_too_large",
                "the engine's answer exceeded the size limit",
            ));
        }
        if !streaming {
            remaining -= bytes;
        }
        if let Ok(value) = serde_json::from_slice::<Value>(&line)
            && value.get("event").is_some_and(Value::is_string)
        {
            accept(value, bytes)?;
        }
    }
}

fn write_request(stdin: &mut ChildStdin, request: &Value) -> Result<(), ServiceError> {
    writeln!(stdin, "{request}")
        .and_then(|_| stdin.flush())
        .map_err(|error| {
            ServiceError::new(
                "engine_failed",
                format!("Could not write the request to the engine: {error}"),
            )
        })
}

struct EngineRun {
    events: Vec<Value>,
}

impl EngineRun {
    fn event(&self, name: &str) -> Option<&Value> {
        self.events.iter().find(|e| e["event"] == *name)
    }

    /// The engine refuses with an `error` event whose code is stable;
    /// service refusals keep it so callers can act on it.
    fn refusal(&self) -> Option<ServiceError> {
        let detail = &self.event("error")?["error"];
        Some(ServiceError::new(
            detail["code"].as_str().unwrap_or("engine_error"),
            detail["message"].as_str().unwrap_or("engine refused"),
        ))
    }
}

/// One engine invocation, waited on with a wall clock. The child is killed
/// past the deadline so a wedged engine cannot hold a service command.
fn run_sync(
    exe: &Path,
    args: &[&str],
    request: Option<&Value>,
    timeout: Duration,
) -> Result<EngineRun, ServiceError> {
    let child = spawn_engine(exe, args)?;
    #[cfg(target_os = "macos")]
    let child = crate::limits::Worker::from(child);
    collect_engine(child, request, timeout)
}

fn collect_engine(
    mut child: crate::limits::Worker,
    request: Option<&Value>,
    timeout: Duration,
) -> Result<EngineRun, ServiceError> {
    let mut stdin = child.stdin.take().ok_or_else(engine_missing)?;
    let stdout = child.stdout.take().ok_or_else(engine_missing)?;
    let start = Instant::now();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut events = Vec::new();
        let result = read_events(stdout, MAX_OUTPUT_BYTES, false, |e, _| {
            events.push(e);
            Ok(())
        });
        let _ = send.send(result.map(|()| events));
    });
    // Drain stdout while sending the plan. A worker can print before reading stdin.
    let (events, code) = std::thread::scope(|scope| {
        // EOF cancels a solve. Keep its control pipe open until the worker exits.
        let writer = scope.spawn(|| {
            if let Some(request) = request {
                write_request(&mut stdin, request)?;
            }
            Ok::<_, ServiceError>(())
        });
        let result = receive.recv_timeout(timeout).unwrap_or_else(|err| {
            Err(match err {
                std::sync::mpsc::RecvTimeoutError::Timeout => {
                    ServiceError::new("engine_timeout", "The engine did not answer in time")
                }
                std::sync::mpsc::RecvTimeoutError::Disconnected => {
                    ServiceError::new("engine_io", "engine reader stopped")
                }
            })
        });
        if result.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let events = result?;
        let code = poll_exit(|| child.try_wait(), timeout.saturating_sub(start.elapsed()))
            .inspect_err(|_| {
                let _ = child.kill();
                let _ = child.wait();
            })?;
        writer
            .join()
            .map_err(|_| ServiceError::new("engine_io", "The engine request writer stopped"))??;
        Ok::<_, ServiceError>((events, code))
    })?;
    let run = EngineRun { events };
    if code != 0 && run.event("error").is_none() {
        return Err(ServiceError::new("engine_failed", "the engine failed"));
    }
    Ok(run)
}

/// The engine that runs `model`: a custom model's own build, else the
/// stock engine.
fn engine_for(conn: &rusqlite::Connection, model: &str) -> Result<PathBuf, ServiceError> {
    let custom: Option<String> = conn
        .query_row(
            "SELECT engine FROM wb_models WHERE id=?1",
            params![model],
            |r| r.get(0),
        )
        .optional()?;
    match custom {
        Some(engine) => {
            let path = PathBuf::from(engine);
            if path.is_file() {
                Ok(path)
            } else {
                Err(ServiceError::new(
                    "engine_missing",
                    format!("the engine of {model} is missing; register it again"),
                ))
            }
        }
        None => engine_path(conn),
    }
}

/// One engine request: its answer (the last event) or the engine's own
/// refusal with every detail it gave, such as a dataset's issues.
fn engine_reply(
    exe: &Path,
    request: &Value,
    timeout: Duration,
) -> Result<Result<Value, Value>, ServiceError> {
    let mut run = run_sync(exe, &[], Some(request), timeout)?;
    if let Some(error) = run.event("error") {
        return Ok(Err(error["error"].clone()));
    }
    run.events
        .pop()
        .map(Ok)
        .ok_or_else(|| ServiceError::new("engine_failed", "the engine answered nothing"))
}

/// One engine request answered by its last event; a refusal is the error.
fn engine_answer(exe: &Path, request: &Value, timeout: Duration) -> Result<Value, ServiceError> {
    engine_reply(exe, request, timeout)?.map_err(|error| {
        ServiceError::new(
            error["code"].as_str().unwrap_or("engine_error"),
            error["message"].as_str().unwrap_or("engine refused"),
        )
    })
}

pub(crate) fn wait_for(child: &mut Child, timeout: Duration) -> Result<i32, ServiceError> {
    poll_exit(|| child.try_wait(), timeout).inspect_err(|_| {
        let _ = child.kill();
        let _ = child.wait();
    })
}

fn poll_exit(
    mut poll: impl FnMut() -> std::io::Result<Option<std::process::ExitStatus>>,
    timeout: Duration,
) -> Result<i32, ServiceError> {
    let start = Instant::now();
    loop {
        match poll() {
            Ok(Some(code)) => return Ok(code.code().unwrap_or(1)),
            Ok(None) => {
                if start.elapsed() > timeout {
                    return Err(ServiceError::new(
                        "engine_timeout",
                        "The engine did not answer in time",
                    ));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(ServiceError::new("engine_io", e.to_string())),
        }
    }
}

fn stock_version(exe: &Path) -> Result<Value, ServiceError> {
    let run = run_sync(exe, &["--version"], None, DESCRIBE_TIMEOUT)?;
    if let Some(error) = run.refusal() {
        return Err(error);
    }
    let version = run.event("version").ok_or_else(|| {
        ServiceError::new("not_installed", "the engine did not report its version")
    })?;
    let reported = version["version"]
        .as_str()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| ServiceError::new("engine_failed", "invalid engine version"))?;
    // Explicit overrides may supply a compatible host with a different release.
    if reported != ENGINE_VERSION && std::env::var_os("STUDIO_WORKBENCH_ENGINE").is_none() {
        return Err(ServiceError::new(
            "engine_version_mismatch",
            format!(
                "Expected Workbench {ENGINE_VERSION}, got {}",
                version["version"]
            ),
        ));
    }
    if !version["models"].as_array().is_some_and(|models| {
        !models.is_empty()
            && models
                .iter()
                .all(|m| m["id"].as_str().is_some_and(|id| !id.is_empty()))
    }) {
        return Err(ServiceError::new("engine_failed", "invalid model catalog"));
    }
    Ok(version.clone())
}

/// The model catalog, cached for the service's lifetime: describes never
/// change for a pinned engine.
fn describes(service: &mut Service) -> Result<Vec<Value>, ServiceError> {
    {
        let cache = service.wb_describes.lock().unwrap();
        if !cache.is_empty() {
            return Ok(cache.values().cloned().collect());
        }
    }
    let exe = engine_path(&service.conn)?;
    let version = stock_version(&exe)?;
    let listed = version["models"].as_array().expect("validated catalog");
    let mut cache = HashMap::new();
    for model in listed {
        let id = model["id"].as_str().unwrap_or_default();
        let mut run = run_sync(
            &exe,
            &[],
            Some(&json!({"command": "describe", "model": id, "max_matches": 0})),
            DESCRIBE_TIMEOUT,
        )?;
        if let Some(error) = run.refusal() {
            return Err(error);
        }
        let index = run
            .events
            .iter()
            .position(|e| e["event"] == "described")
            .ok_or_else(|| ServiceError::new("engine_failed", "no described event"))?;
        cache.insert(id.to_string(), run.events.swap_remove(index));
    }
    let describes = cache.values().cloned().collect();
    *service.wb_describes.lock().unwrap() = cache;
    Ok(describes)
}

/// Every model: the stock engine's, then the user's custom ones, newest first, with the
/// description their own engine gave when they were registered.
fn catalog(service: &mut Service) -> Result<Vec<Value>, ServiceError> {
    let mut models = describes(service)?;
    models.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    let mut stmt = service.conn.prepare(
        "SELECT manifest FROM wb_models ORDER BY CAST(registered_at AS INTEGER) DESC, rowid DESC",
    )?;
    let custom: Vec<String> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    models.extend(
        custom
            .iter()
            .filter_map(|m| serde_json::from_str::<Value>(m).ok()),
    );
    Ok(models)
}

fn described(service: &mut Service, model: &str) -> Result<Value, ServiceError> {
    catalog(service)?
        .into_iter()
        .find(|d| d["model"].as_str() == Some(model))
        .ok_or_else(|| {
            let known: Vec<String> = catalog(service)
                .unwrap_or_default()
                .iter()
                .filter_map(|d| d["model"].as_str().map(str::to_string))
                .collect();
            ServiceError::new(
                "unknown_model",
                format!(
                    "no model is named {model:?}; models are {}",
                    known.join(", ")
                ),
            )
        })
}

/// Demos are datasets from the start: each model demo becomes a dataset
/// once, and one the user deleted stays deleted (catalog behavior
/// `demo_lifecycle`).
fn ensure_demo_datasets(service: &Service, described: &Value) -> Result<(), ServiceError> {
    let model = described["model"]
        .as_str()
        .ok_or_else(|| invalid_argument("model id"))?;
    service.ensure_standard_profile(model)?;
    let demos: Vec<String> = described["demos"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|d| !d.is_empty())
        .map(str::to_string)
        .collect();
    for demo in demos {
        let made: bool = service.conn.query_row(
            "SELECT count(*) > 0 FROM wb_demos_made WHERE model=?1 AND demo=?2",
            params![model, demo],
            |r| r.get(0),
        )?;
        if !made && adopt_demo(service, model, &demo, described)? {
            continue;
        }
        if !made {
            match service.dataset_from_demo(described, Some(&demo), "", &[], &json!({})) {
                Err(error) if error.code == "engine_missing" => return Ok(()),
                other => {
                    other?;
                }
            }
        }
    }
    Ok(())
}

/// Python's `str.title()`: a capital after anything that is not a letter.
fn title_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut after_letter = false;
    for c in text.chars() {
        if after_letter {
            out.extend(c.to_lowercase());
        } else {
            out.extend(c.to_uppercase());
        }
        after_letter = c.is_alphabetic();
    }
    out
}

/// A demo dataset carries no demo id: it is that demo's dataset by the
/// name it was given, the demo's own or "Demo Large_Month". It is adopted
/// rather than made twice.
fn adopt_demo(
    service: &Service,
    model: &str,
    demo: &str,
    described: &Value,
) -> Result<bool, ServiceError> {
    let own = datasets::demo_info(described)
        .as_array()
        .into_iter()
        .flatten()
        .find(|d| d["id"] == demo)
        .and_then(|d| d["name"].as_str().map(str::to_string))
        .unwrap_or_default();
    let earlier = format!("Demo {}", title_case(demo));
    let adopted: Option<String> = service
        .conn
        .query_row(
            "SELECT id FROM wb_datasets WHERE model=?1 AND origin='demo' AND demo IS NULL
               AND name IN (?2, ?3) ORDER BY created_at, rowid LIMIT 1",
            params![model, own, earlier],
            |r| r.get(0),
        )
        .optional()?;
    let Some(id) = adopted else {
        return Ok(false);
    };
    service.conn.execute(
        "UPDATE wb_datasets SET demo=?1 WHERE id=?2",
        params![demo, id],
    )?;
    service.conn.execute(
        "INSERT OR IGNORE INTO wb_demos_made (model, demo) VALUES (?1, ?2)",
        params![model, demo],
    )?;
    Ok(true)
}

/// Every stored field of a run, JSON columns parsed.
fn run_record(service: &Service, id: &str) -> Result<Value, ServiceError> {
    project_run(service, id, true)
}

// The list shows timing, settings and scores. Never pull the full constraint
// matches through SQLite and serde just to discard them in run_brief.
fn project_run(service: &Service, id: &str, detail: bool) -> Result<Value, ServiceError> {
    project_runs(service, "WHERE r.id = ?2", params![detail, id])?
        .pop()
        .ok_or_else(|| ServiceError::new("unknown_run", format!("no run {id:?}")))
}

/// The runs a condition selects. `?1` says whether to read the details.
fn project_runs(
    service: &Service,
    condition: &str,
    args: &[&dyn rusqlite::ToSql],
) -> Result<Vec<Value>, ServiceError> {
    let parse = |text: Option<String>| -> Value {
        text.and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null)
    };
    let mut query = service.conn.prepare_cached(&format!(
            "SELECT r.id, r.dataset, r.model, r.kind, r.status, r.priority, r.profile, r.label,
                    r.plan_digest, r.initial_score, r.score, r.feasible, r.config, r.overrides,
                    CASE WHEN ?1 THEN r.telemetry ELSE json_object('elapsed_ms',r.telemetry->'elapsed_ms') END, CASE WHEN ?1 THEN r.analysis END, CASE WHEN ?1 THEN r.kpis END, CASE WHEN ?1 THEN r.issues END, r.error, r.created_at,
                    r.started_at, r.finished_at, coalesce(v.label,d.name), p.name, r.experiment, r.judged_score, r.judged_feasible, r.judge_error,
                    r.submitted_project, r.submitted_by, workspace.name, r.termination,
                    r.judge_config IS NOT NULL AND r.score IS NOT NULL AND r.status IN ('completed','incomplete') AND r.judged_score IS NULL AND r.judge_error IS NULL,
                    json_extract(r.judge_config,'$.formulation.file'),o.problem,o.revision,coalesce((SELECT name FROM problem_revisions pr WHERE pr.problem=o.problem AND pr.revision=o.revision),(SELECT name FROM problem_revisions pr WHERE pr.problem=o.problem ORDER BY pr.revision DESC LIMIT 1)),
                    json_extract(r.judge_config,'$.formulation.source'),(SELECT name FROM wb_experiments WHERE id=r.experiment),v.id,v.ordinal,v.digest,i.prepared,v.source_run
             FROM wb_runs r LEFT JOIN execution_input i ON i.run=r.id LEFT JOIN dataset_revision v ON v.id=i.revision LEFT JOIN run_owner o ON o.run=r.id LEFT JOIN wb_datasets d ON d.id = r.dataset
                            LEFT JOIN wb_profiles p ON p.id = r.profile
                            LEFT JOIN projects workspace ON workspace.id = r.submitted_project
             {condition}"
        ))?;
    query
        .query_map(args,
            |r| {
                let mut result=json!({
                    "id": r.get::<_, String>(0)?,
                    "dataset": r.get::<_, String>(1)?,
                    "model": r.get::<_, String>(2)?,
                    "kind": r.get::<_, String>(3)?,
                    "status": r.get::<_, String>(4)?,
                    "priority": r.get::<_, i64>(5)?,
                    "profile": r.get::<_, String>(6)?,
                    // An unnamed run is named by its time.
                    "label": Some(r.get::<_, String>(7)?).filter(|l| !l.is_empty()),
                    "plan_digest": r.get::<_, Option<String>>(8)?,
                    "initial_score": r.get::<_, Option<String>>(9)?,
                    "score": r.get::<_, Option<String>>(10)?,
                    "feasible": r.get::<_, Option<bool>>(11)?,
                    "config": parse(r.get(12)?),
                    "overrides": parse(r.get(13)?),
                    "telemetry": parse(r.get(14)?),
                    "analysis": parse(r.get(15)?),
                    "kpis": parse(r.get(16)?),
                    "issues": parse(r.get(17)?),
                    "error": parse(r.get(18)?),
                    "created_at": r.get::<_, String>(19)?,
                    "started_at": r.get::<_, Option<String>>(20)?,
                    "finished_at": r.get::<_, Option<String>>(21)?,
                    "dataset_name": r.get::<_, Option<String>>(22)?,
                    "profile_name": r.get::<_, Option<String>>(23)?,
                    "experiment_id":r.get::<_,Option<String>>(24)?,
                    "judged_score":r.get::<_,Option<String>>(25)?,
                    "judged_feasible":r.get::<_,Option<bool>>(26)?,
                    "judge_error":parse(r.get(27)?),
                    "submitted_project": r.get::<_, Option<String>>(28)?,
                    "submitted_by": r.get::<_, Option<String>>(29)?,
                    "project_name": r.get::<_, Option<String>>(30)?,
                    "termination": r.get::<_, Option<String>>(31)?,
                    "check_pending": r.get::<_, bool>(32)?,
                    "formulation_file": r.get::<_, Option<String>>(33)?,
                    "problem":r.get::<_,Option<String>>(34)?,"problem_revision":r.get::<_,Option<i64>>(35)?,"problem_name":r.get::<_,Option<String>>(36)?,
                    "formulation_digest":r.get::<_,Option<String>>(37)?,"experiment_name":r.get::<_,Option<String>>(38)?,
                });
                result["dataset_revision"] = json!(r.get::<_,Option<String>>(39)?);
                result["revision_number"] = json!(r.get::<_,Option<i64>>(40)?);
                result["source_digest"] = json!(r.get::<_,Option<String>>(41)?);
                result["prepared_digest"] = json!(r.get::<_,Option<String>>(42)?);
                result["source_run"] = json!(r.get::<_,Option<String>>(43)?);
                Ok(result)
            },
        )
        ?.collect::<rusqlite::Result<_>>()
        .map_err(Into::into)
}

/// A returned plan can carry the solver's multipliers. The host overlays
/// only supplied keys, so a missing judge key must reset a run override.
fn comparison_weights(judge: &Value, original: &Value) -> Value {
    let mut weights = judge.as_object().cloned().unwrap_or_default();
    if let Some(overrides) = original.as_object() {
        for key in overrides.keys() {
            weights.entry(key).or_insert(json!(1));
        }
    }
    Value::Object(weights)
}

/// Names the database's state for one question. It repeats only while neither
/// this connection nor another has written anything.
fn listing_stamp(conn: &rusqlite::Connection, args: &Value) -> Result<String, ServiceError> {
    let mut asked = args.clone();
    if let Some(asked) = asked.as_object_mut() {
        asked.remove("known");
    }
    let others: i64 = conn.query_row("PRAGMA data_version", [], |r| r.get(0))?;
    let ours: i64 = conn.query_row("SELECT total_changes()", [], |r| r.get(0))?;
    static OPENED: std::sync::LazyLock<u128> = std::sync::LazyLock::new(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    });
    Ok(hex_digest(
        json!([*OPENED, others, ours, asked]).to_string().as_bytes(),
    ))
}

/// What a run list shows of a run: identity, state, scores and timing,
/// without its analysis or plan.
fn run_brief(record: &Value) -> Value {
    let mut brief = Map::new();
    for key in [
        "id",
        "dataset",
        "model",
        "kind",
        "status",
        "priority",
        "profile",
        "dataset_name",
        "dataset_revision",
        "revision_number",
        "source_digest",
        "prepared_digest",
        "source_run",
        "submitted_project",
        "submitted_by",
        "project_name",
        "problem",
        "problem_name",
        "problem_revision",
        "label",
        "initial_score",
        "experiment_id",
        "experiment_name",
        "formulation_file",
        "formulation_digest",
        "check_pending",
        "judged_score",
        "judged_feasible",
        "judge_error",
        "score",
        "feasible",
        "created_at",
        "started_at",
        "finished_at",
        "termination",
        "error",
    ] {
        brief.insert(key.into(), record[key].clone());
    }
    brief.insert(
        "elapsed_ms".into(),
        record["telemetry"]["elapsed_ms"].clone(),
    );
    brief.insert(
        "seconds".into(),
        record["config"]["solve"]["seconds"].clone(),
    );
    brief.insert(
        "build_digest".into(),
        record["config"]["build_digest"].clone(),
    );
    brief.insert(
        "profile_revision".into(),
        record["config"]["profile_revision"].clone(),
    );
    brief.insert("profile_name".into(), record["profile_name"].clone());
    Value::Object(brief)
}

fn brief(service: &Service, id: &str) -> Result<Value, ServiceError> {
    Ok(run_brief(&project_run(service, id, false)?))
}

/// Score history: one point per elapsed millisecond the engine reported,
/// so a new point at an unchanged score still advances the history.
fn run_points(service: &Service, run: &str) -> Result<Value, ServiceError> {
    let mut stmt = service
        .conn
        .prepare("SELECT elapsed_ms, score, plan_digest IS NOT NULL FROM wb_run_points WHERE run=?1 ORDER BY elapsed_ms")?;
    let rows = stmt.query_map(params![run], |r| {
        Ok(json!({"elapsed_ms": r.get::<_, i64>(0)?, "score": r.get::<_, String>(1)?, "saved": r.get::<_, bool>(2)?}))
    })?;
    let mut points = rows.collect::<Result<Vec<_>, _>>()?;
    ranking::target_times(&mut points);
    Ok(Value::Array(points))
}

/// The latest finished solve of the same dataset made before `run`, to
/// measure it against.
fn previous_run(service: &Service, run: &Value) -> Result<Value, ServiceError> {
    let id: Option<String> = service
        .conn
        .query_row(
            // Creation order is rowid order; created_at has one-second
            // resolution and two runs can share it.
            "SELECT id FROM wb_runs
             WHERE dataset=?1 AND kind='solve'
               AND status IN ('completed','incomplete') AND score IS NOT NULL
               AND rowid < (SELECT rowid FROM wb_runs WHERE id=?2)
             ORDER BY rowid DESC LIMIT 1",
            params![run["dataset"].as_str(), run["id"].as_str()],
            |r| r.get(0),
        )
        .optional()?;
    let Some(id) = id else {
        return Ok(Value::Null);
    };
    let record = run_record(service, &id)?;
    let mut previous = run_brief(&record);
    previous["kpis"] = match &record["kpis"] {
        Value::Null => json!([]),
        kpis => kpis.clone(),
    };
    Ok(previous)
}

/// The model's newest finished solve, for its card.
fn latest_solve(service: &Service, model: &str) -> Result<Value, ServiceError> {
    let id: Option<String> = service
        .conn
        .query_row(
            "SELECT id FROM wb_runs WHERE model=?1 AND kind='solve'
               AND status IN ('completed','incomplete')
             ORDER BY rowid DESC LIMIT 1",
            params![model],
            |r| r.get(0),
        )
        .optional()?;
    id.map_or(Ok(Value::Null), |id| brief(service, &id))
}

/// One run in full: its brief, settings, history, analysis (each
/// constraint's matches cut to `max_matches`) and the solve before it.
fn run_view(
    service: &Service,
    id: &str,
    include_plan: bool,
    max_matches: usize,
) -> Result<Value, ServiceError> {
    let record = run_record(service, id)?;
    let mut view = run_brief(&record);
    for key in [
        "config",
        "overrides",
        "kpis",
        "issues",
        "telemetry",
        "plan_digest",
    ] {
        view[key] = record[key].clone();
    }
    // Where the engine sits on this computer is no part of a run's settings.
    if let Some(config) = view["config"].as_object_mut() {
        config.remove("engine");
        let input = config.remove("input_digest");
        let build = config.remove("build_digest");
        view["input_digest"] = input.unwrap_or_default();
        view["build_digest"] = build.unwrap_or_default();
    }
    view["points"] = run_points(service, id)?;
    view["analysis"] = Value::Array(
        record["analysis"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|constraint| {
                let mut constraint = constraint.clone();
                if let Some(matches) = constraint["matches"].as_array_mut() {
                    matches.truncate(max_matches);
                }
                constraint
            })
            .collect(),
    );
    view["previous"] = previous_run(service, &record)?;
    view["lineage"] = service.lineage(record["dataset"].as_str().unwrap_or_default())?;
    if include_plan {
        view["plan"] = match record["plan_digest"].as_str() {
            Some(digest) => service.artifact_json(digest)?,
            None => Value::Null,
        };
    }
    Ok(view)
}

/// A run in flight. `cancelled` is set by `workbench.cancel`; `stdin` is
/// the solving engine's control pipe once the engine has started (a road
/// measurement runs first for datasets that travel).
#[derive(Default)]
pub struct Job {
    cores: Vec<usize>,
    cancelled: bool,
    stdin: Option<ChildStdin>,
}

const CANCEL_LINE: &str = "{\"control\": \"cancel\"}";

impl Job {
    fn cancel(&mut self) {
        self.cancelled = true;
        if let Some(stdin) = self.stdin.as_mut() {
            // A closed pipe means the engine already exited; its worker
            // records whatever final event it sent.
            let _ = writeln!(stdin, "{CANCEL_LINE}").and_then(|_| stdin.flush());
        }
    }
}

const MAP_ATTRIBUTION: &str = "Road data © OpenStreetMap contributors, ODbL 1.0";

const MAX_ROADS_BYTES: u64 = 512 * 1024 * 1024;
const ROADS_TIMEOUT: Duration = Duration::from_secs(1800);

fn engine_digest(path: &Path) -> Result<String, ServiceError> {
    use sha2::Digest;
    let mut file = std::fs::File::open(path).map_err(|_| engine_missing())?;
    let mut digest = sha2::Sha256::new();
    std::io::copy(&mut file, &mut digest).map_err(|_| engine_missing())?;
    Ok(format!("{:x}", digest.finalize()))
}

/// The digest for showing and comparing choices, read again only when the file
/// was replaced or written. A run hashes the engine it is about to start.
fn known_digest(path: &Path) -> Result<String, ServiceError> {
    type Seen = HashMap<PathBuf, ((u64, Option<std::time::SystemTime>, i128), String)>;
    static SEEN: std::sync::LazyLock<Mutex<Seen>> = std::sync::LazyLock::new(Mutex::default);
    let facts = std::fs::metadata(path).map_err(|_| engine_missing())?;
    #[cfg(unix)]
    let changed = {
        use std::os::unix::fs::MetadataExt;
        i128::from(facts.ctime()) * 1_000_000_000 + i128::from(facts.ctime_nsec())
    };
    #[cfg(windows)]
    let changed = {
        use std::os::windows::fs::MetadataExt;
        i128::from(facts.creation_time())
    };
    let state = (facts.len(), facts.modified().ok(), changed);
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((then, digest)) = seen.get(path)
        && *then == state
    {
        return Ok(digest.clone());
    }
    let digest = engine_digest(path)?;
    seen.insert(path.to_owned(), (state, digest.clone()));
    Ok(digest)
}

fn hex_digest(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Describe the measured content, not the current state of the map cache.
/// The result digest includes traffic, travel modes and the actual distances.
fn measurement(plan: &Value, source: &Value) -> Value {
    let matrix = &plan["travelMatrix"];
    json!({"source":source,"matrix":hex_digest(matrix.to_string().as_bytes()),
        "modes":kept_modes(plan),"periods":matrix["periods"].as_array().map(Vec::len)})
}

/// Whether a routing plan's travel must be measured on the roads: it has
/// none yet, its road travel was measured with other busy-period slowdowns
/// than the plan's `traffic` has now, or for other travel modes than its
/// vehicles use. A travel matrix the dataset brought itself is never
/// replaced.
fn roads_due(plan: &Value) -> bool {
    let Some(matrix) = plan["travelMatrix"].as_object() else {
        return true;
    };
    if matrix.get("source").and_then(Value::as_str) != Some("roads") {
        return false;
    }
    let objects = |list: &Value| -> Vec<Map<String, Value>> {
        list.as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|i| i.as_object().cloned())
                    .collect()
            })
            .unwrap_or_default()
    };
    let slowed = |item: &Map<String, Value>| -> (Value, Value) {
        (
            item.get("id").cloned().unwrap_or(Value::Null),
            item.get("slowdowns").cloned().unwrap_or(Value::Null),
        )
    };
    let wanted: Vec<_> = objects(&plan["traffic"])
        .iter()
        .filter(|t| t.get("slowdowns").is_some_and(truthy))
        .map(slowed)
        .collect();
    let measured: Vec<_> = objects(matrix.get("periods").unwrap_or(&Value::Null))
        .iter()
        .map(slowed)
        .collect();
    wanted != measured || travel_modes(plan) != kept_modes(plan)
}

/// The ways of travelling other than by car a routing plan's vehicles and
/// drivers use, first use first.
fn travel_modes(plan: &Value) -> Vec<String> {
    let mut modes: Vec<String> = Vec::new();
    let travellers = ["vehicles", "drivers"]
        .into_iter()
        .flat_map(|key| plan[key].as_array().into_iter().flatten());
    for traveller in travellers {
        if let Some(mode) = traveller["travelMode"].as_str()
            && mode != "car"
            && !modes.iter().any(|m| m == mode)
        {
            modes.push(mode.to_string());
        }
    }
    modes
}

/// The travel modes a plan's road travel was measured for.
fn kept_modes(plan: &Value) -> Vec<String> {
    plan["travelMatrix"]["modes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| m["mode"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// The travel modes whose roads a measurement would still have to read from
/// OpenStreetMap: those the plan uses and its road travel lacks. A travel
/// matrix the dataset brought itself is never measured.
fn unmeasured_modes(plan: &Value) -> Vec<String> {
    if plan["travelMatrix"].is_object() && plan["travelMatrix"]["source"] != "roads" {
        return Vec::new();
    }
    let kept = kept_modes(plan);
    travel_modes(plan)
        .into_iter()
        .filter(|mode| !kept.contains(mode))
        .collect()
}

/// Python truthiness for a JSON value, as upstream's `_roads_due` tests it.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// Everything a run worker needs, read back from the run's row when the
/// run starts: a queued solve reads its dataset as it is then.
struct RunWork {
    expected_build: Option<String>,
    run_id: String,
    exe: PathBuf,
    request: Value,
    /// Digest of the plan supplied to evaluation.
    plan_digest: Option<String>,
    solving: bool,
    roads: Option<PathBuf>,
    /// The pinned demo network the run's roads come from, when no cached
    /// network covered its places at submission.
    pinned: Option<&'static demo_roads::Pinned>,
}

impl RunWork {
    fn load(store: &RunStore, run_id: &str) -> Result<Self, ServiceError> {
        let (model, kind, config): (String, String, String) = store.conn.query_row(
            "SELECT model,kind,config FROM wb_runs WHERE id=?1",
            [run_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let config: Value = serde_json::from_str(&config).unwrap_or_else(|_| json!({}));
        let plan_digest: Option<String> = store
            .conn
            .query_row(
                "SELECT coalesce(json_extract(r.config,'$.roads.measured'),v.digest) FROM execution_input i JOIN dataset_revision v ON v.id=i.revision JOIN wb_runs r ON r.id=i.run WHERE i.run=?1",
                params![run_id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| {
                ServiceError::new(
                    "dataset_missing",
                    "The submitted input revision is unavailable",
                )
            })?;
        let digest = plan_digest.as_deref().ok_or_else(|| {
            ServiceError::new("invalid_dataset", "The dataset has no stored plan")
        })?;
        let bytes = store
            .artifacts
            .get_verified(digest)
            .map_err(|e| ServiceError::new("storage", e.to_string()))?
            .ok_or_else(|| ServiceError::new("invalid_artifact", "missing artifact"))?;
        let plan: Value = serde_json::from_slice(&bytes)
            .map_err(|e| ServiceError::new("storage", format!("artifact {digest}: {e}")))?;
        let solving = kind == "solve";
        let mut plan = plan;
        settings::with_params(&mut plan, &config["params"]);
        let mut request = json!({
            "command": kind,
            "model": model,
            "plan": plan,
            "weights": config["weights"],
            "max_matches": 100,
        });
        settings::apply_solve(&mut request, &config["solve"], solving);
        let roads = config["roads"]["cache_dir"].as_str().map(PathBuf::from);
        let pinned = config["roads"]["pinned"]
            .as_str()
            .and_then(demo_roads::named);
        Ok(Self {
            run_id: run_id.to_string(),
            expected_build: config["expected_build"].as_str().map(str::to_owned),
            exe: match config["engine"].as_str() {
                Some(engine) => PathBuf::from(engine),
                None => engine_for(store.conn, &model)?,
            },
            request,
            plan_digest,
            solving,
            roads,
            pinned,
        })
    }
}

/// Where a run records itself: a worker's own connection, or the
/// service's when an evaluate answers within its command.
struct RunStore<'a> {
    conn: &'a rusqlite::Connection,
    artifacts: &'a crate::artifact::ArtifactStore,
}

impl RunStore<'_> {
    fn put_plan(&self, plan: &Value) -> Result<String, ServiceError> {
        let storage = |error: String| ServiceError::new("storage", error);
        let bytes = serde_json::to_vec(plan).map_err(|e| storage(e.to_string()))?;
        let sha = self
            .artifacts
            .put(&bytes)
            .map_err(|e| storage(e.to_string()))?;
        self.conn.execute(
            "INSERT OR IGNORE INTO artifacts VALUES (?1, ?2, ?3)",
            params![sha, bytes.len(), now()],
        )?;
        Ok(sha)
    }

    /// Ends a run that produced no result, with the reason.
    fn fail(&self, run_id: &str, status: &str, error: &ServiceError) {
        let exhausted = error.code == "budget_spent";
        let error = json!({"code": error.code, "message": error.message});
        let _ = self.conn.execute(
            "UPDATE wb_runs SET status=?1,error=?2,finished_at=?3,reserved_cpu_s=0,
             termination=CASE WHEN ?5 THEN 'budget_spent' ELSE termination END WHERE id=?4",
            params![
                if exhausted { "incomplete" } else { status },
                error.to_string(),
                now(),
                run_id,
                exhausted
            ],
        );
    }
}

/// Engine refusals that are the dataset's fault: the run is invalid, not
/// failed.
const DATASET_FAULTS: [&str; 5] = [
    "invalid_dataset",
    "invalid_plan",
    "unknown_constraint",
    "weight_too_large",
    "weights_unsupported",
];

fn refusal_status(error: &ServiceError) -> &'static str {
    if DATASET_FAULTS.contains(&error.code.as_str()) {
        "invalid"
    } else {
        "failed"
    }
}

/// Shortest gap between two stored best plans of one solve: a solve that
/// dies keeps a recent best plan without writing every improvement.
const PLAN_WRITE_INTERVAL: Duration = Duration::from_secs(2);

/// The background half of a solve or evaluate. Measures the dataset's
/// travel on the roads first when it is due, scores the starting plan,
/// then runs the engine and records its events as they arrive on its own
/// connection (WAL keeps readers live); it never touches the service
/// mutex. When the run ends the worker drops the run's job.
fn run_worker(
    mut limits: Allocation,
    queue: Arc<Queue>,
    db_path: PathBuf,
    run_id: String,
    evaluate_only: bool,
) {
    // A synchronous evaluation may own the writer for its entire engine
    // deadline. Keep the computed result on this worker until it can commit;
    // never rerun the engine or extend the desktop connection's timeout.
    let conn = crate::store::open(&db_path)
        .and_then(|conn| {
            conn.busy_timeout(EVALUATE_TIMEOUT + Duration::from_secs(5))?;
            Ok(conn)
        })
        .ok();
    let artifacts = crate::artifact::ArtifactStore::worker(
        db_path.parent().unwrap_or(Path::new(".")).join("artifacts"),
    );
    if let Some(conn) = &conn {
        let store = RunStore {
            conn,
            artifacts: &artifacts,
        };
        if !evaluate_only {
            match budget::start(conn, &run_id) {
                Ok(true) => run_now(&limits, &store, &run_id, &queue),
                Ok(false) => (),
                Err(error) => store.fail(&run_id, "failed", &error.into()),
            }
        }
        // A recovery can be requested while the caller owns the SQLite writer.
        // Reserve on this worker, never on the synchronous command path.
        let admitted = if evaluate_only {
            budget::recover(conn, &run_id, &mut limits).map_err(ServiceError::from)
        } else {
            Ok(())
        };
        if let Err(error) = admitted.and_then(|()| experiments::judge(&limits, &store, &run_id)) {
            if error.code == "budget_spent" || limits.expired() {
                store.fail(
                    &run_id,
                    "incomplete",
                    &ServiceError::new("budget_spent", error.message.clone()),
                );
            }
            let _ = conn.execute(
                "UPDATE wb_runs SET judge_error=?1 WHERE id=?2 AND judge_config IS NOT NULL",
                params![error.to_json().to_string(), run_id],
            );
        }
        let _ = conn.execute(
            "UPDATE wb_runs SET reserved_memory_mb=0 WHERE id=?1 AND reserved_memory_mb>0",
            [&run_id],
        );
    }
    queue.jobs.lock().unwrap().remove(&run_id);
    kick(&queue, &db_path);
}

/// A service that opens drives no solve yet, so a run still marked solving
/// lost its worker with the service before it (a crash or a kill): it fails
/// as interrupted instead of solving forever and holding a queue slot.
pub(crate) use custom::interrupt_builds;

pub(crate) fn interrupt_orphans(conn: &rusqlite::Connection) -> Result<(), ServiceError> {
    conn.execute_batch("UPDATE wb_runs SET status='queued',reserved_cpu_s=0,reserved_memory_mb=0 WHERE status='solving' AND started_at IS NULL AND reserved_cpu_s>0;
        UPDATE wb_runs SET reserved_memory_mb=0 WHERE reserved_memory_mb>0;")?;
    conn.execute(
        "UPDATE wb_runs SET status='failed', termination='interrupted', error=?1, finished_at=?2 WHERE status='solving'",
        params![
            json!({"code": "solve_interrupted",
                   "message": "the solve stopped before it finished"})
            .to_string(),
            now()
        ],
    )?;
    Ok(())
}

/// Starts queued solves, highest priority first, until every slot is busy.
/// Called when a solve is queued and whenever a run ends.
fn kick(queue: &Arc<Queue>, db_path: &Path) {
    let _claiming = queue.claim.lock().unwrap();
    let Ok(conn) = crate::store::open(db_path) else {
        return;
    };
    let mut pending = match conn.prepare("SELECT id FROM wb_runs WHERE status IN ('completed','incomplete') AND score IS NOT NULL AND judge_config IS NOT NULL AND judge_error IS NULL AND judged_score IS NULL ORDER BY rowid") {
        Ok(mut stmt)=>match stmt.query_map([],|r|r.get::<_,String>(0)).and_then(|rows|rows.collect::<rusqlite::Result<Vec<_>>>()) {Ok(ids)=>ids.into_iter(),Err(_)=>return},
        Err(_)=>return,
    };
    while queue.jobs.lock().unwrap().len() < queue.slots() {
        let recovery = pending.find(|id| !queue.jobs.lock().unwrap().contains_key(id));
        let evaluate_only = recovery.is_some();
        let Some(run_id) = recovery.or_else(|| conn.query_row(
            "SELECT id FROM wb_runs WHERE status='queued' AND kind='solve' ORDER BY priority DESC, created_at, rowid LIMIT 1",
            [], |r|r.get(0)).ok()) else {return};
        let Ok(raw) = conn.query_row("SELECT config FROM wb_runs WHERE id=?1", [&run_id], |r| {
            r.get::<_, String>(0)
        }) else {
            return;
        };
        let Ok(config) = serde_json::from_str::<Value>(&raw) else {
            return;
        };
        let mut limits = match queue.reserve(&config["solve"]) {
            Ok(Some(limits)) => limits,
            Ok(None) => return,
            Err(error) => {
                let statement = if evaluate_only {
                    "UPDATE wb_runs SET judge_error=?1 WHERE id=?2"
                } else {
                    "UPDATE wb_runs SET status='failed',error=?1,finished_at=?3 WHERE id=?2 AND status='queued'"
                };
                let detail = json!({"code":error.code,"message":error.message}).to_string();
                let result = if evaluate_only {
                    conn.execute(statement, params![detail, run_id])
                } else {
                    conn.execute(statement, params![detail, run_id, now()])
                };
                if result.is_err() {
                    return;
                }
                continue;
            }
        };
        if !evaluate_only {
            match budget::claim(
                &conn,
                &run_id,
                &mut limits,
                config["solve"]["seconds"].as_u64().unwrap_or(0),
            ) {
                Ok(true) => (),
                Ok(false) => continue,
                Err(_) => return,
            }
        }
        queue.jobs.lock().unwrap().insert(
            run_id.clone(),
            Job {
                cores: limits.cores.clone(),
                ..Job::default()
            },
        );
        let (queue, db_path) = (Arc::clone(queue), db_path.to_path_buf());
        std::thread::spawn(move || run_worker(limits, queue, db_path, run_id, evaluate_only));
    }
}

/// Drives one run to its end on `store`, recording any failure.
fn run_now(limits: &Allocation, store: &RunStore, run_id: &str, queue: &Queue) {
    let outcome = RunWork::load(store, run_id)
        .map_err(|e| ("failed", e))
        .and_then(|mut work| drive_run(limits, &mut work, store, queue));
    if let Err((status, error)) = outcome {
        if limits.expired() {
            store.fail(
                run_id,
                "incomplete",
                &ServiceError::new("budget_spent", "Experiment wall deadline reached"),
            );
        } else {
            store.fail(run_id, status, &error);
        }
    }
}

type RunFailure = (&'static str, ServiceError);

/// One engine answer that must carry `event`; a refusal is the error.
fn answer(
    limits: &Allocation,
    exe: &Path,
    request: &Value,
    event: &str,
    timeout: Duration,
) -> Result<Value, ServiceError> {
    let mut run = collect_engine(limits.spawn(exe, timeout)?, Some(request), timeout)?;
    if let Some(error) = run.refusal() {
        return Err(error);
    }
    let index = run
        .events
        .iter()
        .position(|e| e["event"] == *event)
        .ok_or_else(|| ServiceError::new("engine_failed", format!("no {event} event")))?;
    Ok(run.events.swap_remove(index))
}

fn drive_run(
    limits: &Allocation,
    work: &mut RunWork,
    store: &RunStore,
    queue: &Queue,
) -> Result<(), RunFailure> {
    let run_id = work.run_id.as_str();
    if let Some(cache_dir) = &work.roads {
        // A queued cell may outlive the network policy it was admitted under.
        let blocked = road_network_block(store.conn).map_err(|e| ("failed", e))?;
        if let (None, Some(pinned)) = (blocked, work.pinned) {
            demo_roads::install(cache_dir, pinned).map_err(|e| ("invalid", e))?;
        }
        work.request["roads"] = json!({"cache_dir":cache_dir, "offline":blocked.is_some()});
        if roads_due(&work.request["plan"]) {
            let measure = json!({
                "command": "roads",
                "model": work.request["model"],
                "plan": work.request["plan"],
                "roads": work.request["roads"],
            });
            // The dataset's travel cannot be measured: the run is invalid
            // with the engine's own reason.
            let mut measured = answer(limits, &work.exe, &measure, "roads", ROADS_TIMEOUT)
                .map_err(|e| ("invalid", e))?;
            budget::charge(store.conn, run_id, measured.to_string().len() as u64)
                .map_err(|e| ("failed", e))?;
            let plan = measured["plan"].take();
            if !plan.is_object() || roads_due(&plan) {
                return Err((
                    "invalid",
                    ServiceError::new(
                        "invalid_plan",
                        "The engine returned incomplete road measurements",
                    ),
                ));
            }
            let provenance = measurement(
                &plan,
                &work
                    .pinned
                    .map(|p| p.source())
                    .unwrap_or_else(|| json!({"kind":"openstreetmap"})),
            );
            work.plan_digest = Some(store.put_plan(&plan).map_err(|e| ("failed", e))?);
            // Never reuse a profile's parameter overrides as a dataset default.
            store.conn.execute("INSERT OR IGNORE INTO measured_input SELECT i.revision,?1,?3 FROM execution_input i JOIN wb_runs r ON r.id=i.run WHERE i.run=?2 AND NOT EXISTS(SELECT 1 FROM json_each(r.config,'$.params'))",params![work.plan_digest,run_id,provenance.to_string()]).map_err(|e| ("failed",e.into()))?;
            store.conn.execute("UPDATE wb_runs SET config=json_set(config,'$.roads.measurement',json(?1)) WHERE id=?2",params![provenance.to_string(),run_id]).map_err(|e| ("failed",e.into()))?;
            work.request["plan"] = plan;
        }
    }
    // Record the actual engine and the configured input after road measurement.
    let input = store
        .put_plan(&work.request["plan"])
        .map_err(|e| ("failed", e))?;
    store
        .conn
        .execute(
            "UPDATE execution_input SET prepared=?1 WHERE run=?2",
            params![input, run_id],
        )
        .map_err(|e| ("failed", e.into()))?;
    let build = engine_digest(&work.exe).map_err(|e| ("failed", e))?;
    if work
        .expected_build
        .as_ref()
        .is_some_and(|pin| pin != &build)
    {
        return Err((
            "failed",
            ServiceError::new(
                "stale_experiment",
                "The optimizer build changed before launch",
            ),
        ));
    }
    store.conn.execute("UPDATE wb_runs SET config=json_set(config,'$.input_digest',?1,'$.build_digest',?2) WHERE id=?3",params![input,build,run_id]).map_err(|e| ("failed",e.into()))?;
    // Score the starting plan: an evaluate's whole answer, a solve's
    // initial score and the dataset's issues.
    let command = std::mem::replace(&mut work.request["command"], json!("evaluate"));
    let termination = work
        .request
        .as_object_mut()
        .and_then(|r| r.remove("termination"));
    let evaluated = answer(
        limits,
        &work.exe,
        &work.request,
        "evaluated",
        EVALUATE_TIMEOUT,
    )
    .map_err(|e| (refusal_status(&e), e))?;
    budget::charge(store.conn, run_id, evaluated.to_string().len() as u64)
        .map_err(|e| ("failed", e))?;
    work.request["command"] = command;
    if let Some(termination) = termination {
        work.request["termination"] = termination;
    }
    if !work.solving {
        store
            .conn
            .execute(
                "UPDATE wb_runs SET status='completed', initial_score=?1, score=?1, feasible=?2,
             analysis=?3, kpis=?4, issues=?5, plan_digest=?6, finished_at=?7 WHERE id=?8",
                params![
                    evaluated["score"].as_str(),
                    evaluated["feasible"].as_bool(),
                    evaluated["analysis"].to_string(),
                    evaluated["kpis"].to_string(),
                    evaluated["issues"].to_string(),
                    work.plan_digest,
                    now(),
                    run_id
                ],
            )
            .map_err(|error| ("failed", error.into()))?;
        return Ok(());
    }
    let _ = store.conn.execute(
        "UPDATE wb_runs SET initial_score=?1, issues=?2 WHERE id=?3",
        params![
            evaluated["score"].as_str(),
            evaluated["issues"].to_string(),
            run_id
        ],
    );
    let seconds = work.request["termination"]["seconds"]
        .as_u64()
        .unwrap_or(86400);
    let mut child = limits
        .spawn(&work.exe, Duration::from_secs(seconds.saturating_add(5)))
        .map_err(|e| ("failed", e))?;
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(("failed", engine_missing()));
    };
    let written = write_request(&mut stdin, &work.request);
    {
        let mut jobs = queue.jobs.lock().unwrap();
        let job = jobs.entry(work.run_id.clone()).or_default();
        job.stdin = Some(stdin);
        if job.cancelled {
            // Cancelled before the engine started: it stops at once and
            // still reports the plan it holds.
            job.cancel();
        }
    }
    let outcome = written.and_then(|()| record_solve(run_id, store, stdout));
    // Close the control pipe but retain the slot through common evaluation.
    if let Some(job) = queue.jobs.lock().unwrap().get_mut(&work.run_id) {
        job.stdin = None;
    }
    if outcome.is_err() {
        let _ = child.kill();
    }
    let code = child.wait().ok().and_then(|s| s.code());
    let outcome = outcome.map_err(|error| ("failed", error))?;
    let Some(outcome) = outcome else {
        return Err((
            "failed",
            ServiceError::new(
                "engine_failed",
                format!(
                    "the engine exited with code {} and no result",
                    code.map_or("none".into(), |c| c.to_string())
                ),
            ),
        ));
    };
    if outcome["event"] == "error" {
        let detail = &outcome["error"];
        return Err((
            "failed",
            ServiceError::new(
                detail["code"].as_str().unwrap_or("engine_failed"),
                detail["message"].as_str().unwrap_or("the engine failed"),
            ),
        ));
    }
    // A cancelled solve keeps the best plan it found: upstream status
    // "cancelled" is run status "incomplete".
    let status = match outcome["status"].as_str() {
        Some("cancelled") => "incomplete",
        _ => "completed",
    };
    let digest = if outcome["plan"].is_object() {
        Some(
            store
                .put_plan(&outcome["plan"])
                .map_err(|e| ("failed", e))?,
        )
    } else {
        None
    };
    if let Some(score) = outcome["score"].as_str() {
        add_point(store, run_id, &outcome, score, digest.as_deref());
    }
    store
        .conn
        .execute(
            "UPDATE wb_runs SET status=?1, score=?2, feasible=?3, telemetry=?4, analysis=?5,
         kpis=?6, plan_digest=COALESCE(?7, plan_digest), finished_at=?8, termination=?10 WHERE id=?9",
            params![
                status,
                outcome["score"].as_str(),
                outcome["feasible"].as_bool(),
                outcome["telemetry"].to_string(),
                outcome["analysis"].to_string(),
                outcome["kpis"].to_string(),
                digest,
                now(),
                run_id,
                outcome["status"].as_str()
            ],
        )
        .map_err(|error| ("failed", error.into()))?;
    Ok(())
}

fn add_point(store: &RunStore, run_id: &str, event: &Value, score: &str, digest: Option<&str>) {
    let elapsed = event["telemetry"]["elapsed_ms"].as_i64().unwrap_or(0);
    let _ = store.conn.execute(
        "INSERT INTO wb_run_points (run, elapsed_ms, score, plan_digest) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(run, elapsed_ms) DO UPDATE SET score=excluded.score, plan_digest=excluded.plan_digest
         WHERE excluded.plan_digest IS NOT NULL OR wb_run_points.plan_digest IS NULL",
        params![run_id, elapsed, score, digest],
    );
}

/// Drain the worker independently of SQLite writer waits. Keep at most 4 MiB
/// of raw read-ahead per solve; parsing and output accounting stay ordered.
struct SolveOutput {
    chunks: std::sync::mpsc::Receiver<std::io::Result<Vec<u8>>>,
    current: std::io::Cursor<Vec<u8>>,
}

impl SolveOutput {
    fn drain(mut stdout: ChildStdout) -> std::io::Result<Self> {
        let (send, chunks) = std::sync::mpsc::sync_channel(512);
        std::thread::Builder::new()
            .name("solve-output".into())
            .spawn(move || {
                let mut buf = [0; 8192];
                loop {
                    match stdout.read(&mut buf) {
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Ok(0) => {
                            let _ = send.send(Ok(Vec::new()));
                            break;
                        }
                        Ok(n) => {
                            if send.send(Ok(buf[..n].to_vec())).is_err() {
                                break;
                            }
                        }
                        Err(e) => {
                            let _ = send.send(Err(e));
                            break;
                        }
                    }
                }
            })?;
        Ok(Self {
            chunks,
            current: std::io::Cursor::default(),
        })
    }
}

impl Read for SolveOutput {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if self.current.position() == self.current.get_ref().len() as u64 {
            let chunk = self
                .chunks
                .recv()
                .map_err(|_| std::io::Error::other("engine reader stopped"))??;
            self.current = std::io::Cursor::new(chunk);
        }
        self.current.read(buf)
    }
}

/// Records a solve's progress as it streams: a point per report, the
/// current best score, and the best plan at most every two seconds.
/// Returns the final `done` or `error` event, if the engine sent one.
fn record_solve(
    run_id: &str,
    store: &RunStore,
    stdout: ChildStdout,
) -> Result<Option<Value>, ServiceError> {
    let mut last_plan_write: Option<Instant> = None;
    let mut outcome = None;
    let output =
        SolveOutput::drain(stdout).map_err(|e| ServiceError::new("engine_io", e.to_string()))?;
    read_events(output, MAX_OUTPUT_BYTES, true, |event, bytes| {
        // Commit the charge, chart point and running snapshot together rather
        // than contending for the WAL writer three times per notification.
        let tx = store.conn.unchecked_transaction()?;
        if let Err(error) = budget::charge(&tx, run_id, bytes) {
            tx.commit()?; // Preserve the exhausted flag on a rejected event.
            return Err(error);
        }
        match event["event"].as_str() {
            Some(kind @ ("progress" | "best")) => {
                let score = event["best_score"].as_str();
                let due = kind == "best"
                    && event["plan"].is_object()
                    && last_plan_write.is_none_or(|at| at.elapsed() >= PLAN_WRITE_INTERVAL);
                let digest = if due {
                    last_plan_write = Some(Instant::now());
                    Some(store.put_plan(&event["plan"])?)
                } else {
                    None
                };
                if let Some(score) = score {
                    add_point(store, run_id, &event, score, digest.as_deref());
                }
                let _ = store.conn.execute(
                    "UPDATE wb_runs SET score=COALESCE(?1, score), telemetry=?2,
                     plan_digest=COALESCE(?3, plan_digest) WHERE id=?4",
                    params![score, event["telemetry"].to_string(), digest, run_id],
                );
            }
            Some("done") => {
                outcome = Some(event);
            }
            Some("error") => outcome = Some(event),
            _ => {}
        }
        tx.commit()?;
        Ok(())
    })?;
    Ok(outcome)
}

fn recorded_count(constraint: &Value) -> usize {
    constraint["matches"].as_array().map_or(0, Vec::len)
}

/// A constraint's analysis with its matches cut to `limit`.
fn trimmed(constraint: &Value, limit: usize) -> Value {
    let mut constraint = constraint.clone();
    constraint["recorded_count"] = json!(recorded_count(&constraint));
    if let Some(matches) = constraint["matches"].as_array_mut() {
        matches.truncate(limit);
    }
    constraint
}

/// An entity id as text, whether the plan numbers or names it.
fn id_text(id: &Value) -> String {
    match id {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Whether every level of a score is zero: "0hard/0soft".
fn zero_score(score: &str) -> bool {
    score.split('/').all(|part| {
        matches!(
            part.trim_end_matches(|c: char| c.is_ascii_lowercase()),
            "0" | "0.0" | "-0"
        )
    })
}

/// Distinct values of `key` across every run's `field` list, first seen
/// first.
fn union_keys(runs: &[Value], field: &str, key: &str) -> Vec<Value> {
    let mut seen: Vec<Value> = Vec::new();
    for run in runs {
        for item in run[field].as_array().into_iter().flatten() {
            if !seen.contains(&item[key]) {
                seen.push(item[key].clone());
            }
        }
    }
    seen
}

fn value_in(run: &Value, field: &str, key: &str, wanted: &Value, value: &str) -> Value {
    run[field]
        .as_array()
        .into_iter()
        .flatten()
        .find(|item| item[key] == *wanted)
        .map_or(Value::Null, |item| item[value].clone())
}

fn road_coverage(cache: &Path, described: &Value, plan: &Value) -> (bool, Vec<String>) {
    let places = tables::plan_places(described, plan);
    let cached = streets::covering(cache, &places, "car").is_some();
    let missing = unmeasured_modes(plan)
        .into_iter()
        .filter(|mode| streets::covering(cache, &places, mode).is_none())
        .collect();
    (cached, missing)
}

impl Service {
    /// Initialize once per install/upgrade. Browsing does not create inputs.
    pub(crate) fn initialize_library(&mut self) -> Result<(), ServiceError> {
        let models = match catalog(self) {
            Ok(models) => models,
            Err(error) if error.code.starts_with("engine_") => return Ok(()),
            Err(error) => return Err(error),
        };
        let tx = self.conn.unchecked_transaction()?;
        for model in models {
            ensure_demo_datasets(self, &model)?;
        }
        tx.commit()?;
        Ok(())
    }

    fn require_roads(blocked: Option<&str>) -> Result<(), ServiceError> {
        if let Some(reason) = blocked {
            return Err(ServiceError::new(
                reason,
                "Road downloads are off in Settings → Network",
            ));
        }
        Ok(())
    }

    /// Cached car roads do not cover unmeasured bicycle or foot travel.
    fn roads_status(&mut self, dataset: &str) -> Result<Value, ServiceError> {
        let (model, _, _settings, digest) = self.wb_dataset(dataset)?;
        let described = described(self, &model)?;
        let travels = described["roads"] == true;
        let plan = self.dataset_plan(digest.as_deref())?;
        let due = travels && roads_due(&plan);
        let (cached, modes) = if travels {
            let cache = self
                .roads_cache()
                .ok_or_else(|| ServiceError::new("storage", "no road cache"))?;
            road_coverage(&cache, &described, &plan)
        } else {
            (false, Vec::new())
        };
        let overpass = "https://overpass-api.de/api/interpreter";
        // A stock demo's area comes from SolverForge's pinned copy, never
        // from Overpass.
        let pinned = (travels && !cached)
            .then(|| demo_roads::covering(&tables::plan_places(&described, &plan)))
            .flatten();
        let mut source = match pinned {
            Some(pinned) => pinned.source(),
            None => {
                json!({"kind":"openstreetmap", "url":overpass, "area":"the roads around the dataset's places"})
            }
        };
        source["modes"] = if modes.is_empty() {
            Value::Null
        } else {
            json!({"kind": "openstreetmap", "url": overpass, "travel": modes})
        };
        let network = road_network_block(&self.conn)?;
        let blocked = network.filter(|_| travels && (!cached || !modes.is_empty()));
        Ok(json!({
            "dataset": dataset,
            "travels": travels,
            "due": due,
            "cached": cached,
            "allowed": network.is_none(),
            "blocked": blocked,
            "source": if travels { source } else { Value::Null },
            "attribution": if travels { json!(MAP_ATTRIBUTION) } else { Value::Null },
        }))
    }

    fn save_measurement(
        &self,
        id: &str,
        plan: &Value,
        source: &Value,
        digest: Option<&str>,
    ) -> Result<(), ServiceError> {
        let measured = self.put_plan(plan)?;
        self.conn.execute("INSERT OR IGNORE INTO measured_input SELECT id,?1,?2 FROM dataset_head WHERE dataset=?3 AND digest<>?1 AND (?4 IS NULL OR digest=?4)",
            params![measured,measurement(plan, source).to_string(),id,digest])?;
        Ok(())
    }

    /// Keep edits usable offline. Defer measurement only when it needs a download.
    pub(super) fn measured_change(
        &mut self,
        described: &Value,
        plan: &Value,
    ) -> Result<Option<Value>, ServiceError> {
        if described["roads"] != true || !roads_due(plan) {
            return Ok(None);
        }
        let model = described["model"].as_str().unwrap_or_default().to_string();
        let cache = self
            .roads_cache()
            .ok_or_else(|| ServiceError::new("storage", "no road cache"))?;
        let offline = road_network_block(&self.conn)?.is_some();
        if offline {
            let (cached, missing) = road_coverage(&cache, described, plan);
            if !cached || !missing.is_empty() {
                return Ok(None);
            }
        } else {
            self.install_pinned(&cache, described, plan)?;
        }
        let exe = engine_for(&self.conn, &model)?;
        let measure = json!({
            "command": "roads",
            "model": model,
            "plan": plan,
            "roads": {"cache_dir":cache,"offline":offline},
        });
        match answer(
            &self.queue.immediate(&Value::Null)?,
            &exe,
            &measure,
            "roads",
            ROADS_TIMEOUT,
        ) {
            Ok(mut measured) => Ok(Some(measured["plan"].take())),
            // Maps can reject a stale graph or require a wider routing margin.
            // Keep the edit unmeasured, just as for an empty offline cache.
            Err(error) if offline && error.code == "roads_unavailable" => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn wb_dataset(
        &self,
        id: &str,
    ) -> Result<(String, Option<String>, Value, Option<String>), ServiceError> {
        let row: Option<(String, Option<String>, String, Option<String>)> = self
            .conn
            .query_row(
                "SELECT d.model,d.demo,d.settings,a.plan FROM wb_datasets d JOIN active_input a ON a.dataset=d.id WHERE d.id=?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let Some((model, demo, settings, digest)) = row else {
            return Err(ServiceError::new(
                "unknown_dataset",
                format!("no dataset {id:?}"),
            ));
        };
        let settings = serde_json::from_str(&settings).unwrap_or_else(|_| json!({}));
        Ok((model, demo, settings, digest))
    }

    fn dataset_plan(&self, digest: Option<&str>) -> Result<Value, ServiceError> {
        let digest = digest.ok_or_else(|| {
            ServiceError::new("invalid_dataset", "The dataset has no stored plan")
        })?;
        self.artifact_json(digest)
    }

    /// Road networks live beside the service database.
    fn roads_cache(&self) -> Option<PathBuf> {
        Some(Path::new(self.conn.path()?).parent()?.join("roads"))
    }

    /// The pinned network for a stock demo's area, when no cached network
    /// covers the plan's places yet. Callers check the network settings.
    fn pinned_roads(
        cache: &Path,
        described: &Value,
        plan: &Value,
    ) -> Option<&'static demo_roads::Pinned> {
        let places = tables::plan_places(described, plan);
        if streets::covering(cache, &places, "car").is_some() {
            return None;
        }
        demo_roads::covering(&places)
    }

    /// Puts a stock demo's pinned network in the cache before the engine
    /// would otherwise ask Overpass for that area.
    pub(super) fn install_pinned(
        &self,
        cache: &Path,
        described: &Value,
        plan: &Value,
    ) -> Result<(), ServiceError> {
        match Self::pinned_roads(cache, described, plan) {
            Some(pinned) => demo_roads::install(cache, pinned),
            None => Ok(()),
        }
    }

    /// Runs side by side: briefs, every constraint's score per run and every
    /// KPI per run. Weighted scores from different weights do not compare,
    /// so runs that were not scored under the same weights are
    /// judged again under the first run's weights, and the answer says so.
    fn compare(&mut self, mut runs: Vec<Value>) -> Result<Value, ServiceError> {
        let model = runs[0]["model"].as_str().unwrap_or_default().to_string();
        if runs.iter().any(|r| r["model"] != *model) {
            return Err(ServiceError::new(
                "mixed_models",
                "Select runs of the same model to compare their scores",
            ));
        }
        let judge = runs[0]["config"]["weights"].clone();
        let build = &runs[0]["config"]["build_digest"];
        let same_basis = build.is_string()
            && runs[0]["prepared_digest"].is_string()
            && runs.iter().all(|run| {
                run["config"]["build_digest"] == *build
                    && run["prepared_digest"] == runs[0]["prepared_digest"]
                    && run["formulation_digest"] == runs[0]["formulation_digest"]
            });
        let different_weights = runs.iter().any(|r| r["config"]["weights"] != judge);
        let engine = if same_basis && different_weights {
            engine_for(&self.conn, &model)
                .ok()
                .filter(|exe| engine_digest(exe).ok().as_deref() == build.as_str())
        } else {
            None
        };
        let rejudged = engine.is_some();
        let comparable = same_basis && (!different_weights || rejudged);
        if let Some(exe) = engine {
            for run in &mut runs {
                let plan = self.dataset_plan(run["plan_digest"].as_str())?;
                let request = json!({
                    "command": "evaluate",
                    "model": run["model"],
                    "plan": plan,
                    "weights": comparison_weights(&judge,&run["config"]["weights"]),
                    "max_matches": 0,
                });
                let limits = self.queue.immediate(&run["config"]["solve"])?;
                let mut judged = collect_engine(
                    limits.spawn(&exe, EVALUATE_TIMEOUT)?,
                    Some(&request),
                    EVALUATE_TIMEOUT,
                )?;
                if let Some(error) = judged.refusal() {
                    return Err(error);
                }
                let index = judged
                    .events
                    .iter()
                    .position(|e| e["event"] == "evaluated")
                    .ok_or_else(|| ServiceError::new("engine_failed", "no analysis"))?;
                let judged = judged.events.swap_remove(index);
                run["score"] = judged["score"].clone();
                run["feasible"] = judged["feasible"].clone();
                run["analysis"] = judged["analysis"].clone();
            }
        }
        let names = union_keys(&runs, "analysis", "name");
        let kpi_ids = union_keys(&runs, "kpis", "id");
        let constraints: Vec<Value> = names
            .iter()
            .map(|name| {
                let scores = runs
                    .iter()
                    .map(|run| value_in(run, "analysis", "name", name, "score"))
                    .collect::<Vec<_>>();
                json!({"name": name, "scores": scores, "deltas": if comparable { ranking::score_deltas(&scores) } else { vec![] }})
            })
            .collect();
        let kpis: Vec<Value> = kpi_ids
            .iter()
            .map(|kpi| {
                let first = |field: &str, fallback: Value| {
                    runs.iter()
                        .map(|run| value_in(run, "kpis", "id", kpi, field))
                        .find(|v| !v.is_null())
                        .unwrap_or(fallback)
                };
                let values = runs
                    .iter()
                    .map(|run| value_in(run, "kpis", "id", kpi, "value"))
                    .collect::<Vec<_>>();
                let unit = first("unit", json!(""));
                let deltas = values
                    .iter()
                    .enumerate()
                    .map(|(i, value)| {
                        if i == 0
                            || value_in(&runs[i], "kpis", "id", kpi, "unit")
                                != value_in(&runs[0], "kpis", "id", kpi, "unit")
                        {
                            return None;
                        }
                        Some(ranking::plain_difference(
                            values[0].as_f64()?,
                            value.as_f64()?,
                        ))
                    })
                    .collect::<Vec<_>>();
                json!({
                    "id": kpi,
                    "values": values,
                    "deltas": if comparable { deltas } else { vec![] },
                    "label": first("label", kpi.clone()),
                    "unit": unit,
                })
            })
            .collect();
        let briefs: Vec<Value> = runs.iter().map(run_brief).collect();
        let scores = runs
            .iter()
            .map(|run| run["score"].clone())
            .collect::<Vec<_>>();
        Ok(json!({
            "ok": true,
            "runs": briefs,
            "side_by_side": !comparable,
            "baseline_run": comparable.then_some(&runs[0]["id"]),
            "score_deltas": if comparable { ranking::score_deltas(&scores) } else { vec![] },
            "constraints": constraints,
            "kpis": kpis,
            "judged_by": if rejudged { runs[0]["id"].clone() } else { Value::Null },
        }))
    }

    /// Model defaults < parent dataset < profile < overrides < the dataset's
    /// own settings, later wins; with the layer each field came from.
    fn layered(
        &self,
        dataset: &str,
        profile: &Value,
        overrides: &Value,
        own: &Value,
    ) -> Result<(Value, Value), ServiceError> {
        let parent: Option<String> = self
            .conn
            .query_row(
                "SELECT p.settings FROM wb_datasets d JOIN wb_datasets p ON p.id = d.parent
                 WHERE d.id=?1",
                params![dataset],
                |r| r.get(0),
            )
            .optional()?;
        let parent = parent.and_then(|p| serde_json::from_str::<Value>(&p).ok());
        Ok(settings::merge_traced(&[
            ("model", Some(&settings::standard())),
            ("parent", parent.as_ref()),
            ("profile", Some(profile)),
            ("overrides", Some(overrides)),
            ("dataset", Some(own)),
        ]))
    }

    fn input_identity(&self, dataset: &str) -> Result<Value, ServiceError> {
        self.input_choice(dataset, &Value::Null)
    }

    fn input_choice(&self, dataset: &str, choice: &Value) -> Result<Value, ServiceError> {
        let mut query = self.conn.prepare("SELECT a.revision,a.source,a.plan,c.binding,d.held_out,o.problem,
            (SELECT name FROM problem_revisions p WHERE p.problem=o.problem ORDER BY revision DESC LIMIT 1)
            FROM active_input a JOIN wb_datasets d ON d.id=a.dataset LEFT JOIN revision_check c ON c.revision=a.revision
            LEFT JOIN revisions rev ON rev.id=c.binding->>'revision'
            LEFT JOIN formulations f ON f.directory=rev.project_id AND f.file=c.binding->>'file'
            LEFT JOIN formulation_owner o ON o.formulation=f.id WHERE a.dataset=?1 ORDER BY c.binding")?;
        let mut rows = query.query([dataset])?;
        let mut input = Value::Null;
        let mut options = Vec::new();
        while let Some(r) = rows.next()? {
            if input.is_null() {
                input = json!({"dataset":dataset,"revision":r.get::<_,String>(0)?,"source":r.get::<_,Option<String>>(1)?,"plan":r.get::<_,Option<String>>(2)?,"held_out":r.get::<_,bool>(4)?});
            }
            if let Some(raw) = r.get::<_, Option<String>>(3)? {
                let binding: Value = serde_json::from_str(&raw)
                    .map_err(|_| ServiceError::new("invalid_check", "Unreadable check"))?;
                options.push(json!({"association":binding,"check_owner":r.get::<_,Option<String>>(5)?,"check_owner_name":r.get::<_,Option<String>>(6)?}));
            }
        }
        if input.is_null() {
            return Err(ServiceError::new("unknown_dataset", dataset));
        }
        let selected = if choice.is_null() {
            options.first().filter(|_| options.len() == 1)
        } else {
            Some(
                options
                    .iter()
                    .find(|o| choice.is_string() && o["association"]["artifact"] == *choice)
                    .ok_or_else(|| {
                        ServiceError::new(
                            "stale_preview",
                            "Choose a check linked to this input revision",
                        )
                    })?,
            )
        };
        if let Some(value) = selected {
            input
                .as_object_mut()
                .unwrap()
                .extend(value.as_object().unwrap().clone());
        }
        input["checks"] = Value::Array(options);
        Ok(input)
    }

    fn verify_preview(args: &Value, token: &Value) -> Result<(), ServiceError> {
        if args
            .get("preview_token")
            .is_some_and(|expected| expected != token || !expected.is_string())
        {
            return Err(ServiceError::new(
                "stale_preview",
                "Inputs, settings or build changed. Review the selection again.",
            ));
        }
        Ok(())
    }

    /// The settings a solve of `dataset` would use, and where each field
    /// came from, without starting it.
    fn effective_settings(&mut self, args: &Value) -> Result<Value, ServiceError> {
        self.resolve_run(args).map(|(preview, _)| preview)
    }

    fn resolve_run(&self, args: &Value) -> Result<(Value, PathBuf), ServiceError> {
        let dataset = args["dataset"]
            .as_str()
            .ok_or_else(|| invalid_argument("a dataset id"))?;
        let (owner, _, own, _) = self.wb_dataset(dataset)?;
        let current = known_digest(&engine_for(&self.conn, &owner)?)?;
        let (model, build) = match (args.get("model"), args.get("build")) {
            (None, None) => (owner.as_str(), current.as_str()),
            (Some(Value::String(model)), Some(Value::String(build))) => {
                (model.as_str(), build.as_str())
            }
            _ => return Err(invalid_argument("model and build together")),
        };
        let engine = self.compatible_engine(&owner, &current, model, build)?;
        let overrides = settings::check(Some(&args["overrides"]).filter(|o| !o.is_null()))?;
        let profile =
            self.submitted_profile(args, model, args["profile"].as_str().unwrap_or_default())?;
        let (config, sources) = self.layered(dataset, &profile.settings, &overrides, &own)?;
        let mut preview = json!({"ok":true,"settings":config,"sources":sources,"model":model,
            "input":self.input_identity(dataset)?,"input_model":owner,"build":build,
            "problem":args["problem"],"problem_revision":args["problem_revision"],"network_block":road_network_block(&self.conn)?,
            "profile":profile.id,"profile_name":profile.name,"profile_revision":profile.revision});
        preview["preview_token"] = json!(hex_digest(preview.to_string().as_bytes()));
        Ok((preview, engine))
    }

    fn require_current_build(&self, model: &str) -> Result<(), ServiceError> {
        let registered = self
            .conn
            .query_row(
                "SELECT source, version FROM wb_models WHERE id=?1 AND engine != ''",
                [model],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()?;
        if let Some((source, version)) = registered
            && custom::changed_since(&source, &version) == true
        {
            return Err(ServiceError::new(
                "stale_build",
                "The source changed after the last build. Rebuild before solving.",
            ));
        }
        Ok(())
    }

    /// Records a run and starts it: an evaluate at once, a solve through the
    /// queue by priority. The run worker reads the dataset when it starts,
    /// measures roads, runs the engine and records the outcome.
    fn start_run(
        &mut self,
        cmd: &Command,
        dataset: &str,
        solving: bool,
        overrides: Option<&Value>,
        (optimizer, profile): (Option<&str>, &str),
        priority: i64,
    ) -> Result<Value, ServiceError> {
        let (_, _, own, _) = self.wb_dataset(dataset)?;
        let (model, engine, preview) = if let Some(model) = optimizer {
            (model.to_owned(), engine_for(&self.conn, model)?, None)
        } else {
            let (preview, engine) = self.resolve_run(&cmd.args)?;
            Self::verify_preview(&cmd.args, &preview["preview_token"])?;
            (
                preview["model"]
                    .as_str()
                    .ok_or_else(|| invalid_argument("model"))?
                    .to_owned(),
                engine,
                Some(preview),
            )
        };
        // Matrix runs were checked together before any cells were queued.
        if solving && optimizer.is_none() {
            self.require_current_build(&model)?;
        }
        let overrides = settings::check(overrides)?;
        let roads = self.roads_status(dataset)?;
        if roads["due"] == true {
            Self::require_roads(roads["blocked"].as_str())?;
        }
        let described = described(self, &model)?;
        let travels = described["roads"] == true;
        let profile = self.submitted_profile(&cmd.args, &model, profile)?;
        let (mut config, sources) = self.layered(dataset, &profile.settings, &overrides, &own)?;
        config["sources"] = sources;
        if let Some(preview) = preview {
            config["input_model"] = preview["input_model"].clone();
            config["expected_build"] = preview["build"].clone();
            config["preview_token"] = preview["preview_token"].clone();
        }
        config["profile_revision"] = json!(profile.revision);
        settings::check_weight_names(&described, &config["weights"])?;
        settings::check_params(&described, &config["params"])?;
        if travels {
            let cache = self
                .roads_cache()
                .ok_or_else(|| ServiceError::new("storage", "no service database"))?;
            let measured: Option<String> = self
                .conn
                .query_row(
                    "SELECT plan FROM active_input WHERE dataset=?1 AND source IS NOT plan",
                    [dataset],
                    |r| r.get(0),
                )
                .optional()?;
            let version: Option<String> = self.conn.query_row("SELECT network FROM measured_input m JOIN dataset_head h ON h.id=m.revision WHERE h.dataset=?1 AND m.plan=?2",params![dataset,measured],|r|r.get(0)).optional()?;
            config["roads"] = json!({"cache_dir":cache,"measured":measured,"measurement":datasets::parse(version,Value::Null)});
            let plan = self.dataset_plan(self.wb_dataset(dataset)?.3.as_deref())?;
            if let Some(pinned) = Self::pinned_roads(&cache, &described, &plan) {
                config["roads"]["pinned"] = json!(pinned.name);
            }
        }
        let db_path = self
            .conn
            .path()
            .map(PathBuf::from)
            .ok_or_else(|| ServiceError::new("storage", "no service database"))?;
        // The run keeps the engine it was started with: a custom model
        // registered again later builds a new one.
        config["engine"] = json!(engine);
        let run_id = studio_project::RunId::generate().0;
        self.conn.execute(
            "INSERT INTO wb_runs (id, dataset, model, kind, profile, config, overrides, priority,
                                  status, created_at, submitted_project, submitted_by, judge_config)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12,
                     CASE WHEN ?4='solve' AND NOT EXISTS(SELECT 1 FROM wb_models WHERE id=?3) THEN ?6 END)",
            params![
                run_id,
                dataset,
                model,
                if solving { "solve" } else { "evaluate" },
                profile.id,
                config.to_string(),
                overrides.to_string(),
                priority,
                if solving { "queued" } else { "solving" },
                now(),
                cmd.project.as_ref().map(|id| id.as_str()),
                cmd.actor
            ],
        )?;
        self.pin_problem(cmd, "run", &run_id)?;
        if !solving {
            // An evaluate answers within its command, as upstream's does:
            // the run comes back scored, or with the reason it was not.
            self.conn.execute(
                "UPDATE wb_runs SET started_at=?1 WHERE id=?2",
                params![now(), run_id],
            )?;
            let store = RunStore {
                conn: &self.conn,
                artifacts: &self.artifacts,
            };
            run_now(
                &self.queue.immediate(&config["solve"])?,
                &store,
                &run_id,
                &self.queue,
            );
            let run = run_view(self, &run_id, false, 3)?;
            // Commit the failed evaluation and its receipt, but report the refusal to the caller.
            if let Some(code) = run["error"]["code"].as_str() {
                return Ok(
                    json!({"ok":false,"code":code,"error":run["error"]["message"],"run":run}),
                );
            }
            return Ok(json!({"ok": true, "run": run}));
        }
        // Workers use their own connections, so queued solves start once
        // this command's transaction commits (`workbench_committed`).
        self.wb_kick = Some(db_path);
        Ok(json!({"ok": true, "run": brief(self, &run_id)?}))
    }

    /// Resume admitted work after binding the service socket, without replaying a solve.
    pub fn resume_workbench(&self) {
        if let Some(path) = self.conn.path() {
            kick(&self.queue, Path::new(path));
        }
    }

    /// Starts queued solves into free slots once the command that queued
    /// them commits. A rolled-back command started nothing.
    pub(crate) fn workbench_committed(&mut self, committed: bool) {
        if let Some(directory) = self.removed_engine.take()
            && committed
        {
            let _ = std::fs::remove_dir_all(directory);
        }
        if let Some(db_path) = self.wb_kick.take()
            && committed
        {
            kick(&self.queue, &db_path);
        }
    }

    pub(super) fn workbench(&mut self, cmd: &Command) -> Result<Value, ServiceError> {
        // The native confirmation belongs to the desktop. Hermes owns its own prompts.
        if cmd.actor == "ui"
            && matches!(
                cmd.op.as_str(),
                "workbench.dataset_delete" | "workbench.profile_delete" | "workbench.model_remove"
            )
        {
            if cmd.args["confirmed"] != true {
                return Err(ServiceError::new(
                    "confirm_required",
                    "Confirm deletion first",
                ));
            }
            if cmd.op == "workbench.dataset_delete" {
                let id = cmd.args["dataset"]
                    .as_str()
                    .ok_or_else(|| invalid_argument("a dataset id"))?;
                let count: u64 = self.conn.query_row(
                    "SELECT count(*) FROM wb_runs WHERE dataset=?1",
                    [id],
                    |row| row.get(0),
                )?;
                if cmd.args["expected_runs"].as_u64() != Some(count) {
                    return Err(ServiceError::new(
                        "confirm_required",
                        "The run count changed. Review the dataset before deleting it.",
                    ));
                }
            }
        }
        // Run and variant provenance comes from the submitting envelope.
        match cmd.op.as_str() {
            op @ ("workbench.variant_source"
            | "workbench.variant_draft_save"
            | "workbench.variant_drafts"
            | "workbench.variant_draft_discard"
            | "workbench.variant_review"
            | "workbench.variant_create") => return self.variant(&cmd.args, op, &cmd.actor),
            "workbench.variant_check" => return self.variant_check(&cmd.args),
            "workbench.experiment_final" => return self.final_experiment(cmd),
            "workbench.experiment_create" => return self.create_experiment(cmd),
            "workbench.draft_submit" => return self.draft_submit(cmd),
            "workbench.solve" | "workbench.evaluate" => {
                let args = &cmd.args;
                let dataset = args["dataset"]
                    .as_str()
                    .ok_or_else(|| invalid_argument("a dataset id"))?;
                let priority = match &args["priority"] {
                    Value::Null => 5,
                    value => value
                        .as_i64()
                        .filter(|p| (0..=10).contains(p))
                        .ok_or_else(|| {
                            ServiceError::new(
                                "invalid_priority",
                                "priority is a whole number from 0 (last) to 10 (first)",
                            )
                        })?,
                };
                let profile = args["profile"].as_str().unwrap_or_default();
                let overrides = Some(&args["overrides"]).filter(|o| o.is_object());
                return self.start_run(
                    cmd,
                    dataset,
                    cmd.op == "workbench.solve",
                    overrides,
                    (None, profile),
                    priority,
                );
            }
            _ => {}
        }
        self.workbench_op(cmd.op.as_str(), &cmd.args)
    }

    pub(super) fn workbench_op(&mut self, op: &str, args: &Value) -> Result<Value, ServiceError> {
        match op {
            "workbench.impact" => self.impact(args),
            "workbench.related" => self.related(args),
            "workbench.compatible" => self.compatible(args),
            "workbench.drafts" => self.drafts(),
            "workbench.draft_save" => self.draft_save(args),
            "workbench.draft_delete" => self.draft_delete(args),
            "workbench.watch" => watch::poll(&self.conn, args),
            "workbench.trends" => self.trends(args),
            "workbench.experiment_plan" => self.experiment_plan(args),

            "workbench.experiment"
            | "workbench.experiment_export"
            | "workbench.experiment_save_finding"
            | "workbench.experiment_cancel"
            | "workbench.experiment_delete" => self.experiment(op, args),
            "workbench.status" => {
                let exe = engine_path(&self.conn)?;
                let version = stock_version(&exe)?;
                let count = |status: &str| -> Result<i64, ServiceError> {
                    Ok(self.conn.query_row(
                        "SELECT count(*) FROM wb_runs WHERE status=?1",
                        params![status],
                        |r| r.get(0),
                    )?)
                };
                let models: Vec<Value> = version["models"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|m| m["id"].clone())
                    .collect();
                Ok(json!({"ok": true, "status": {
                    "custom_models": custom::compatibility(),
                    "engine": {
                        "installed": true,
                        "path": exe.display().to_string(),
                        "version": version["version"],
                        "expected_version": ENGINE_VERSION,
                        "models": models,
                    },
                    "queued": count("queued")?,
                    "solving": count("solving")?,
                    "parallel_solves": self.queue.slots(),
                }}))
            }
            "workbench.roads" => {
                let dataset = args["dataset"]
                    .as_str()
                    .ok_or_else(|| invalid_argument("a dataset id"))?;
                Ok(json!({"ok": true, "roads": self.roads_status(dataset)?}))
            }
            "workbench.models" => {
                let catalog = catalog(self)?;
                let mut out = Vec::new();
                for described in &catalog {
                    let id = described["model"].as_str().unwrap_or_default();
                    let mut card = self.model_card(described)?;
                    card["latest_run"] = latest_solve(self, id)?;
                    out.push(card);
                }
                let mut reply = json!({"ok": true, "models": out});
                if let Some(list) = args["list"].as_str() {
                    reply["list"] = json!(list);
                    reply["records"] = self.catalog_records(list, &out)?;
                }
                Ok(reply)
            }
            "workbench.model" => {
                let model = args["model"]
                    .as_str()
                    .ok_or_else(|| invalid_argument("a model id"))?
                    .to_string();
                let described = described(self, &model)?;
                let mut datasets = Vec::new();
                let mut stmt = self
                    .conn
                    .prepare("SELECT id FROM wb_datasets WHERE model=?1 ORDER BY created_at DESC, rowid DESC")?;
                let ids: Vec<String> = stmt
                    .query_map(params![model], |r| r.get(0))?
                    .collect::<Result<_, _>>()?;
                drop(stmt);
                for id in ids {
                    let record = self.dataset_record(&id)?;
                    datasets.push(self.dataset_view(&record, false)?);
                }
                let profiles: Vec<Value> = self
                    .profiles_of(&model)?
                    .iter()
                    .map(profiles::profile_view)
                    .collect();
                let default_profile = self.profile_record(&model, None)?.id;
                let mut card = self.model_card(&described)?;
                for key in [
                    "constraints",
                    "parameters",
                    "tables",
                    "kpis",
                    "size",
                    "roads",
                    "edits",
                ] {
                    card[key] = described[key].clone();
                }
                card["build_identity"] = described["build_identity"].clone();
                card["demo_ids"] = described["demos"].clone();
                card["datasets"] = Value::Array(datasets);
                card["profiles"] = Value::Array(profiles);
                if args["include_versions"] == true {
                    card["version_choices"] = if card["build"] == "" {
                        json!([])
                    } else {
                        self.version_choices(&model)?
                    };
                }
                card["default_profile"] = json!(default_profile);
                card["latest_run"] = latest_solve(self, &model)?;
                Ok(json!({"ok": true, "model": card}))
            }
            "workbench.run" => {
                let id = args["run"]
                    .as_str()
                    .ok_or_else(|| invalid_argument("a run id"))?;
                if id.starts_with("execution-") {
                    let (artifact, revision, file): (String, String, String) = self
                        .conn
                        .query_row(
                            "SELECT artifact,revision,file FROM formulation_execution WHERE id=?1",
                            [id],
                            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                        )
                        .optional()?
                        .ok_or_else(|| {
                            ServiceError::new("unknown_run", "No such formulation execution")
                        })?;
                    let result = self.artifact_json(&artifact)?;
                    if result["revision"] != revision || result["file"] != file {
                        return Err(ServiceError::new(
                            "invalid_artifact",
                            "Report does not belong to this formulation revision",
                        ));
                    }
                    // The input revision a check was about, by name while it exists.
                    let checked = self
                        .conn
                        .query_row(
                            "SELECT d.id,d.name,(SELECT ordinal FROM dataset_revision WHERE id=?2) FROM wb_datasets d WHERE d.id=?1",
                            params![result["candidate"]["dataset"].as_str(),result["candidate"]["dataset_revision"].as_str()],
                            |r| Ok(json!({"dataset":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,"revision":r.get::<_,Option<i64>>(2)?})),
                        )
                        .optional()?;
                    return Ok(
                        json!({"ok":true,"execution":{"id":id,"artifact":artifact,"result":result,"checked":checked}}),
                    );
                }
                let max_matches = match &args["max_matches"] {
                    Value::Null => 3,
                    value => value.as_u64().filter(|max| *max <= 50).ok_or_else(|| {
                        ServiceError::new("invalid_max_matches", "max_matches must be 0..=50")
                    })?,
                };
                Ok(json!({
                    "ok": true,
                    "run": run_view(
                        self,
                        id,
                        args["include_plan"].as_bool().unwrap_or(false),
                        max_matches as usize,
                    )?
                }))
            }
            "workbench.runs" => {
                // A desktop asks again every few seconds. Nothing written since
                // means nothing to read, and the same listing is not resent.
                let known = args["known"]
                    .as_str()
                    .map(|token| token.split_once('/').unwrap_or_default());
                let stamp = listing_stamp(&self.conn, args)?;
                if known.is_some_and(|(at, _)| at == stamp) {
                    return Ok(json!({"ok":true,"unchanged":true,"token":args["known"]}));
                }
                let mut runs = Vec::new();
                let found = project_runs(
                    self,
                    "WHERE (?2 = '' OR r.dataset = ?2) AND (?3 = '' OR r.model = ?3) AND (?4 = '' OR r.status = ?4)
                       AND (?5 = '' OR o.problem = ?5) AND (NOT ?6 OR o.problem IS NULL)
                     ORDER BY r.rowid DESC",
                    params![
                        false,
                        args["dataset"].as_str().unwrap_or_default(),
                        args["model"].as_str().unwrap_or_default(),
                        args["status"].as_str().unwrap_or_default(),
                        args["problem"].as_str().unwrap_or_default(),
                        args["unfiled"].as_bool().unwrap_or(false),
                    ],
                )?;
                runs.extend(found.iter().map(run_brief));
                let mut executions = Vec::new();
                if ["dataset", "model", "problem", "status"]
                    .iter()
                    .all(|key| args[*key].as_str().unwrap_or_default().is_empty())
                    && args["unfiled"] != true
                {
                    self.index_formulations()?;
                    let mut query=self.conn.prepare(&format!("SELECT e.id,e.revision,e.file,e.artifact,e.mode,e.status,e.objective,e.created,p.name,p.id,e.source,e.mapping,
                        (SELECT {} FROM formulation_versions v WHERE v.formulation=f.id AND v.digest=e.source LIMIT 1),o.problem,
                        (SELECT name FROM problem_revisions WHERE problem=o.problem ORDER BY revision DESC LIMIT 1)
                        FROM formulation_execution e JOIN revisions r ON r.id=e.revision JOIN projects p ON p.id=r.project_id
                        LEFT JOIN formulations f ON f.directory=p.id AND f.file=e.file LEFT JOIN formulation_owner o ON o.formulation=f.id
                        ORDER BY e.rowid DESC LIMIT 101 OFFSET ?1",problems::VERSION))?;
                    executions=query.query_map([args["execution_offset"].as_u64().unwrap_or_default()],|row|Ok(json!({
                        "id":row.get::<_,String>(0)?,"revision":row.get::<_,String>(1)?,"file":row.get::<_,String>(2)?,"artifact":row.get::<_,String>(3)?,
                        "kind":row.get::<_,Option<String>>(4)?,"status":row.get::<_,Option<String>>(5)?,"score":row.get::<_,Option<String>>(6)?,"created_at":row.get::<_,String>(7)?,
                        "project_name":row.get::<_,String>(8)?,"directory":row.get::<_,String>(9)?,"source":row.get::<_,Option<String>>(10)?,"mapping":row.get::<_,Option<String>>(11)?,
                        "version":row.get::<_,Option<i64>>(12)?,"problem":row.get::<_,Option<String>>(13)?,"problem_name":row.get::<_,Option<String>>(14)?
                    })))?.collect::<rusqlite::Result<Vec<_>>>()?;
                }
                let more = executions.len() > 100;
                executions.truncate(100);
                let reply = json!({"ok": true, "runs": runs,"executions":executions,"more_executions":more});
                let Some((_, content)) = known else {
                    return Ok(reply);
                };
                let now = hex_digest(reply.to_string().as_bytes());
                let token = format!("{stamp}/{now}");
                if now == content {
                    return Ok(json!({"ok":true,"unchanged":true,"token":token}));
                }
                let mut reply = reply;
                reply["token"] = json!(token);
                Ok(reply)
            }
            "workbench.run_update" => {
                let id = args["run"]
                    .as_str()
                    .ok_or_else(|| invalid_argument("a run id"))?;
                let label = args["label"]
                    .as_str()
                    .ok_or_else(|| invalid_argument("a label"))?;
                if label.chars().count() > 120 {
                    return Err(ServiceError::new(
                        "invalid_label",
                        "a run's name is text of at most 120 characters",
                    ));
                }
                let current = brief(self, id)?;
                if let Some(expected) = args.get("expected_label")
                    && expected.as_str() != Some(current["label"].as_str().unwrap_or_default())
                {
                    return Err(ServiceError::new(
                        "stale",
                        "The run name changed. Review the saved name before renaming.",
                    ));
                }
                // An empty name goes back to naming the run by its time.
                self.conn.execute(
                    "UPDATE wb_runs SET label=?1 WHERE id=?2",
                    params![label.trim(), id],
                )?;
                Ok(json!({"ok": true, "run": brief(self, id)?}))
            }
            "workbench.cancel" => {
                let id = args["run"]
                    .as_str()
                    .ok_or_else(|| invalid_argument("a run id"))?;
                let status: String = self
                    .conn
                    .query_row("SELECT status FROM wb_runs WHERE id=?1", params![id], |r| {
                        r.get(0)
                    })
                    .optional()?
                    .ok_or_else(|| ServiceError::new("unknown_run", format!("no run {id:?}")))?;
                match status.as_str() {
                    // Never started: it ends now, with nothing to keep.
                    "queued" => {
                        self.conn.execute(
                            "UPDATE wb_runs SET status='incomplete', termination='cancelled', error=?1, finished_at=?2
                             WHERE id=?3 AND status='queued'",
                            params![
                                json!({"code": "cancelled", "message": "cancelled before it started"})
                                    .to_string(),
                                now(),
                                id
                            ],
                        )?;
                    }
                    "solving" => {
                        // The engine stops at the control line and still
                        // emits its best plan; the worker records it as
                        // incomplete.
                        let held = self
                            .queue
                            .jobs
                            .lock()
                            .unwrap()
                            .get_mut(id)
                            .map(Job::cancel)
                            .is_some();
                        if !held {
                            // Nothing drives this run anymore (a dead
                            // worker): it fails instead of solving forever.
                            self.conn.execute(
                                "UPDATE wb_runs SET status='failed', error=?1, finished_at=?2
                                 WHERE id=?3 AND status='solving'",
                                params![
                                    json!({"code": "solve_interrupted",
                                           "message": "the solve stopped before it finished"})
                                    .to_string(),
                                    now(),
                                    id
                                ],
                            )?;
                        }
                    }
                    finished => {
                        return Err(ServiceError::new(
                            "finished",
                            format!("run {id} already finished ({finished})"),
                        ));
                    }
                }
                Ok(json!({"ok": true, "run": brief(self, id)?}))
            }
            "workbench.explain" => {
                let id = args["run"]
                    .as_str()
                    .ok_or_else(|| invalid_argument("a run id"))?;
                let limit = match &args["limit"] {
                    Value::Null => 20,
                    value => value
                        .as_u64()
                        .filter(|l| (1..=200).contains(l))
                        .ok_or_else(|| {
                            ServiceError::new("invalid_limit", "limit must be 1..=200")
                        })?,
                } as usize;
                let run = run_record(self, id)?;
                let analysis = run["analysis"].as_array().cloned().unwrap_or_default();
                let constraint = args["constraint"].as_str().unwrap_or_default();
                let entity = args["entity"].as_str().unwrap_or_default();
                if !constraint.is_empty() {
                    let found = analysis
                        .iter()
                        .find(|c| c["name"] == *constraint)
                        .ok_or_else(|| {
                            let known: Vec<&str> =
                                analysis.iter().filter_map(|c| c["name"].as_str()).collect();
                            ServiceError::new(
                                "unknown_constraint",
                                format!(
                                    "run {id} has no constraint {constraint:?}; it has {}",
                                    known.join(", ")
                                ),
                            )
                        })?;
                    return Ok(json!({
                        "ok": true,
                        "run_id": id,
                        "constraints": [trimmed(found, limit)],
                    }));
                }
                if !entity.is_empty() {
                    // Matches that name the entity: by its id exactly, or
                    // anywhere in its label.
                    let needle = entity.to_lowercase();
                    let names = |e: &Value| {
                        id_text(&e["id"]).to_lowercase() == needle
                            || e["label"]
                                .as_str()
                                .is_some_and(|l| l.to_lowercase().contains(&needle))
                    };
                    // A missing entity in a sampled list is not proof of absence.
                    let partial = analysis.iter().any(|item| {
                        item["match_count"]
                            .as_u64()
                            .is_none_or(|total| total > recorded_count(item) as u64)
                    });
                    let hits: Vec<Value> = analysis
                        .iter()
                        .filter_map(|item| {
                            let mut matches = Vec::new();
                            let mut matching_count = 0;
                            for m in item["matches"].as_array().into_iter().flatten() {
                                if m["entities"]
                                    .as_array()
                                    .is_some_and(|es| es.iter().any(names))
                                {
                                    matching_count += 1;
                                    if matches.len() < limit {
                                        matches.push(m.clone());
                                    }
                                }
                            }
                            (!matches.is_empty()).then(|| {
                                let mut hit = trimmed(item, 0);
                                hit["matching_count"] = json!(matching_count);
                                hit["matches"] = Value::Array(matches);
                                hit
                            })
                        })
                        .collect();
                    return Ok(json!({
                        "ok": true,
                        "run_id": id,
                        "entity": entity,
                        "partial": partial,
                        "constraints": hits,
                    }));
                }
                // Every constraint that costs the plan something.
                let costly: Vec<Value> = analysis
                    .iter()
                    .filter(|c| c["score"].as_str().is_some_and(|s| !zero_score(s)))
                    .map(|c| trimmed(c, 0))
                    .collect();
                Ok(json!({"ok": true, "run_id": id, "constraints": costly}))
            }
            "workbench.compare" => {
                let ids: Vec<&str> = args["runs"]
                    .as_array()
                    .ok_or_else(|| invalid_argument("at least two run ids"))?
                    .iter()
                    .map(|id| id.as_str().ok_or_else(|| invalid_argument("run ids")))
                    .collect::<Result<_, _>>()?;
                if ids.len() < 2 {
                    return Err(ServiceError::new(
                        "too_few",
                        "compare needs at least two runs",
                    ));
                }
                let mut runs = Vec::new();
                for id in &ids {
                    runs.push(run_record(self, id)?);
                }
                self.compare(runs)
            }
            "workbench.optimizer_preview" => self.optimizer_preview(args),
            "workbench.export_optimizer" => self.export_optimizer(args),
            "workbench.export_dispatch" => {
                let path = args["path"]
                    .as_str()
                    .filter(|path| std::path::Path::new(path).is_absolute())
                    .ok_or_else(|| {
                        ServiceError::new("invalid_path", "Enter the full path to a new folder.")
                    })?;
                let destination =
                    crate::optimizer::export_dispatch(path, self.service_dir().as_deref())?;
                Ok(json!({"ok":true, "path":destination, "status":"exported"}))
            }
            "workbench.export" => {
                let path = args["path"]
                    .as_str()
                    .ok_or_else(|| invalid_argument("an export path"))?;
                if args["run"].is_string() == args["dataset"].is_string() {
                    return Err(ServiceError::new(
                        "one_source",
                        "give exactly one of run or dataset",
                    ));
                }
                let payload = if let Some(run) = args["run"].as_str() {
                    let run = run_record(self, run)?;
                    let digest = run["plan_digest"].as_str().unwrap_or_default().to_string();
                    if digest.is_empty() {
                        return Err(ServiceError::new(
                            "not_solved_yet",
                            "this run has no plan yet",
                        ));
                    }
                    self.artifact_json(&digest)?
                } else {
                    let dataset = args["dataset"].as_str().unwrap_or_default();
                    self.dataset_plan(self.wb_dataset(dataset)?.3.as_deref())?
                };
                Ok(json!({"ok": true, "path": self.write_json(path, &payload)?}))
            }
            // Before the dataset prefix, which would take it.
            "workbench.dataset_table" => self.dataset_table(args),
            op if op.starts_with("workbench.dataset") => self.datasets_op(op, args),
            op if op.starts_with("workbench.profile_") => self.profiles_op(op, args),
            "workbench.model_preview"
            | "workbench.model_register"
            | "workbench.model_build"
            | "workbench.model_remove" => self.custom_op(op, args),
            "workbench.view"
            | "workbench.move_preview"
            | "workbench.move_apply"
            | "workbench.edits"
            | "workbench.changes"
            | "workbench.fill"
            | "workbench.fill_apply" => self.insight_op(op, args),
            "workbench.settings" => self.effective_settings(args),
            _ => Err(ServiceError::new("unknown_op", format!("unknown op {op}"))),
        }
    }

    // Keep indexes cheap even for large plans: load the selected record's data only on open.
    fn catalog_records(&self, list: &str, models: &[Value]) -> Result<Value, ServiceError> {
        let sql = match list {
            "datasets" => {
                "SELECT id, model, name, created_at, origin, 0, tags FROM wb_datasets
                ORDER BY CAST(created_at AS INTEGER) DESC, rowid DESC"
            }
            "profiles" => {
                "SELECT id, model, name, updated_at, description, is_default, NULL FROM wb_profiles
                ORDER BY CAST(updated_at AS INTEGER) DESC, rowid DESC"
            }
            _ => return Err(invalid_argument("datasets or profiles")),
        };
        let mut stmt = self.conn.prepare(sql)?;
        let mut rows = stmt.query([])?;
        let mut records = Vec::new();
        while let Some(row) = rows.next()? {
            let id: String = row.get(1)?;
            if let Some(model) = models.iter().find(|m| m["id"] == id) {
                let mut record = json!({
                    "id": row.get::<_, String>(0)?, "model_id": &id, "model_name": model["name"],
                    "name": row.get::<_, String>(2)?, "time": row.get::<_, String>(3)?,
                    "detail": row.get::<_, String>(4)?, "is_default": row.get::<_, bool>(5)?,
                });
                if list == "datasets" {
                    record["tags"] = datasets::parse(row.get(6)?, json!([]));
                    let facts = self.dataset_facts(&row.get::<_, String>(0)?)?;
                    for (key, value) in facts.as_object().into_iter().flatten() {
                        record[key] = value.clone();
                    }
                }
                if list == "profiles" {
                    let facts = self.profile_facts(&id, &row.get::<_, String>(0)?)?;
                    for (key, value) in facts.as_object().into_iter().flatten() {
                        record[key] = value.clone();
                    }
                }
                records.push(record);
            }
        }
        Ok(Value::Array(records))
    }

    /// What the catalog shows of a model: its kind, summary, levels, demos
    /// and how many datasets it has.
    fn model_card(&self, described: &Value) -> Result<Value, ServiceError> {
        let id = described["model"].as_str().unwrap_or_default();
        let datasets: i64 = self.conn.query_row(
            "SELECT count(*) FROM wb_datasets WHERE model=?1",
            params![id],
            |r| r.get(0),
        )?;
        // An imported model has no engine of Studio's yet, so nothing to
        // compare its project against: whether it changed is unknown.
        let custom: Option<(String, String, String)> = self
            .conn
            .query_row(
                "SELECT source, CASE WHEN engine = '' THEN '' ELSE version END, warnings
                 FROM wb_models WHERE id=?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let constraints = described["constraints"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        let level = |level: &str| constraints.iter().filter(|c| c["level"] == level).count();
        Ok(json!({
            "id": id,
            "kind": if custom.is_some() { "custom" } else { "stock" },
            "name": described["name"],
            "version": described["version"],
            "source": custom.as_ref().map(|c| c.0.clone()),
            // What the registered engine was built from; a rebuild changes it.
            "build": custom.as_ref().map(|c| c.1.clone()),
            "changed": custom.as_ref().map(|(source, version, _)| match version.as_str() {
                "" => Value::Null,
                version => custom::changed_since(source, version),
            }),
            "warnings": custom.as_ref().and_then(|c| serde_json::from_str::<Value>(&c.2).ok()),
            "summary": described["summary"],
            "demo_info": datasets::demo_info(described),
            "view": described["view"],
            "constraints": constraints.len(),
            "levels": {"hard": level("hard"), "medium": level("medium"), "soft": level("soft")},
            "demos": described["demos"],
            "weights": described["weights"],
            "datasets": datasets,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::roads_due;
    use serde_json::json;

    #[test]
    fn cached_networks_cover_smaller_areas_only_in_their_own_mode() {
        let cache = std::env::temp_dir().join(format!("studio-coverage-{}", std::process::id()));
        std::fs::create_dir(&cache).unwrap();
        let places = [[45.4, 9.1], [45.5, 9.2]];
        for name in [
            "44_8_46_10.json",
            "45_9_46_10.json",
            "45_9_46_10~foot.json",
            "45_9_46_10.json.part",
        ] {
            std::fs::File::create(cache.join(name)).unwrap();
        }
        let covering = |mode| super::streets::covering(&cache, &places, mode).map(|p| p.0);
        assert_eq!(covering("car"), Some(cache.join("45_9_46_10.json")));
        assert_eq!(covering("foot"), Some(cache.join("45_9_46_10~foot.json")));
        assert_eq!(covering("bicycle"), None);
        assert!(super::streets::covering(&cache, &[[43., 9.]], "car").is_none());
        std::fs::remove_dir_all(cache).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn engine_discovery_rejects_non_engines_and_strips_caller_environment() {
        let error = super::stock_version(std::path::Path::new("/bin/true")).unwrap_err();
        assert_eq!(error.code, "not_installed");
        let child = super::spawn_engine(std::path::Path::new("/usr/bin/env"), &[]).unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        assert!(output.stdout.is_empty());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn engine_refusals_keep_their_code_and_detail_on_nonzero_exit() {
        let run = super::run_sync(
            std::path::Path::new("/bin/sh"),
            &["-c", r#"printf '%s\n' '{"event":"error","error":{"code":"invalid_dataset","message":"unknown employee","issues":["e42"]}}'; exit 1"#],
            None,
            std::time::Duration::from_secs(5),
        ).unwrap();
        let error = run.refusal().unwrap();
        assert_eq!(error.code, "invalid_dataset");
        assert_eq!(error.message, "unknown employee");
        assert_eq!(
            run.event("error").unwrap()["error"]["issues"],
            json!(["e42"])
        );
    }

    #[test]
    fn output_budget_counts_noise_and_distinguishes_streams_from_replies() {
        let bytes = b"banner\n\xff\n{\"event\":\"started\"}\n{\"other\":1}\n{\"event\":\"done\"}";
        let mut events = Vec::new();
        let limit = bytes.len() as u64;
        super::read_events(&bytes[..], limit, false, |e, _| {
            events.push(e);
            Ok(())
        })
        .unwrap();
        assert_eq!(
            events,
            [json!({"event":"started"}), json!({"event":"done"})]
        );
        let err = super::read_events(&bytes[..], limit - 1, false, |_, _| Ok(())).unwrap_err();
        assert_eq!(err.code, "engine_output_too_large");
        super::read_events(&bytes[..], 20, true, |_, _| Ok(())).unwrap();
        let err = super::read_events(&bytes[..], 19, true, |_, _| Ok(())).unwrap_err();
        assert_eq!(err.code, "engine_output_too_large");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn oversized_engine_output_invalidates_even_a_complete_answer() {
        let run = super::run_sync(
            std::path::Path::new("/bin/sh"),
            &[
                "-c",
                r#"printf '%s\n' '{"event":"done"}'; exec /usr/bin/head -c 268435457 /dev/zero"#,
            ],
            None,
            std::time::Duration::from_secs(30),
        );
        assert_eq!(
            run.err().map(|e| e.code).as_deref(),
            Some("engine_output_too_large")
        );
    }

    #[test]
    fn demo_ids_title_as_python_did() {
        assert_eq!(super::title_case("LARGE_MONTH"), "Large_Month");
        assert_eq!(super::title_case("WEEK"), "Week");
    }

    #[test]
    fn roads_are_due_until_measured_and_again_when_traffic_or_modes_change() {
        assert!(roads_due(&json!({"vehicles": []})));
        // A matrix the dataset brought itself is never replaced.
        assert!(!roads_due(&json!({"travelMatrix": {"source": "dataset"}})));
        let measured = json!({"travelMatrix": {"source": "roads", "periods": [], "modes": []}});
        assert!(!roads_due(&measured));
        let rush = json!({
            "traffic": [{"id": "rush", "slowdowns": [{"factor": 2}]}],
            "travelMatrix": {"source": "roads", "periods": [], "modes": []}
        });
        assert!(roads_due(&rush));
        let measured_rush = json!({
            "traffic": [{"id": "rush", "slowdowns": [{"factor": 2}]}],
            "travelMatrix": {"source": "roads",
                "periods": [{"id": "rush", "slowdowns": [{"factor": 2}]}], "modes": []}
        });
        assert!(!roads_due(&measured_rush));
        let bikes = json!({
            "vehicles": [{"travelMode": "bicycle"}, {"travelMode": "car"}],
            "travelMatrix": {"source": "roads", "periods": [], "modes": []}
        });
        assert!(roads_due(&bikes));
        let bikes_kept = json!({
            "vehicles": [{"travelMode": "bicycle"}],
            "travelMatrix": {"source": "roads", "periods": [], "modes": [{"mode": "bicycle"}]}
        });
        assert!(!roads_due(&bikes_kept));
    }
}
