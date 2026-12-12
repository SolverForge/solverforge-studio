//! The vendored Workbench engine (`workers/workbench/engine`, pinned at
//! `e8510a2`): one JSON request on stdin, JSON Lines events on stdout, exit
//! code 0 on success. This module drives that process and keeps the run
//! state the S04 operations answer from. Engine semantics are upstream's;
//! nothing here reformulates a model or re-scores a plan (PLAN §3).

use crate::dispatch::{Command, Service, ServiceError, now};
use rusqlite::{OptionalExtension, params};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const DESCRIBE_TIMEOUT: Duration = Duration::from_secs(60);
const EVALUATE_TIMEOUT: Duration = Duration::from_secs(300);

/// Every run still in flight, keyed by run id. Writing the cancel control
/// line to a solving engine asks it to stop and still emit its best plan;
/// the run worker drops the job, closing the pipe, when the run ends.
pub type Jobs = Arc<Mutex<HashMap<String, Job>>>;

pub fn empty_jobs() -> Jobs {
    Arc::new(Mutex::new(HashMap::new()))
}

/// Where the vendored engine binary is: next to the service binary when
/// installed; `STUDIO_WORKBENCH_ENGINE` overrides it for tests.
pub fn engine_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("STUDIO_WORKBENCH_ENGINE") {
        let path = PathBuf::from(path);
        return path.is_file().then_some(path);
    }
    let exe = std::env::current_exe().ok()?;
    let sibling = exe.with_file_name(format!(
        "solverforge-workbench{}",
        std::env::consts::EXE_SUFFIX
    ));
    sibling.is_file().then_some(sibling)
}

fn engine_missing() -> ServiceError {
    ServiceError::new(
        "engine_missing",
        "The vendored Workbench engine is not built",
    )
}

fn invalid_argument(what: &str) -> ServiceError {
    ServiceError::new("invalid_argument", format!("Expected {what}"))
}

fn spawn_engine(exe: &Path, args: &[&str]) -> Result<Child, ServiceError> {
    let mut command = std::process::Command::new(exe);
    command
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    // Engines start without the caller's secrets (ledger behavior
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

/// One engine event per stdout line. Lines that are not JSON objects with
/// an `event` key are skipped: a model's own console output lands there.
fn events(stdout: ChildStdout) -> impl Iterator<Item = Value> {
    BufReader::new(stdout)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str::<Value>(&line).ok())
        .filter(|value| value.get("event").is_some_and(Value::is_string))
}

fn write_request(stdin: &mut ChildStdin, request: &Value) -> Result<(), ServiceError> {
    writeln!(stdin, "{request}")
        .and_then(|_| stdin.flush())
        .map_err(|_| ServiceError::new("engine_io", "the engine closed stdin early"))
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
    let mut child = spawn_engine(exe, args)?;
    let mut stdin = child.stdin.take().ok_or_else(engine_missing)?;
    if let Some(request) = request {
        write_request(&mut stdin, request)?;
    }
    drop(stdin);
    let stdout = child.stdout.take().ok_or_else(engine_missing)?;
    let reader = std::thread::spawn(move || events(stdout).collect::<Vec<_>>());
    let code = wait_for(&mut child, timeout)?;
    let events = reader
        .join()
        .map_err(|_| ServiceError::new("engine_io", "engine reader panicked"))?;
    let run = EngineRun { events };
    if code != 0 && run.event("error").is_none() {
        return Err(ServiceError::new("engine_failed", "the engine failed"));
    }
    Ok(run)
}

