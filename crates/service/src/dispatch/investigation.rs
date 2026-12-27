//! A proposal binds a verified repair to one source revision and plan.
use studio_validation::{capacity, one_hot as mapping};
mod impact;
mod provenance;
mod transfer;
use super::{Command, Result, Service, ServiceError, now};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::{
    io::Write,
    process::Stdio,
    time::{Duration, Instant},
};
use studio_project::RequestId;

pub(super) fn mapped_files(manifest: &Value) -> Result<Vec<&String>> {
    let mapped = manifest
        .as_object()
        .ok_or_else(invalid)?
        .keys()
        .filter(|name| {
            name.rsplit_once('.').is_some_and(|(_, ext)| {
                ext.eq_ignore_ascii_case("lp") || ext.eq_ignore_ascii_case("mps")
            }) && manifest[format!("{name}.mapping.json")].is_string()
        })
        .collect::<Vec<_>>();
    Ok(mapped)
}

fn storage(e: impl std::fmt::Display) -> ServiceError {
    ServiceError::new("storage", e.to_string())
}
fn stale() -> ServiceError {
    ServiceError::new(
        "stale_preview",
        "Plan or source changed. Inspect the current revision again.",
    )
}
fn invalid() -> ServiceError {
    ServiceError::new(
        "invalid_argument",
        "Expected a mapped transfer and its exact parent digest",
    )
}
fn clock() -> Result<i64> {
    now().parse().map_err(storage)
}

pub(super) enum Review {
    Inline,
    Prepare,
    Pending {
        snapshot: std::path::PathBuf,
        source: Vec<u8>,
        args: Value,
    },
    Ready {
        args: Value,
        result: Value,
    },
}

impl Service {
    fn save_record(&self, record: &Value) -> Result<String> {
        let bytes = serde_json::to_vec(record).map_err(storage)?;
        let digest = self.artifacts.put(&bytes).map_err(storage)?;
        self.conn.execute(
            "INSERT OR IGNORE INTO artifacts VALUES (?1,?2,?3)",
            params![digest, bytes.len(), now()],
        )?;
        Ok(digest)
    }
    fn verified_bytes(&self, key: &str) -> Result<Vec<u8>> {
        self.artifacts
            .get_verified(key)
            .map_err(storage)?
            .ok_or_else(|| ServiceError::new("invalid_artifact", "Missing or altered snapshot"))
    }
    pub(super) fn record(&self, key: &str) -> Result<Value> {
        serde_json::from_slice(&self.verified_bytes(key)?).map_err(storage)
    }

    fn worker_path(&self, extension: &str) -> Result<std::path::PathBuf> {
        let root = self
            .conn
            .path()
            .and_then(|p| std::path::Path::new(p).parent())
            .ok_or_else(invalid)?;
        Ok(root.join(format!("{}.{extension}", RequestId::generate().as_str())))
    }

    fn compute_dossier(&self, bytes: &[u8], extension: &str, review: &Value) -> Result<Value> {
        Self::run_dossier(self.worker_path(extension)?, bytes, review)
    }