fn wait_for(child: &mut Child, timeout: Duration) -> Result<i32, ServiceError> {
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(code)) => return Ok(code.code().unwrap_or(1)),
            Ok(None) => {
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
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

/// The model catalog, cached for the service's lifetime: describes never
/// change for a pinned engine.
fn describes(service: &mut Service) -> Result<Vec<Value>, ServiceError> {
    {
        let cache = service.wb_describes.lock().unwrap();
        if !cache.is_empty() {
            return Ok(cache.values().cloned().collect());
        }
    }
    let exe = engine_path().ok_or_else(engine_missing)?;
    let version = run_sync(&exe, &["--version"], None, DESCRIBE_TIMEOUT)
        .ok()
        .filter(|run| run.refusal().is_none())
        .ok_or_else(|| ServiceError::new("engine_failed", "the engine failed to start"))?;
    let listed = version
        .event("version")
        .and_then(|e| e["models"].as_array())
        .ok_or_else(|| ServiceError::new("engine_failed", "no version event"))?;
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

fn described(service: &mut Service, model: &str) -> Result<Value, ServiceError> {
    describes(service)?
        .into_iter()
        .find(|d| d["model"].as_str() == Some(model))
        .ok_or_else(|| ServiceError::new("unknown_model", format!("no model is named {model:?}")))
}

/// Demos are datasets from the start: each model demo gets a stable
/// dataset row on first sight. (A deleted demo never reappears — the
/// tombstone for that lands with the S05 delete operation.)
fn ensure_demo_datasets(service: &mut Service, model: &str) -> Result<(), ServiceError> {
    let described = described(service, model)?;
    let demos: Vec<String> = described["demos"]
        .as_array()
        .map(|d| {
            d.iter()
                .map(|v| v.as_str().unwrap_or_default().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    if demos.is_empty() {
        return Ok(());
    }
    // The model's Standard profile: read-only, model defaults.
    service.conn.execute(
        "INSERT OR IGNORE INTO wb_profiles (model, name, settings, readonly, revision, created_at)
         VALUES (?1, 'Standard', '{}', 1, 1, ?2)",
        params![model, now()],
    )?;
    let exe = engine_path().ok_or_else(engine_missing)?;
    let now_ts = now();
    for demo in demos {
        let id = format!("wb-ds-{model}-{demo}");
        let exists: bool = service
            .conn
            .query_row(
                "SELECT count(*) FROM wb_datasets WHERE id=?1",
                params![id],
                |r| r.get::<_, i64>(0),
            )
            .map(|n| n > 0)
            .unwrap_or(false);
        if exists {
            continue;
        }
        let run = run_sync(
            &exe,
            &[],
            Some(&json!({"command": "demo", "model": model, "demo": demo})),
            DESCRIBE_TIMEOUT,
        )?;
        if let Some(error) = run.refusal() {
            return Err(error);
        }
        let demo_event = run
            .event("demo")
            .ok_or_else(|| ServiceError::new("engine_failed", "no demo event"))?;
        let bytes = serde_json::to_vec(&demo_event["plan"])
            .map_err(|e| ServiceError::new("storage", e.to_string()))?;
        let digest = service
            .artifacts
            .put(&bytes)
            .map_err(|e| ServiceError::new("storage", e.to_string()))?;
        service.conn.execute(
            "INSERT OR IGNORE INTO artifacts VALUES (?1, ?2, ?3)",
            params![digest, bytes.len(), now_ts],
        )?;
        service.conn.execute(
            "INSERT OR IGNORE INTO wb_datasets (id, model, name, tags, settings, plan_digest, demo, created_at)
             VALUES (?1, ?2, ?3, '[]', '{}', ?4, ?5, ?6)",
            params![id, model, format!("{demo} demo"), digest, demo, now_ts],
        )?;
    }
    Ok(())
}

fn profile_settings(service: &Service, model: &str, profile: &str) -> Result<Value, ServiceError> {
    let settings: String = service
        .conn
        .query_row(
            "SELECT settings FROM wb_profiles WHERE model=?1 AND name=?2",
            params![model, profile],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| ServiceError::new("unknown_profile", format!("no profile {profile:?}")))?;
    serde_json::from_str(&settings)
        .map_err(|e| ServiceError::new("storage", format!("profile settings: {e}")))
}

fn run_row(service: &Service, id: &str) -> Result<Value, ServiceError> {
    let parse = |text: Option<String>| -> Value {
        text.and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null)
    };
    service
        .conn
        .query_row(
            "SELECT id, dataset, model, profile, status, label, plan_digest, score, feasible,
                    telemetry, analysis, kpis, issues, created_at, finished_at
             FROM wb_runs WHERE id = ?1",
            params![id],
            |r| {
                Ok(json!({
                    "id": r.get::<_, String>(0)?,
                    "dataset": r.get::<_, String>(1)?,
                    "model": r.get::<_, String>(2)?,
                    "profile": r.get::<_, String>(3)?,
                    "status": r.get::<_, String>(4)?,
                    "label": r.get::<_, String>(5)?,
                    "plan_digest": r.get::<_, Option<String>>(6)?,
                    "score": r.get::<_, Option<String>>(7)?,
                    "feasible": r.get::<_, Option<bool>>(8)?,
                    "telemetry": parse(r.get(9)?),
                    "analysis": parse(r.get(10)?),
                    "kpis": parse(r.get(11)?),
                    "issues": parse(r.get(12)?),
                    "created_at": r.get::<_, String>(13)?,
                    "finished_at": r.get::<_, Option<String>>(14)?,
                }))
            },
        )
        .optional()?
        .ok_or_else(|| ServiceError::new("unknown_run", format!("no run {id:?}")))
}

fn run_points(service: &Service, run: &str) -> Result<Value, ServiceError> {
    let mut stmt = service.conn.prepare(
        "SELECT seq, best_score, current_score, telemetry FROM wb_run_points WHERE run=?1 ORDER BY seq",
    )?;
    let rows = stmt.query_map(params![run], |r| {
        Ok(json!({
            "seq": r.get::<_, i64>(0)?,
            "best_score": r.get::<_, Option<String>>(1)?,
            "current_score": r.get::<_, Option<String>>(2)?,
            "telemetry": serde_json::from_str::<Value>(&r.get::<_, String>(3)?).unwrap_or(Value::Null),
        }))
    })?;
    Ok(Value::Array(rows.collect::<Result<Vec<_>, _>>()?))
}

fn full_run(service: &Service, id: &str, include_plan: bool) -> Result<Value, ServiceError> {
    let mut run = run_row(service, id)?;
    run["points"] = run_points(service, id)?;
    if include_plan {
        let digest = run["plan_digest"].as_str().unwrap_or_default().to_string();
        run["plan"] = if digest.is_empty() {
            Value::Null
        } else {
            service.artifact_json(&digest)?
        };
    }
    Ok(run)
}

/// A run in flight. `cancelled` is set by `workbench.cancel`; `stdin` is
/// the solving engine's control pipe once the engine has started (a road
/// measurement runs first for datasets that travel).
#[derive(Default)]
pub struct Job {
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

/// Pinned road networks of the stock routing demos, published with the
/// vendored engine's release: file name and the sha256 of the gzip body.
const DEMO_ROADS: [(&str, &str, &str); 2] = [
    (
        "field-service-routing/TURIN_TWO_DAYS",
        "44.8751_7.1076_45.8869_7.9297.json",
        "b7e25dbbc7d31363db1b33074be8d6c7d37e4340aea6762119c6993e2673a7c3",
    ),
    (
        "pickup-delivery-routing/MILAN_TWO_DAYS",
        "45.3345_9.0268_45.6008_9.3499.json",
        "3ba120152a38e85b9c803d028ff334e6b1be519fc942ae6cd76012a6b4b57d93",
    ),
];
const ROADS_RELEASE_URL: &str =
    "https://github.com/blackopsrepl/hermes-solverforge-workbench/releases/download/engine-v0.3.0";
const MAX_ROADS_BYTES: u64 = 512 * 1024 * 1024;
const ROADS_TIMEOUT: Duration = Duration::from_secs(1800);

/// The pinned road network a stock demo runs on, downloaded, verified and
/// unpacked into Studio's own road cache once. Nothing for other datasets.
/// A failed download leaves the engine to fetch the area itself; a body
/// that does not match its pin is refused.
fn install_demo_roads(cache_dir: &Path, model: &str, demo: &str) -> Result<(), ServiceError> {
    let key = format!("{model}/{demo}");
    let Some((_, name, pin)) = DEMO_ROADS.iter().find(|(k, _, _)| *k == key) else {
        return Ok(());
    };
    let target = cache_dir.join(name);
    if target.is_file() {
        return Ok(());
    }
    let url = format!("{ROADS_RELEASE_URL}/roads-{name}.gz");
    let Ok(mut response) = ureq::get(&url)
        .header("User-Agent", "solverforge-studio")
        .call()
    else {
        return Ok(());
    };
    let Ok(body) = response
        .body_mut()
        .with_config()
        .limit(MAX_ROADS_BYTES)
        .read_to_vec()
    else {
        return Ok(());
    };
    let actual = hex_digest(&body);
    if actual != *pin {
        return Err(ServiceError::new(
            "checksum_mismatch",
            format!("expected sha256 {pin} for {name}, got {actual}"),
        ));
    }
    let mut unpacked = Vec::new();
    std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&body[..]), &mut unpacked)
        .map_err(|e| ServiceError::new("bad_download", format!("{url}: {e}")))?;
    std::fs::create_dir_all(cache_dir).map_err(|e| ServiceError::new("storage", e.to_string()))?;
    let partial = cache_dir.join(format!("{name}.part"));
    std::fs::write(&partial, unpacked)
        .and_then(|_| std::fs::rename(&partial, &target))
        .map_err(|e| ServiceError::new("storage", e.to_string()))
}

fn hex_digest(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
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
    let mut modes: Vec<String> = Vec::new();
    for traveller in objects(&plan["vehicles"])
        .into_iter()
        .chain(objects(&plan["drivers"]))
    {
        if let Some(mode) = traveller.get("travelMode").and_then(Value::as_str)
            && mode != "car"
            && !modes.iter().any(|m| m == mode)
        {
            modes.push(mode.to_string());
        }
    }
    let kept: Vec<Value> = objects(matrix.get("modes").unwrap_or(&Value::Null))
        .iter()
        .map(|m| m.get("mode").cloned().unwrap_or(Value::Null))
        .collect();
    let modes: Vec<Value> = modes.into_iter().map(Value::String).collect();
    wanted != measured || modes != kept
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

/// Everything a run worker needs; it owns its own database connection.
struct RunWork {
    run_id: String,
    db_path: PathBuf,
    exe: PathBuf,
    request: Value,
    jobs: Jobs,
    /// The dataset whose stored plan the run reads, and its digest.
    dataset: String,
    plan_digest: Option<String>,
    solving: bool,
    /// Set for a model that travels on roads: its cache and the dataset's
    /// demo, if it is one.
    roads: Option<(PathBuf, Option<String>)>,
}

struct RunStore {
    conn: rusqlite::Connection,
    artifacts: crate::artifact::ArtifactStore,
}

impl RunStore {
    fn open(db_path: &Path) -> Option<Self> {
        Some(Self {
            conn: crate::store::open(db_path).ok()?,
            artifacts: crate::artifact::ArtifactStore::open(
                db_path.parent().unwrap_or(Path::new(".")).join("artifacts"),
            )
            .ok()?,
        })
    }

    fn put_plan(&self, plan: &Value) -> Option<String> {
        let bytes = serde_json::to_vec(plan).ok()?;
        let sha = self.artifacts.put(&bytes).ok()?;
        self.conn
            .execute(
                "INSERT OR IGNORE INTO artifacts VALUES (?1, ?2, ?3)",
                params![sha, bytes.len(), now()],
            )
            .ok()?;
        Some(sha)
    }

    fn finish(&self, run_id: &str, status: &str, issues: &Value) {
        let _ = self.conn.execute(
            "UPDATE wb_runs SET status=?1, issues=?2, finished_at=?3 WHERE id=?4",
            params![status, issues.to_string(), now(), run_id],
        );
    }
}

/// The background half of a solve or evaluate. Measures the dataset's
/// travel on the roads first when it is due, then runs the engine and
/// records its events as they arrive on its own connection (WAL keeps
/// readers live); it never touches the service mutex. When the run ends the
/// worker drops the run's job and reaps the engine.
fn run_worker(mut work: RunWork) {
    if let Some(store) = RunStore::open(&work.db_path) {
        drive_run(&mut work, &store);
    }
    work.jobs.lock().unwrap().remove(&work.run_id);
}

fn drive_run(work: &mut RunWork, store: &RunStore) {
    let run_id = work.run_id.as_str();
    if let Some((cache_dir, demo)) = &work.roads {
        work.request["roads"] = json!({"cache_dir": cache_dir});
        if roads_due(&work.request["plan"]) {
            if let Some(demo) = demo
                && let Err(error) = install_demo_roads(
                    cache_dir,
                    work.request["model"].as_str().unwrap_or_default(),
                    demo,
                )
            {
                store.finish(
                    run_id,
                    "failed",
                    &json!({"code": error.code, "message": error.message}),
                );
                return;
            }
            let measure = json!({
                "command": "roads",
                "model": work.request["model"],
                "plan": work.request["plan"],
                "roads": work.request["roads"],
            });
            let measured = match run_sync(&work.exe, &[], Some(&measure), ROADS_TIMEOUT) {
                Ok(mut run) => match run.refusal() {
                    Some(error) => Err(error),
                    None => run
                        .events
                        .iter_mut()
                        .find(|e| e["event"] == "roads")
                        .map(|e| e["plan"].take())
                        .ok_or_else(|| ServiceError::new("engine_failed", "no roads event")),
                },
                Err(error) => Err(error),
            };
            let plan = match measured {
                Ok(plan) => plan,
                Err(error) => {
                    // The dataset's travel cannot be measured: the run is
                    // invalid with the engine's own reason.
                    store.finish(
                        run_id,
                        "invalid",
                        &json!({"code": error.code, "message": error.message}),
                    );
                    return;
                }
            };
            // Measured once and kept with the dataset, so later solves read
            // travel instead of the road network.
            work.plan_digest = store.put_plan(&plan);
            let _ = store.conn.execute(
                "UPDATE wb_datasets SET plan_digest=?1 WHERE id=?2",
                params![work.plan_digest, work.dataset],
            );
            work.request["plan"] = plan;
        }
    }
    let mut child = match spawn_engine(&work.exe, &[]) {
        Ok(child) => child,
        Err(error) => {
            store.finish(
                run_id,
                "failed",
                &json!({"code": "engine_died", "message": error.message}),
            );
            return;
        }
    };
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return;
    };
    if write_request(&mut stdin, &work.request).is_err() {
        // The engine exited before reading its request: nothing drives
        // this run, so it fails now instead of solving forever.
        let _ = child.wait();
        store.finish(
            run_id,
            "failed",
            &json!({"code": "engine_died", "message": "the engine stopped before reading its request"}),
        );
        return;
    }
    {
        let mut jobs = work.jobs.lock().unwrap();
        let job = jobs.entry(work.run_id.clone()).or_default();
        job.stdin = Some(stdin);
        if job.cancelled {
            // Cancelled while the roads were measured: the engine stops at
            // once and still reports the plan it holds.
            job.cancel();
        }
    }
    let plan = if work.solving {
        None
    } else {
        work.plan_digest.take()
    };
    record_run(run_id, store, stdout, plan);
    let _ = child.wait();
}

fn record_run(
    run_id: &str,
    store: &RunStore,
    stdout: ChildStdout,
    mut plan_digest: Option<String>,
) {
    let conn = &store.conn;
    let mut started = false;
    let mut seq = 0i64;
    let mut refusal = None;
    for event in events(stdout) {
        match event["event"].as_str() {
            Some("started") => started = true,
            Some("best") | Some("progress") => {
                seq += 1;
                let _ = conn.execute(
                    "INSERT OR REPLACE INTO wb_run_points
                     (run, seq, best_score, current_score, telemetry, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        run_id,
                        seq,
                        event["best_score"].as_str(),
                        event["current_score"].as_str(),
                        event["telemetry"].to_string(),
                        now()
                    ],
                );
            }
            Some("evaluated") | Some("done") => {
                // A cancelled solve keeps the best plan it found: upstream
                // status "cancelled" is run status "incomplete" (PLAN §4).
                // An evaluate scores the dataset's plan as it stands.
                let status = match event["status"].as_str() {
                    None if event["event"] == "evaluated" => "completed",
                    Some("cancelled") => "incomplete",
                    Some("completed") => "completed",
                    _ => "failed",
                };
                if event["plan"].is_object() {
                    plan_digest = store.put_plan(&event["plan"]);
                }
                let _ = conn.execute(
                    "UPDATE wb_runs SET status=?1, score=?2, feasible=?3, telemetry=?4,
                     analysis=?5, kpis=?6, issues=?7, plan_digest=?8, finished_at=?9
                     WHERE id=?10",
                    params![
                        status,
                        event["score"].as_str(),
                        event["feasible"].as_bool(),
                        event["telemetry"].to_string(),
                        event["analysis"].to_string(),
                        event["kpis"].to_string(),
                        event["issues"].to_string(),
                        plan_digest,
                        now(),
                        run_id
                    ],
                );
                return;
            }
            Some("error") => refusal = Some(event),
            _ => {}
        }
    }
    // The engine stopped without a final event. A refusal before `started`
    // is the dataset's fault (invalid); anything else is ours (failed).
    let status = if refusal.is_some() && !started {
        "invalid"
    } else {
        "failed"
    };
    let issues = match refusal {
        Some(mut refusal) => refusal["error"].take(),
        None => {
            json!({"code": "engine_died", "message": "the engine stopped without a final event"})
        }
    };
    store.finish(run_id, status, &issues);
}

/// Effective weights, later layers winning (PLAN §5.3: profile, one-off
/// overrides, then the dataset's own settings).
fn merged_weights(layers: [Option<&Value>; 3]) -> Map<String, Value> {
    let mut weights = Map::new();
    for layer in layers.into_iter().flatten() {
        if let Some(layer) = layer["weights"].as_object() {
            weights.extend(layer.iter().map(|(k, v)| (k.clone(), v.clone())));
        }
    }
    weights
}

impl Service {
    fn wb_dataset(
        &self,
        id: &str,
    ) -> Result<(String, Option<String>, Value, Option<String>), ServiceError> {
        let row: Option<(String, Option<String>, String, Option<String>)> = self
            .conn
            .query_row(
                "SELECT model, demo, settings, plan_digest FROM wb_datasets WHERE id=?1",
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

    /// Where Studio keeps road networks: its own cache next to the service
    /// database, never the plugin's.
    fn roads_cache(&self) -> Option<PathBuf> {
        Some(Path::new(self.conn.path()?).parent()?.join("roads"))
    }

    /// Queues a run on its own worker thread. The service only creates the
    /// run row and its job; the worker measures roads, runs the engine and
    /// records the outcome.
    fn start_run(
        &mut self,
        dataset: &str,
        solving: bool,
        overrides: Option<&Value>,
        profile: &str,
    ) -> Result<Value, ServiceError> {
        let (model, demo, settings, digest) = self.wb_dataset(dataset)?;
        let travels = described(self, &model)?["roads"] == true;
        let profile = if profile.is_empty() {
            "Standard"
        } else {
            profile
        };
        let profile_settings = profile_settings(self, &model, profile)?;
        let weights = Value::Object(merged_weights([
            Some(&profile_settings),
            overrides,
            Some(&settings),
        ]));
        let mut request = json!({
            "command": if solving { "solve" } else { "evaluate" },
            "model": model,
            "plan": self.dataset_plan(digest.as_deref())?,
            "weights": weights,
            "max_matches": if solving { 3 } else { 20 },
        });
        if solving {
            let termination = settings
                .get("termination")
                .or_else(|| overrides.and_then(|o| o.get("termination")));
            if let Some(termination) = termination {
                request["termination"] = termination.clone();
            }
        }
        let db_path = self
            .conn
            .path()
            .map(PathBuf::from)
            .ok_or_else(|| ServiceError::new("storage", "no service database"))?;
        let roads = if travels {
            let cache = self
                .roads_cache()
                .ok_or_else(|| ServiceError::new("storage", "no service database"))?;
            Some((cache, demo))
        } else {
            None
        };
        let exe = engine_path().ok_or_else(engine_missing)?;
        let run_id = studio_project::RunId::generate().0;
        self.conn.execute(
            "INSERT INTO wb_runs (id, dataset, model, profile, weights, status, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'solving', ?6)",
            params![
                run_id,
                dataset,
                model,
                profile,
                request["weights"].to_string(),
                now()
            ],
        )?;
        self.jobs
            .lock()
            .unwrap()
            .insert(run_id.clone(), Job::default());
        let response = json!({"ok": true, "run": run_row(self, &run_id)?});
        let work = RunWork {
            run_id,
            db_path,
            exe,
            request,
            jobs: Arc::clone(&self.jobs),
            dataset: dataset.to_string(),
            plan_digest: digest,
            solving,
            roads,
        };
        std::thread::spawn(move || run_worker(work));
        Ok(response)
    }

    pub(super) fn workbench(&mut self, cmd: &Command) -> Result<Value, ServiceError> {
        let args = &cmd.args;
        match cmd.op.as_str() {
            "workbench.status" => {
                let exe = engine_path().ok_or_else(engine_missing)?;
                let version = run_sync(&exe, &["--version"], None, DESCRIBE_TIMEOUT)
                    .ok()
                    .and_then(|run| run.event("version").cloned())
                    .ok_or_else(|| {
                        ServiceError::new("not_installed", "the engine did not start")
                    })?;
                let queued: i64 = self.conn.query_row(
                    "SELECT count(*) FROM wb_runs WHERE status = 'queued'",
                    [],
                    |r| r.get(0),
                )?;
                let running: i64 = self.conn.query_row(
                    "SELECT count(*) FROM wb_runs WHERE status = 'solving'",
                    [],
                    |r| r.get(0),
                )?;
                Ok(json!({"ok": true, "status": {
                    "engine": exe.display().to_string(),
                    "version": version["version"],
                    "models": version["models"],
                    "queued": queued,
                    "running": running,
                }}))
            }
            "workbench.models" => {
                let describes = describes(self)?;
                for described in &describes {
                    ensure_demo_datasets(self, described["model"].as_str().unwrap_or_default())?;
                }
                let mut out = Vec::new();
                for described in &describes {
                    let id = described["model"].as_str().unwrap_or_default();
                    let datasets: i64 = self.conn.query_row(
                        "SELECT count(*) FROM wb_datasets WHERE model=?1",
                        params![id],
                        |r| r.get(0),
                    )?;
                    let latest: Option<String> = self
                        .conn
                        .query_row(
                            "SELECT id FROM wb_runs WHERE model=?1 ORDER BY rowid DESC LIMIT 1",
                            params![id],
                            |r| r.get(0),
                        )
                        .optional()?;
                    out.push(json!({
                        "id": id,
                        "name": described["name"],
                        "constraints": described["constraints"],
                        "demos": described["demos"],
                        "datasets": datasets,
                        "latest_run": latest,
                    }));
                }
                Ok(json!({"ok": true, "models": out}))
            }
            "workbench.model" => {
                let model = args["model"]
                    .as_str()
                    .ok_or_else(|| invalid_argument("a model id"))?
                    .to_string();
                let described = described(self, &model)?;
                ensure_demo_datasets(self, &model)?;
                let mut datasets = Vec::new();
                let mut stmt = self.conn.prepare(
                    "SELECT id, name, tags, created_at FROM wb_datasets WHERE model=?1 ORDER BY rowid DESC",
                )?;
                let rows = stmt.query_map(params![model], |r| {
                    Ok(json!({
                        "id": r.get::<_, String>(0)?,
                        "name": r.get::<_, String>(1)?,
                        "tags": serde_json::from_str::<Value>(&r.get::<_, String>(2)?).unwrap_or(json!([])),
                        "created_at": r.get::<_, String>(3)?,
                    }))
                })?;
                for row in rows {
                    datasets.push(row?);
                }
                let mut profiles = Vec::new();
                let mut stmt = self.conn.prepare(
                    "SELECT name, settings, readonly, revision FROM wb_profiles WHERE model=?1 ORDER BY readonly DESC, name",
                )?;
                let rows = stmt.query_map(params![model], |r| {
                    Ok(json!({
                        "name": r.get::<_, String>(0)?,
                        "settings": serde_json::from_str::<Value>(&r.get::<_, String>(1)?).unwrap_or(json!({})),
                        "readonly": r.get::<_, bool>(2)?,
                        "revision": r.get::<_, i64>(3)?,
                    }))
                })?;
                for row in rows {
                    profiles.push(row?);
                }
                let latest: Option<String> = self
                    .conn
                    .query_row(
                        "SELECT id FROM wb_runs WHERE model=?1 ORDER BY rowid DESC LIMIT 1",
                        params![model],
                        |r| r.get(0),
                    )
                    .optional()?;
                let latest = latest.map(|id| run_row(self, &id)).transpose()?;
                Ok(json!({"ok": true, "model": json!({
                    "id": described["model"],
                    "name": described["name"],
                    "summary": described["summary"],
                    "constraints": described["constraints"],
                    "parameters": described["parameters"],
                    "kpis": described["tables"],
                    "demos": described["demo_info"],
                    "demo_ids": described["demos"],
                    "size": described["size"],
                    "view": described["view"],
                    "roads": described["roads"],
                    "datasets": datasets,
                    "profiles": profiles,
                    "latest_run": latest,
                })}))
            }
            "workbench.solve" | "workbench.evaluate" => {
                let solving = cmd.op == "workbench.solve";
                let dataset = args["dataset"]
                    .as_str()
                    .ok_or_else(|| invalid_argument("a dataset id"))?
                    .to_string();
                if let Some(priority) = args["priority"].as_i64()
                    && !(0..=10).contains(&priority)
                {
                    return Err(ServiceError::new(
                        "invalid_priority",
                        "priority must be 0..=10",
                    ));
                }
                let profile = args["profile"].as_str().unwrap_or_default();
                let overrides = Some(&args["overrides"]).filter(|o| o.is_object());
                self.start_run(&dataset, solving, overrides, profile)
            }
            "workbench.run" => {
                let id = args["run"]
                    .as_str()
                    .ok_or_else(|| invalid_argument("a run id"))?;
                if let Some(max) = args["max_matches"].as_u64()
                    && max > 50
                {
                    return Err(ServiceError::new(
                        "invalid_max_matches",
                        "max_matches must be 0..=50",
                    ));
                }
                Ok(json!({
                    "ok": true,
                    "run": full_run(self, id, args["include_plan"].as_bool().unwrap_or(false))?
                }))
            }
            "workbench.runs" => {
                let mut runs = Vec::new();
                let mut stmt = self.conn.prepare(
                    "SELECT id FROM wb_runs
                     WHERE (?1 = '' OR dataset = ?1) AND (?2 = '' OR model = ?2) AND (?3 = '' OR status = ?3)
                     ORDER BY rowid DESC",
                )?;
                let rows = stmt.query_map(
                    params![
                        args["dataset"].as_str().unwrap_or_default(),
                        args["model"].as_str().unwrap_or_default(),
                        args["status"].as_str().unwrap_or_default(),
                    ],
                    |r| r.get::<_, String>(0),
                )?;
                for id in rows {
                    runs.push(run_row(self, &id?)?);
                }
                Ok(json!({"ok": true, "runs": runs}))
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
                        "labels are at most 120 characters",
                    ));
                }
                self.conn.execute(
                    "UPDATE wb_runs SET label=?1 WHERE id=?2",
                    params![label, id],
                )?;
                Ok(json!({"ok": true, "run": run_row(self, id)?}))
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
                if !matches!(status.as_str(), "queued" | "solving") {
                    return Err(ServiceError::new("finished", "this run already finished"));
                }
                // The engine stops at the control line and still emits its
                // best plan; the run worker records it as incomplete.
                let held = self
                    .jobs
                    .lock()
                    .unwrap()
                    .get_mut(id)
                    .map(Job::cancel)
                    .is_some();
                if !held {
                    // Nothing is driving this run anymore (a dead worker):
                    // report it failed instead of solving forever.
                    self.conn.execute(
                        "UPDATE wb_runs SET status='failed', issues=?1, finished_at=?2
                         WHERE id=?3 AND status IN ('queued','solving')",
                        params![
                            json!({"code": "engine_died", "message": "no worker holds this run"})
                                .to_string(),
                            now(),
                            id
                        ],
                    )?;
                }
                Ok(json!({"ok": true, "run": run_row(self, id)?}))
            }
            "workbench.explain" => {
                let id = args["run"]
                    .as_str()
                    .ok_or_else(|| invalid_argument("a run id"))?;
                let limit = args["limit"].as_u64().unwrap_or(20);
                if !(1..=200).contains(&limit) {
                    return Err(ServiceError::new("invalid_limit", "limit must be 1..=200"));
                }
                // The run's plan, scored under the weights the run used.
                let (model, weights, digest): (String, String, Option<String>) = self
                    .conn
                    .query_row(
                        "SELECT model, weights, plan_digest FROM wb_runs WHERE id=?1",
                        params![id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .optional()?
                    .ok_or_else(|| ServiceError::new("unknown_run", format!("no run {id:?}")))?;
                let weights: Value = serde_json::from_str(&weights).unwrap_or_else(|_| json!({}));
                let plan = self.dataset_plan(digest.as_deref())?;
                let exe = engine_path().ok_or_else(engine_missing)?;
                let outcome = run_sync(
                    &exe,
                    &[],
                    Some(&json!({
                        "command": "evaluate",
                        "model": model,
                        "plan": plan,
                        "weights": weights,
                        "max_matches": limit,
                    })),
                    EVALUATE_TIMEOUT,
                )?;
                if let Some(error) = outcome.refusal() {
                    return Err(error);
                }
                let evaluated = outcome
                    .event("evaluated")
                    .ok_or_else(|| ServiceError::new("engine_failed", "no analysis"))?;
                let constraints = evaluated["analysis"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                let constraint = args["constraint"].as_str().unwrap_or_default();
                if !constraint.is_empty() && !constraints.iter().any(|c| c["name"] == *constraint) {
                    return Err(ServiceError::new(
                        "unknown_constraint",
                        format!("the model has no constraint {constraint:?}"),
                    ));
                }
                let entity = args["entity"].as_str().unwrap_or_default().to_lowercase();
                let matched: Vec<Value> = constraints
                    .iter()
                    .filter(|c| constraint.is_empty() || c["name"] == *constraint)
                    .filter(|c| {
                        entity.is_empty()
                            || c["matches"].as_array().is_some_and(|matches| {
                                matches.iter().any(|m| {
                                    m["entities"].as_array().is_some_and(|entities| {
                                        entities.iter().any(|e| {
                                            format!(
                                                "{} {}",
                                                e["id"].as_str().unwrap_or_default(),
                                                e["name"].as_str().unwrap_or_default()
                                            )
                                            .to_lowercase()
                                            .contains(&entity)
                                        })
                                    })
                                })
                            })
                    })
                    .cloned()
                    .collect();
                Ok(json!({
                    "ok": true,
                    "score": evaluated["score"],
                    "feasible": evaluated["feasible"],
                    "kpis": evaluated["kpis"],
                    "constraints": matched,
                }))
            }
            "workbench.compare" => {
                let ids = args["runs"]
                    .as_array()
                    .ok_or_else(|| invalid_argument("at least two run ids"))?;
                if ids.len() < 2 {
                    return Err(ServiceError::new(
                        "invalid_argument",
                        "compare needs at least two runs",
                    ));
                }
                let mut runs = Vec::new();
                for id in ids {
                    let id = id.as_str().ok_or_else(|| invalid_argument("run ids"))?;
                    let run = run_row(self, id)?;
                    runs.push(json!({
                        "id": run["id"], "label": run["label"], "dataset": run["dataset"],
                        "model": run["model"], "profile": run["profile"], "status": run["status"],
                        "score": run["score"], "feasible": run["feasible"],
                        "analysis": run["analysis"], "kpis": run["kpis"],
                        "telemetry": run["telemetry"],
                    }));
                }
                Ok(json!({"ok": true, "runs": runs}))
            }
            "workbench.export" => {
                let path = args["path"]
                    .as_str()
                    .ok_or_else(|| invalid_argument("an export path"))?;
                export_guard(path)?;
                let payload = if let Some(run) = args["run"].as_str() {
                    let run = run_row(self, run)?;
                    let digest = run["plan_digest"].as_str().unwrap_or_default().to_string();
                    if digest.is_empty() {
                        return Err(ServiceError::new(
                            "not_solved_yet",
                            "this run has no plan yet",
                        ));
                    }
                    self.artifact_bytes(&digest)?
                } else if let Some(dataset) = args["dataset"].as_str() {
                    let (_, _, _, digest) = self.wb_dataset(dataset)?;
                    let plan = self.dataset_plan(digest.as_deref())?;
                    serde_json::to_vec(&plan)
                        .map_err(|e| ServiceError::new("storage", e.to_string()))?
                } else {
                    return Err(invalid_argument("a run id or a dataset id"));
                };
                std::fs::write(path, payload)
                    .map_err(|e| ServiceError::new("invalid_path", e.to_string()))?;
                Ok(json!({"ok": true, "path": path}))
            }
            _ => Err(ServiceError::new(
                "unknown_op",
                format!("unknown op {}", cmd.op),
            )),
        }
    }
}

/// Export paths end in .json and stay out of hidden, system and service
/// directories (ledger behavior `path_guards`).
fn export_guard(path: &str) -> Result<(), ServiceError> {
    let path = Path::new(path);
    if path.extension().and_then(|e| e.to_str()) != Some("json") {
        return Err(ServiceError::new("invalid_path", "exports end in .json"));
    }
    if path
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(ServiceError::new(
            "protected_path",
            "paths may not escape their directory",
        ));
    }
    for component in path.components() {
        if let std::path::Component::Normal(part) = component
            && part.to_string_lossy().starts_with('.')
        {
            return Err(ServiceError::new(
                "protected_path",
                "hidden paths are protected",
            ));
        }
    }
    let protected = [
        "/etc", "/usr", "/bin", "/sbin", "/boot", "/dev", "/proc", "/sys", "/var",
    ];
    if let Ok(absolute) = std::path::absolute(path)
        && protected.iter().any(|root| absolute.starts_with(root))
    {
        return Err(ServiceError::new(
            "protected_path",
            "system paths are protected",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::roads_due;
    use serde_json::json;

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