    pub(super) fn run_dossier(
        snapshot: std::path::PathBuf,
        bytes: &[u8],
        review: &Value,
    ) -> Result<Value> {
        let budget = review["limits"]["milliseconds"]
            .as_u64()
            .filter(|&ms| ms <= studio_project::revision::MAX_REVIEW_MS)
            .unwrap_or(1000);
        let deadline = Duration::from_millis(budget.max(1000)) + Duration::from_secs(5);
        let mut file = std::fs::File::create_new(&snapshot).map_err(storage)?;
        let result = (|| -> Result<Value> {
            file.write_all(bytes).map_err(storage)?;
            drop(file);
            let exe = std::env::var_os("STUDIO_DISPATCH_WORKER")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| {
                    std::env::current_exe()
                        .map_err(storage)
                        .unwrap()
                        .with_file_name(format!("studio-check{}", std::env::consts::EXE_SUFFIX))
                });
            let mut worker = crate::process::background(exe);
            worker
                .env_clear()
                .arg(&snapshot)
                .arg("review")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped());
            #[cfg(windows)]
            for k in ["SystemRoot", "WINDIR"] {
                if let Some(v) = std::env::var_os(k) {
                    worker.env(k, v);
                }
            }
            let mut child = worker
                .spawn()
                .map_err(|e| ServiceError::new("worker_unavailable", e.to_string()))?;
            {
                let mut input = child.stdin.take().ok_or_else(invalid)?;
                if let Err(e) = serde_json::to_writer(&mut input, review) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(storage(e));
                }
            }
            let stdout = child.stdout.take().ok_or_else(invalid)?;
            let reader = std::thread::spawn(move || {
                use std::io::Read;
                let mut buf = Vec::new();
                stdout
                    .take(16 * 1024 * 1024 + 1)
                    .read_to_end(&mut buf)
                    .map(|_| buf)
            });
            let start = Instant::now();
            let status = loop {
                if let Some(s) = child.try_wait().map_err(storage)? {
                    break s;
                }
                if start.elapsed() > deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(ServiceError::new(
                        "worker_timeout",
                        "Validation did not finish",
                    ));
                }
                std::thread::sleep(Duration::from_millis(5));
            };
            let output = reader.join().map_err(|_| invalid())?.map_err(storage)?;
            if output.len() > 16 * 1024 * 1024 {
                return Err(ServiceError::new(
                    "report_limit",
                    "Inspection exceeds 16 MiB",
                ));
            }
            if !status.success() {
                return Err(ServiceError::new(
                    "validation_unknown",
                    "Worker did not validate the formulation",
                ));
            }
            let result: Value = serde_json::from_slice(&output).map_err(storage)?;
            Ok(result)
        })();
        let _ = std::fs::remove_file(snapshot);
        result
    }
    pub(super) fn investigate(&mut self, cmd: &Command, stage: &mut Review) -> Result<Value> {
        let project = cmd.project.as_ref().ok_or_else(invalid)?.as_str();
        let rev = cmd.expected_revision.as_ref().ok_or_else(invalid)?.as_str();
        let (head, digest): (String, String) = self
            .conn
            .query_row(
                "SELECT id,digest FROM revisions WHERE project_id=?1 ORDER BY rowid DESC LIMIT 1",
                [project],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(stale)?;
        if rev != head {
            return Err(stale());
        }
        let manifest = self.record(&digest)?;
        if cmd.op.starts_with("formulation.") {
            let name = cmd.args["file"].as_str().ok_or_else(invalid)?;
            let extension = match name
                .rsplit_once('.')
                .map(|(_, ext)| ext.to_ascii_lowercase())
                .as_deref()
            {
                Some("lp") => "lp",
                Some("mps") => "mps",
                _ => {
                    return Err(ServiceError::new(
                        "unsupported_format",
                        "Select an LP or MPS snapshot",
                    ));
                }
            };
            let key = manifest[name]
                .as_str()
                .ok_or_else(|| ServiceError::new("missing_source", "File not in this revision"))?;
            let source = self.verified_bytes(key)?;
            if cmd.op == "formulation.save_candidate" {
                let receipt = cmd.args["review"].as_str().ok_or_else(invalid)?;
                let artifact = cmd.args["artifact"].as_str().ok_or_else(invalid)?;
                let known: bool = self.conn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM receipts WHERE project_id=?1 AND key=?2
                     AND json_extract(response,'$.review')=?2 AND json_extract(response,'$.artifact')=?3)",
                    params![project,receipt,artifact], |r|r.get(0))?;
                if !known {
                    return Err(stale());
                }
                let checked = self.record(artifact)?;
                if checked["revision"] != rev
                    || checked["file"] != name
                    || checked["digest"] != key
                    || checked["mapping_digest"] != manifest[format!("{name}.mapping.json")]
                {
                    return Err(stale());
                }
                let link_only = match cmd.args.get("link_only") {
                    None => false,
                    Some(v) => v.as_bool().ok_or_else(invalid)?,
                };
                let child = self.save_projection(&checked, artifact, link_only)?;
                if link_only {
                    return Ok(
                        json!({"ok":true,"file":name,"artifact":artifact,"linked_revision":child}),
                    );
                }
                return Ok(
                    json!({"ok":true,"file":name,"artifact":artifact,"child_dataset":child}),
                );
            }
            if cmd.op == "formulation.source" {
                if cmd.args.get("digest").is_some_and(|digest| digest != key) {
                    return Err(stale());
                }
                let input = cmd.args.get("input");
                let (source, page_name, page_digest) = if let Some(selected) = input {
                    let filename = selected["name"].as_str().ok_or_else(invalid)?;
                    let digest = manifest[filename].as_str().ok_or_else(stale)?;
                    let declaration = manifest[format!("{name}.export.json")]
                        .as_str()
                        .ok_or_else(stale)?;
                    let export =
                        provenance::inspect(&self.verified_bytes(declaration)?, key, &manifest)
                            .map_err(|_| stale())?;
                    if selected["snapshot_sha256"] != digest
                        || !export["inputs"].as_array().is_some_and(|inputs| {
                            inputs.iter().any(|item| item["name"] == filename)
                        })
                    {
                        return Err(stale());
                    }
                    (self.verified_bytes(digest)?, filename, digest)
                } else {
                    (source, name, key)
                };
                let text = std::str::from_utf8(&source)
                    .map_err(|_| ServiceError::new("encoding", "Source is not UTF-8"))?;
                let total = text.lines().count();
                let target = cmd.args["line"]
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .filter(|n| (1..=total).contains(n))
                    .ok_or_else(|| {
                        ServiceError::new("invalid_argument", "Source line out of range")
                    })?;
                // Bound IPC even for a generated LP written on one long line.
                let start = (target - 1) / 100 * 100;
                let part = match cmd.args.get("part") {
                    None => 0,
                    Some(n) => n
                        .as_u64()
                        .and_then(|v| usize::try_from(v).ok())
                        .filter(|v| *v <= source.len() / 2048)
                        .ok_or_else(invalid)?,
                };
                let lines: Vec<_> = text
                    .lines()
                    .skip(start)
                    .take(100)
                    .enumerate()
                    .map(|(i, s)| {
                        let offset = if start + i + 1 == target {
                            part * 2048
                        } else {
                            0
                        };
                        let begin = s.floor_char_boundary(offset);
                        let end = s.floor_char_boundary(offset + 2048);
                        json!({"text":&s[begin..end],"truncated":end<s.len()})
                    })
                    .collect();
                if part > 0 && lines[target - start - 1]["text"] == "" {
                    return Err(ServiceError::new(
                        "invalid_argument",
                        "Source segment out of range",
                    ));
                }
                return Ok(json!({"ok":true,"revision":rev,"file":name,"digest":key,
                    "source_page":{"name":page_name,"digest":page_digest,"input":input,"first":start+1,"target":target,"total":total,"part":part,"lines":lines}}));
            }
            let reviewed = cmd.args.get("reviewed_capacity");
            if let Some(approval) = reviewed
                && (cmd.op != "formulation.review"
                    || cmd.args["mode"] != "check"
                    || !approval.is_string()
                    || approval != &manifest[format!("{name}.mapping.json")])
            {
                return Err(stale());
            }
            let saved = || -> Result<Vec<Value>> {
                let mut query = self.conn.prepare(
                    "SELECT c.artifact,c.severity,c.revision FROM formulation_checks c
                     JOIN revisions r ON r.id=c.revision WHERE r.project_id=?1 AND c.source=?2
                     AND c.file=?3 AND c.saved_at IS NOT NULL ORDER BY CAST(c.saved_at AS REAL) DESC,c.rowid DESC")?;
                let rows = query.query_map(params![project,key,name], |row| {
                    Ok(json!({"artifact":row.get::<_,String>(0)?,"severity":row.get::<_,String>(1)?,"revision":row.get::<_,String>(2)?}))
                })?;
                Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
            };
            let finish = |mut result: Value| -> Result<Value> {
                result["regressions"] = json!(saved()?);
                let mut older = self.conn.prepare("SELECT c.artifact,c.source,c.severity,c.revision FROM formulation_checks c JOIN revisions r ON r.id=c.revision WHERE r.project_id=?1 AND c.source<>?2 AND c.file=?3 AND c.saved_at IS NOT NULL ORDER BY CAST(c.saved_at AS REAL) DESC,c.rowid DESC")?;
                let rows = older.query_map(params![project,key,name],|row| {
                    Ok(json!({"artifact":row.get::<_,String>(0)?,"source":row.get::<_,String>(1)?,"severity":row.get::<_,String>(2)?,"revision":row.get::<_,String>(3)?}))
                })?;
                result["prior_checks"] = Value::Array(rows.collect::<rusqlite::Result<Vec<_>>>()?);
                if result["mapping"].is_object() {
                    result["candidate_targets"] = self.candidate_targets()?;
                }
                result["version"] = json!(self.formulation_version(project, name, key)?);
                result["ok"] = json!(true);
                Ok(result)
            };
            if cmd.op == "formulation.current" {
                let artifact: Option<String> = self
                    .conn
                    .query_row(
                        "SELECT artifact FROM formulation_results WHERE revision=?1 AND file=?2
                         UNION ALL SELECT artifact FROM formulation_inspections
                         WHERE revision=?1 AND file=?2 AND build=?3 LIMIT 1",
                        params![rev, name, crate::server::BUILD],
                        |row| row.get(0),
                    )
                    .optional()?;
                let Some(artifact) = artifact else {
                    return Ok(json!({"ok":true,"file":name,"restored":false}));
                };
                let mut result = self.record(&artifact)?;
                if result["revision"] != rev
                    || result["file"] != name
                    || result["digest"] != key
                    || !result["report"].is_object()
                {
                    return Err(ServiceError::new(
                        "invalid_artifact",
                        "Saved result does not match this snapshot",
                    ));
                }
                result["artifact"] = json!(artifact);
                result["restored"] = json!(true);
                return finish(result);
            }
            let mut previous = None;
            let compare = cmd.op == "formulation.compare";
            let mut request;
            let mut projected = None;
            let solution = manifest[format!("{name}.sol")].as_str();
            let index = manifest[format!("{name}.glp")].as_str();
            let checking_solution =
                cmd.op == "formulation.review" && cmd.args["mode"] == "solution";
            let args = if let Some(base) = cmd.args.get("base_values") {
                if cmd.op != "formulation.review"
                    || cmd.args["mode"] != "check"
                    || cmd.args.as_object().ok_or_else(invalid)?.keys().any(|k| {
                        !matches!(
                            k.as_str(),
                            "file"
                                | "mode"
                                | "revision"
                                | "candidate"
                                | "base_values"
                                | "decisions"
                        )
                    })
                {
                    return Err(invalid());
                }
                let digest = manifest[format!("{name}.mapping.json")]
                    .as_str()
                    .ok_or_else(stale)?;
                if cmd.args["candidate"]["mapping_digest"] != digest {
                    return Err(stale());
                }
                let inspected =
                    self.compute_dossier(&source, extension, &json!({"mode":"inspect"}))?;
                if inspected["digest"] != key {
                    return Err(stale());
                }
                let table = mapping::project(&self.verified_bytes(digest)?, &source, &inspected)
                    .map_err(|e| ServiceError::new("unmapped", e))?;
                let values = mapping::correct(&table, &cmd.args["decisions"], base)
                    .map_err(|e| ServiceError::new("unmapped", e))?;
                request = json!({"mode":"check","values":values});
                &request
            } else if checking_solution {
                let digest = solution.ok_or_else(stale)?;
                if cmd.args["solution_digest"] != digest || cmd.args["index_digest"] != json!(index)
                {
                    return Err(stale());
                }
                if cmd.args.as_object().ok_or_else(invalid)?.keys().any(|k| {
                    !matches!(
                        k.as_str(),
                        "file" | "mode" | "solution_digest" | "index_digest" | "revision"
                    )
                }) {
                    return Err(invalid());
                }
                let inspected =
                    self.compute_dossier(&source, extension, &json!({"mode":"inspect"}))?;
                if inspected["digest"] != key {
                    return Err(stale());
                }
                let bytes = self.verified_bytes(digest)?;
                request = if let Some(index) = index {
                    impact::glpk_solution(
                        &bytes,
                        impact::glpk_index(&self.verified_bytes(index)?, &inspected["report"])?,
                    )?
                } else {
                    impact::solution(&bytes, &inspected["report"])?
                };
                &request
            } else if let Some(selected) = cmd.args.get("candidate_run") {
                let complete = cmd.args["mode"] == "completion";
                if cmd.op != "formulation.review"
                    || (!complete && cmd.args["mode"] != "check")
                    || (!complete && cmd.args.get("limits").is_some())
                    || ["values", "start", "claimed", "decisions", "pins", "without"]
                        .iter()
                        .any(|k| cmd.args.get(*k).is_some())
                {
                    return Err(ServiceError::new(
                        "invalid_argument",
                        "Recorded SolverForge decisions cannot be edited during a source check",
                    ));
                }
                let target = &cmd.args["candidate"];
                let digest = manifest[format!("{name}.mapping.json")]
                    .as_str()
                    .ok_or_else(stale)?;
                if target["mapping_digest"] != digest {
                    return Err(stale());
                }
                let inspected =
                    self.compute_dossier(&source, extension, &json!({"mode":"inspect"}))?;
                if inspected["digest"] != key {
                    return Err(stale());
                }
                let table = mapping::project(&self.verified_bytes(digest)?, &source, &inspected)
                    .map_err(|e| ServiceError::new("unmapped", e))?;
                let run = self.run_projection(target, selected, &table)?;
                let pins = mapping::encode(&table, &run["decisions"])
                    .map_err(|e| ServiceError::new("unmapped", e))?;
                let n = inspected["report"]["columns"]
                    .as_array()
                    .ok_or_else(invalid)?
                    .len();
                request = if complete {
                    let aux = table["auxiliaries"].as_array().ok_or_else(invalid)?;
                    if aux.is_empty()
                        || pins.as_object().ok_or_else(invalid)?.len() + aux.len() != n
                    {
                        return Err(ServiceError::new(
                            "unmapped",
                            "Only declared auxiliaries may remain free",
                        ));
                    }
                    let mut completion = json!({"mode":"completion","pins":pins});
                    if let Some(limits) = cmd.args.get("limits") {
                        completion["limits"] = limits.clone();
                    }
                    completion
                } else {
                    let values = (0..n)
                        .map(|i| {
                            pins[i.to_string()].as_u64().ok_or_else(|| {
                            ServiceError::new(
                                "unmapped",
                                "Every column needs a SolverForge decision; no values are inferred",
                            )
                        })
                        })
                        .collect::<Result<Vec<_>>>()?;
                    json!({"mode":"check","values":values})
                };
                projected = Some(run);
                &request
            } else if let Some(decisions) = cmd.args.get("decisions") {
                if cmd.op != "formulation.review"
                    || cmd.args["mode"] != "completion"
                    || ["pins", "values", "claimed", "start"]
                        .iter()
                        .any(|&k| cmd.args.get(k).is_some())
                {
                    return Err(ServiceError::new(
                        "invalid_argument",
                        "Use domain choices alone for completion",
                    ));
                }
                let digest = manifest[format!("{name}.mapping.json")]
                    .as_str()
                    .ok_or_else(|| ServiceError::new("unmapped", "Missing decision mapping"))?;
                let inspected =
                    self.compute_dossier(&source, extension, &json!({"mode":"inspect"}))?;
                if inspected["digest"] != key {
                    return Err(stale());
                }
                let pins = mapping::project(&self.verified_bytes(digest)?, &source, &inspected)
                    .and_then(|table| mapping::encode(&table, decisions))
                    .map_err(|e| ServiceError::new("unmapped", e))?;
                request = json!({"mode":"completion","pins":pins});
                if let Some(target) = cmd.args.get("without") {
                    request["without"] = json!(target);
                }
                if let Some(limits) = cmd.args.get("limits") {
                    request["limits"] = json!(limits);
                }
                &request
            } else if cmd.op == "formulation.review" {
                &cmd.args
            } else {
                let artifact = cmd.args["artifact"].as_str().ok_or_else(invalid)?;
                let capture = cmd.op == "formulation.capture";
                let allowed: bool = self.conn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM formulation_checks c JOIN revisions r ON r.id=c.revision
                     WHERE r.project_id=?1 AND ((c.source<>?2)=?7) AND c.file=?3 AND c.artifact=?4
                     AND ((?5 AND c.revision=?6) OR (NOT ?5 AND c.saved_at IS NOT NULL)))",
                    params![project,key,name,artifact,capture,rev,compare], |r|r.get(0))?;
                if !allowed {
                    return Err(ServiceError::new(
                        "unknown_check",
                        "No matching discrepancy for this snapshot",
                    ));
                }
                let record = self.record(artifact)?;
                if capture {
                    self.conn.execute("UPDATE formulation_checks SET saved_at=COALESCE(saved_at,?1) WHERE artifact=?2",params![now(),artifact])?;
                    return Ok(
                        json!({"ok":true,"file":name,"captured":artifact,"regressions":saved()?}),
                    );
                }
                let report = &record["report"];
                if !compare
                    && record["feasibility_mismatch"] == true
                    && (cmd.args["recheck_candidate"] != true
                        || record["mapping_digest"] != manifest[format!("{name}.mapping.json")])
                {
                    return Err(ServiceError::new(
                        "stale_preview",
                        "Replay requires the saved mapping and explicit SolverForge evaluation",
                    ));
                }
                request = json!({"mode":"check"});
                if compare {
                    let old_key = record["digest"].as_str().ok_or_else(invalid)?;
                    if cmd.args["source"] != old_key || cmd.args["target"] != key {
                        return Err(stale());
                    }
                    self.verified_bytes(old_key)?;
                    let inspected =
                        self.compute_dossier(&source, extension, &json!({"mode":"inspect"}))?;
                    if inspected["digest"] != key {
                        return Err(stale());
                    }
                    request["values"] = impact::project(report, &inspected["report"])?;
                } else {
                    request["values"] = json!(report["values"]);
                }
                if !report["claimed"].is_null() {
                    request["claimed"] = json!(report["claimed"]);
                }
                previous = Some((artifact, record));
                &request
            };
            // Free MPS can discard maximization. Never optimize a known lossy export.
            if let Some(digest) = index
                && !checking_solution
                && args["mode"] != "inspect"
            {
                let inspected =
                    self.compute_dossier(&source, extension, &json!({"mode":"inspect"}))?;
                if inspected["digest"] != key {
                    return Err(stale());
                }
                impact::glpk_index(&self.verified_bytes(digest)?, &inspected["report"])?;
            }
            let mut result = match stage {
                Review::Prepare => {
                    *stage = Review::Pending {
                        snapshot: self.worker_path(extension)?,
                        source,
                        args: args.clone(),
                    };
                    return Ok(Value::Null);
                }
                Review::Ready {
                    args: prepared,
                    result,
                } if prepared == args => result.take(),
                Review::Inline => self.compute_dossier(&source, extension, args)?,
                _ => return Err(stale()),
            };
            if result["digest"] != key {
                return Err(ServiceError::new(
                    "invalid_artifact",
                    "Worker inspected a different snapshot",
                ));
            }
            if let Some(message) = result["error"].as_str() {
                if result["code"] == "bad_input" {
                    return Err(ServiceError::new(
                        "bad_input",
                        format!(
                            "HiGHS could not import {name} without errors or warnings: {message}"
                        ),
                    ));
                }
                return Err(ServiceError::new("validation_unknown", message));
            }
            if !result["report"].is_object() {
                return Err(invalid());
            }
            result["revision"] = json!(rev);
            result["file"] = json!(name);
            result["studio_version"] = json!(env!("CARGO_PKG_VERSION"));
            if args["mode"] == "inspect"
                && let Some(digest) = index
                && let Err(error) =
                    impact::glpk_index(&self.verified_bytes(digest)?, &result["report"])
            {
                result["index_error"] = json!(error.message);
            }
            if let Some(digest) = index {
                result["index_digest"] = json!(digest);
            }
            if let Some(digest) = solution {
                result["solution_digest"] = json!(digest);
                result["checked_solution"] = json!(checking_solution);
            }
            if let Some(digest) = manifest[format!("{name}.export.json")].as_str() {
                let bytes = self.verified_bytes(digest)?;
                result["export_digest"] = json!(digest);
                match provenance::inspect(&bytes, key, &manifest) {
                    Ok(export) => result["export"] = export,
                    Err(error) => result["export_error"] = json!(error),
                }
            }
            if let Some(decisions) = cmd.args.get("decisions") {
                result["requested_decisions"] = json!(decisions);
            }
            if let Some(digest) = manifest[format!("{name}.mapping.json")].as_str() {
                let bytes = self.verified_bytes(digest)?;
                result["mapping_digest"] = json!(digest);
                match mapping::project(&bytes, &source, &result) {
                    Ok(table) => result["mapping"] = table,
                    Err(error) => result["mapping_error"] = json!(error),
                }
            }
            if let Some(target) = cmd.args.get("candidate") {
                if cmd.op != "formulation.review"
                    || (cmd.args["mode"] != "check" && projected.is_none())
                    || !result["mapping_digest"].is_string()
                    || target["mapping_digest"] != result["mapping_digest"]
                {
                    return Err(stale());
                }
                if projected.is_none() || result["report"]["values"].is_array() {
                    let (candidate, links) =
                        self.evaluate_projection(target, &result["mapping"], projected.as_ref())?;
                    result["candidate"] = candidate;
                    result["candidate_links"] = links;
                }
                if let Some(run) = projected {
                    result["candidate_run"] = run;
                }
            }
            if !compare
                && let Some((_, original)) = &previous
                && original["feasibility_mismatch"] == true
            {
                let (candidate, links) = self.evaluate_projection(
                    &original["candidate"],
                    &result["mapping"],
                    original.get("candidate_run"),
                )?;
                result["candidate"] = candidate;
                result["candidate_links"] = links;
            }
            if let (Some(math), Some(candidate)) = (
                result["report"]["check"]["feasible"].as_bool(),
                result["candidate"]["evaluation"]["feasible"].as_bool(),
            ) {
                result["feasibility_mismatch"] = json!(math != candidate);
            }
            let replay_review = !compare
                && previous.as_ref().is_some_and(|(_, old)| {
                    old["reviewed_capacity"].is_string()
                        && old["reviewed_capacity"] == result["mapping_digest"]
                });
            if reviewed.is_some() || replay_review || !result["mapping"]["capacity"].is_null() {
                let approved = reviewed.is_some() || replay_review;
                if approved {
                    result["reviewed_capacity"] = json!(result["mapping_digest"]);
                }
                result["capacity_check"] = capacity::recount(&result["mapping"], approved)
                    .unwrap_or_else(|reason| json!({"verdict":"unknown","reason":reason}));
                if result["capacity_check"]["verdict"] == "fail"
                    || result["capacity_check"]["geometry"]["verdict"] == "fail"
                    || result["capacity_check"]["separation"]["verdict"] == "fail"
                {
                    result["report"]["domain_verdict"] = json!("fail");
                    if let Some(reduced) = capacity::reduction::reproduce(
                        &result["mapping"],
                        &result["capacity_check"],
                    ) {
                        result["reduced_load"] = reduced;
                    }
                }
            }
            if compare {
                let (artifact, original) = previous.as_ref().ok_or_else(invalid)?;
                if impact::project(&original["report"], &result["report"])?
                    != result["report"]["values"]
                {
                    return Err(stale());
                }
                result["impact"] = impact::summary(artifact, original, &result);
            } else if let Some((artifact, original)) = previous {
                let reproduced = [
                    "status", "check", "reduced", "columns", "rows", "hessian", "offset", "sense",
                ]
                .iter()
                .all(|&field| result["report"][field] == original["report"][field]);
                let mapping_changed = result["mapping_digest"] != original["mapping_digest"]
                    || result["mapping"] != original["mapping"]
                    || result["mapping_error"] != original["mapping_error"];
                let capacity_reproduced = original["reviewed_capacity"].is_null()
                    || (replay_review
                        && result["capacity_check"] == original["capacity_check"]
                        && (original["reduced_load"].is_null()
                            || result["reduced_load"] == original["reduced_load"]));
                let export_changed = ["export_digest", "export", "export_error"]
                    .iter()
                    .any(|&field| result[field] != original[field]);
                let candidate_reproduced = original["feasibility_mismatch"] != true
                    || (!mapping_changed
                        && result["feasibility_mismatch"] == true
                        && original["candidate"] == result["candidate"]);
                result["replay"] = json!({"artifact":artifact,"reproduced":reproduced && capacity_reproduced && candidate_reproduced,"mapping_changed":mapping_changed,"export_changed":export_changed});
            }
            let artifact = self.save_record(&result)?;
            if (result["report"]["reduced"].is_object()
                || result["feasibility_mismatch"] == true
                || result["report"]["domain_verdict"] == "fail")
                && result.get("replay").is_none()
            {
                let severity = if result["feasibility_mismatch"] == true {
                    "solverforge"
                } else if result["capacity_check"]["geometry"]["verdict"] == "fail" {
                    "geometry"
                } else if result["capacity_check"]["separation"]["verdict"] == "fail" {
                    "separation"
                } else if result["capacity_check"]["verdict"] == "fail" {
                    "capacity"
                } else {
                    result["report"]["status"].as_str().ok_or_else(invalid)?
                };
                self.conn.execute("INSERT OR IGNORE INTO formulation_checks(artifact,revision,file,source,severity) VALUES (?1,?2,?3,?4,?5)",
                    params![artifact,rev,name,key,severity])?;
            }
            result["artifact"] = json!(artifact);
            // Any checked plan can be linked, a finished solve included. Saving
            // evaluates it again.
            if result["candidate"].is_object() && result.get("replay").is_none() {
                result["review"] = json!(cmd.id);
            }
            if result["report"]["mode"] != "inspect" {
                self.conn.execute("INSERT INTO formulation_execution(revision,file,artifact,mode,status,objective,source,mapping,created)
                    VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",params![rev,name,artifact,result["report"]["mode"].as_str(),result["report"]["status"].as_str(),
                    result["report"]["objective"].as_f64(),key,result["mapping_digest"].as_str(),now()])?;
                self.conn.execute(
                    "INSERT INTO formulation_results(revision,file,artifact) VALUES (?1,?2,?3)
                     ON CONFLICT(revision,file) DO UPDATE SET artifact=excluded.artifact",
                    params![rev, name, artifact],
                )?;
            } else if cmd.op == "formulation.review"
                && cmd.args == json!({"file":name,"mode":"inspect"})
            {
                self.conn.execute(
                    "INSERT INTO formulation_inspections(revision,file,build,artifact) VALUES (?1,?2,?3,?4)
                     ON CONFLICT(revision,file) DO UPDATE SET build=excluded.build,artifact=excluded.artifact",
                    params![rev,name,crate::server::BUILD,artifact],
                )?;
            }
            return finish(result);
        }
        let mapped = mapped_files(&manifest)?;
        let name = match cmd.args.get("file") {
            Some(file) => mapped.iter().copied().find(|name| file == name.as_str()),
            None => mapped.first().copied(),
        }
        .ok_or_else(|| ServiceError::new("unmapped", "Choose a formulation with a mapping file"))?;
        let slot = if mapped.first().copied() == Some(name) {
            ""
        } else {
            name.as_str()
        };
        let extension = name
            .rsplit_once('.')
            .ok_or_else(invalid)?
            .1
            .to_ascii_lowercase();
        let key = manifest[name].as_str().ok_or_else(invalid)?;
        let source = self.verified_bytes(key)?;
        let document = self.record(
            manifest[format!("{name}.mapping.json")]
                .as_str()
                .ok_or_else(invalid)?,
        )?;
        let check = |request: &Value| -> Result<Value> {
            let response = self.compute_dossier(
                &source,
                &extension,
                &json!({"mapping_document":document,"request":request,"recheck":cmd.op != "check.inspect"}),
            )?;
            if response["digest"] != key {
                return Err(ServiceError::new(
                    "validation_unknown",
                    "Worker source mismatch",
                ));
            }
            if let Some(message) = response["error"].as_str() {
                return Err(ServiceError::new("invalid_plan", message));
            }
            Ok(response)
        };
        let existing: Option<String> = self
            .conn
            .query_row(
                "SELECT dossier FROM investigations WHERE revision=?1 AND file=?2",
                params![rev, slot],
                |r| r.get(0),
            )
            .optional()?;
        let dossier = match existing {
            Some(sha) => self.record(&sha)?,
            None if cmd.op == "check.inspect" => {
                let request = document
                    .get("initial_assignments")
                    .map_or_else(|| json!({}), |items| json!({"assignments":items}));
                let mut value = check(&request)?;
                let parent = transfer::plan(&value["parent"], key, &json!([]))?;
                value["mapping"] = parent["report"]["mapping"].clone();
                value["parent"] = parent;
                let text = std::str::from_utf8(&source).map_err(storage)?;
                transfer::locate_rows(&mut value["original"], text, &extension)?;
                value["source"] = json!(text);
                value["file"] = json!(name);
                value["highs"] = value["original"]["highs"].clone();
                let sha = self.save_record(&value)?;
                self.conn.execute(
                    "INSERT INTO investigations(revision,file,dossier,active_digest) VALUES(?1,?2,?3,?4)",
                    params![
                        rev,
                        slot,
                        sha,
                        value["parent"]["digest"].as_str().ok_or_else(invalid)?
                    ],
                )?;
                value
            }
            None => return Err(ServiceError::new("not_found", "Inspect the source first")),
        };
        let (active, child, regression): (String, Option<String>, Option<String>) =
            self.conn.query_row(
                "SELECT active_digest,child,regression FROM investigations WHERE revision=?1 AND file=?2",
                params![rev,slot],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
        if dossier["file"] != *name || dossier["digest"] != key {
            return Err(stale());
        }
        let parent = &dossier["parent"];
        let mut applied = child.as_deref().map(|k| self.record(k)).transpose()?;
        let plan = match &applied {
            Some(record) => {
                if record["revision"] != rev || record["parent"] != parent["digest"] {
                    return Err(ServiceError::new(
                        "invalid_artifact",
                        "The saved transfer belongs to another revision or parent plan",
                    ));
                }
                &record["plan"]
            }
            None => parent,
        };
        if plan["digest"] != active {
            return Err(ServiceError::new(
                "invalid_artifact",
                "The active plan does not match the saved investigation",
            ));
        }
        let counterexample = || json!({"revision":rev,"formulation":key,"counterexample":parent,"mapping":dossier["mapping"]});
        match cmd.op.as_str() {
            "check.focus" => {
                if cmd.args["parent"] != active {
                    return Err(stale());
                }
                let entity = cmd.args["entity"].as_str().ok_or_else(invalid)?;
                if !dossier["mapping"]["decisions"]
                    .as_array()
                    .ok_or_else(invalid)?
                    .iter()
                    .any(|entry| entry["id"] == entity)
                {
                    return Err(ServiceError::new("unmapped", "Choose a mapped business ID"));
                }
                let focus = json!({"revision":rev,"file":name,"plan":active,"entity":entity});
                let digest = self.save_record(&focus)?;
                let sequence = crate::journal::Journal::new(&self.conn)
                    .append(&format!("snapshot-{rev}"), 1, "load.focus", Some(&digest))
                    .map_err(storage)?;
                self.conn.execute(
                    "UPDATE investigations SET focus_sequence=?1 WHERE revision=?2 AND file=?3",
                    params![sequence, rev, slot],
                )?;
                Ok(json!({"ok":true, "focus":focus,"sequence":sequence}))
            }
            "check.inspect" | "check.current" => {
                if let Some(sha) = &regression
                    && self.record(sha)? != counterexample()
                {
                    return Err(ServiceError::new(
                        "invalid_artifact",
                        "The saved regression does not match this investigation",
                    ));
                }
                if let Some(record) = &mut applied
                    && record.get("changes").is_none()
                {
                    record["changes"] = transfer::changes(&dossier, record)?;
                }
                let saved: Option<String> = self.conn.query_row(
                    "SELECT imported FROM investigations WHERE revision=?1 AND file=?2",
                    params![rev, slot],
                    |row| row.get(0),
                )?;
                let imported = saved.map(|sha| self.record(&sha)).transpose()?;
                if let Some(record) = &imported
                    && (record["revision"] != rev || record["candidate"]["instance_digest"] != key)
                {
                    return Err(ServiceError::new(
                        "invalid_artifact",
                        "Imported result belongs to another revision",
                    ));
                }
                let latest: Option<(i64,String)> = self.conn.query_row(
                    "SELECT sequence,payload_ref FROM events WHERE job_id=?1 AND attempt=1 AND kind='load.focus' AND sequence=(SELECT focus_sequence FROM investigations WHERE revision=?2 AND file=?3)",
                    params![format!("snapshot-{rev}"),rev,slot], |row| Ok((row.get(0)?,row.get(1)?))).optional()?;
                let mut focus = Value::Null;
                if let Some((sequence, digest)) = latest {
                    focus = self.record(&digest)?;
                    focus["sequence"] = json!(sequence);
                }
                let sample = source == include_bytes!("../../../../samples/van-loading/load.lp")
                    && document
                        == serde_json::from_slice::<Value>(include_bytes!(
                            "../../../../samples/van-loading/load.lp.mapping.json"
                        ))
                        .map_err(storage)?;
                Ok(
                    json!({"ok":true,"sample":sample,"revision":rev,"active":active,"child":applied,"regression":regression,"dossier":dossier,"mapped_files":mapped,"imported":imported,"focus":focus}),
                )
            }
            "check.import" => {
                use std::io::Read;
                if cmd.args.get("pinned").is_some() {
                    return Err(ServiceError::new(
                        "invalid_plan",
                        "Declare pins by item and destination in the plan file",
                    ));
                }
                let path = cmd.args["path"]
                    .as_str()
                    .filter(|p| std::path::Path::new(p).is_absolute())
                    .ok_or_else(|| {
                        ServiceError::new(
                            "invalid_path",
                            "Enter the full path to a plan JSON file.",
                        )
                    })?;

                let real = crate::workbench::guards::read(
                    path,
                    self.conn
                        .path()
                        .and_then(|p| std::path::Path::new(p).parent()),
                )?;
                let mut text = String::new();
                std::fs::File::open(real)
                    .map_err(storage)?
                    .take(65537)
                    .read_to_string(&mut text)
                    .map_err(storage)?;
                if text.len() > 65536 {
                    return Err(ServiceError::new("invalid_plan", "Plan exceeds 64 KiB"));
                }
                let args: Value = serde_json::from_str(&text)
                    .map_err(|e| ServiceError::new("invalid_plan", e.to_string()))?;
                if args.get("assignments").is_none() && args.get("values").is_none() {
                    return Err(ServiceError::new(
                        "invalid_plan",
                        "Expected assignments or values",
                    ));
                }
                let response = check(&args)?;
                let report = &response["parent"];
                if report["domain_feasibility"] != "pass"
                    || report["original_feasibility"] != "pass"
                {
                    return Err(ServiceError::new(
                        "invalid_plan",
                        report["violations"].to_string(),
                    ));
                }
                let locks: Vec<_> = args["pins"]
                    .as_object()
                    .into_iter()
                    .flat_map(|m| m.keys())
                    .collect();
                let mut imported = transfer::plan(report, key, &json!(locks))?;
                imported["revision"] = json!(rev);
                imported["input"] = json!(self.save_record(&args)?);
                let sha = self.save_record(&imported)?;
                self.conn.execute(
                    "UPDATE investigations SET imported=?1 WHERE revision=?2 AND file=?3",
                    params![sha, rev, slot],
                )?;
                Ok(json!({"ok":true,"imported":imported,"artifact":sha}))
            }
            "check.capture" => {
                if !["original_feasibility", "domain_feasibility"]
                    .iter()
                    .any(|k| parent["report"][k] == "fail")
                {
                    return Err(ServiceError::new(
                        "no_failure",
                        "A regression requires a failing assignment",
                    ));
                }
                let sha = self.save_record(&counterexample())?;
                self.conn.execute(
                    "UPDATE investigations SET regression=?1 WHERE revision=?2 AND file=?3",
                    params![sha, rev, slot],
                )?;
                Ok(json!({"ok":true,"regression":sha}))
            }
            "check.preview" => {
                if child.is_some() || cmd.args["parent"] != active {
                    return Err(stale());
                }
                let entity = cmd.args["item"].as_str().ok_or_else(invalid)?;
                let destination = cmd.args["destination"].as_str().ok_or_else(invalid)?;
                let table = &dossier["mapping"];
                let entries = table["decisions"].as_array().ok_or_else(invalid)?;
                let item = entries
                    .iter()
                    .find(|d| d["id"] == entity)
                    .ok_or_else(|| ServiceError::new("unknown_item", "Choose a mapped item"))?;
                if !item["choices"]
                    .as_array()
                    .ok_or_else(invalid)?
                    .iter()
                    .any(|c| c["value"] == destination)
                    || !table["capacity"]["resources"]
                        .as_array()
                        .ok_or_else(invalid)?
                        .iter()
                        .any(|r| r["id"] == destination)
                {
                    return Err(ServiceError::new(
                        "unknown_destination",
                        "Choose a mapped resource for this item",
                    ));
                }
                if item["decoded"] == destination {
                    return Err(ServiceError::new(
                        "same_destination",
                        "Item already assigned there",
                    ));
                }
                let empty = json!([]);
                let locks = cmd.args.get("pins").unwrap_or(&empty);
                if locks
                    .as_array()
                    .ok_or_else(invalid)?
                    .iter()
                    .any(|id| id == entity)
                {
                    return Err(invalid());
                }
                let decisions:Vec<_>=entries.iter().map(|d|json!({"id":d["id"],"value":if d["id"]==entity {json!(destination)} else {d["decoded"].clone()}})).collect();
                let values =
                    mapping::correct(table, &json!(decisions), &parent["report"]["values"])
                        .map_err(|e| ServiceError::new("invalid_plan", e))?;
                let checked = check(&json!({"values":values}))?;
                let mut plan = transfer::plan(&checked["parent"], key, locks)?;
                let repair = &dossier["repairs"][entity];
                if repair["destination"] == destination {
                    plan["restricted_bound"] = repair["restricted_bound"].clone();
                }
                let mut proposal = json!({"revision":rev,"file":name,"parent":active,"cause":parent["report"]["violations"],"item":entity,"destination":destination,"plan":plan});
                proposal["changes"] = transfer::changes(&dossier, &proposal)?;
                let sha = self.save_record(&proposal)?;
                let id = RequestId::generate();
                let expires = clock()? + 600;
                self.conn.execute(
                    "INSERT INTO proposals VALUES(?1,?2,?3,?4,?5,?6,?7,'open')",
                    params![id.as_str(), rev, slot, cmd.actor, active, sha, expires],
                )?;
                Ok(json!({"ok":true,"preview":id,"expires":expires,"digest":sha,"diff":proposal}))
            }
            "check.apply" | "check.discard" => {
                let id = cmd.args["preview"].as_str().ok_or_else(invalid)?;
                let sha:String=self.conn.query_row("SELECT proposal FROM proposals WHERE id=?1 AND revision=?2 AND parent=?3 AND expires>?4 AND state='open' AND file=?5",params![id,rev,active,clock()?,slot],|r|r.get(0)).optional()?.ok_or_else(stale)?;
                if cmd.args["digest"] != sha {
                    return Err(stale());
                }
                let proposal = self.record(&sha)?;
                let apply = cmd.op == "check.apply";
                if apply {
                    let plan = &proposal["plan"];
                    if proposal["parent"] != active
                        || ["domain_feasibility", "original_feasibility"]
                            .iter()
                            .any(|k| plan["report"][k] != "pass")
                    {
                        return Err(stale());
                    }
                    let next = plan["digest"].as_str().ok_or_else(invalid)?;
                    if self.conn.execute("UPDATE investigations SET active_digest=?1,child=?2 WHERE revision=?3 AND active_digest=?4 AND child IS NULL AND file=?5",params![next,sha,rev,active,slot])?!=1{return Err(stale());}
                }
                self.conn.execute(
                    "UPDATE proposals SET state=?1 WHERE id=?2",
                    params![if apply { "applied" } else { "discarded" }, id],
                )?;
                Ok(
                    json!({"ok":true,"applied":apply,"parent":active,"digest":if apply{&proposal["plan"]["digest"]}else{&parent["digest"]}}),
                )
            }
            _ => Err(invalid()),
        }
    }
}
