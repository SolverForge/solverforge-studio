//! Serial study execution outside the project writer. Neither launch nor
//! cancellation may take effect until its command receipt commits.
use super::{Command, Result, Service, ServiceError};
use serde_json::{Value, json};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

#[derive(Default)]
pub(super) struct Jobs {
    current: Option<Job>,
    pending: Option<Change>,
}
struct Job {
    request: Command,
    cancel: Arc<AtomicBool>,
    status: Arc<Mutex<Value>>,
}
enum Change {
    Start(Job, mpsc::Sender<()>),
    Cancel,
}
impl Job {
    fn status(&self) -> Value {
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    fn running(&self) -> bool {
        self.status()["state"] == "running"
    }
}
impl Jobs {
    pub(super) fn running_for(&self, cmd: &Command) -> bool {
        self.current
            .as_ref()
            .is_some_and(|job| job.request.project == cmd.project && job.running())
    }
    pub(super) fn status(&self, key: &str) -> Value {
        self.current
            .as_ref()
            .filter(|j| j.request.args["review"] == key)
            .map(Job::status)
            .unwrap_or_default()
    }
    pub(super) fn committed(&mut self, ok: bool) {
        let pending = self.pending.take();
        if !ok {
            return;
        }
        match pending {
            Some(Change::Start(job, tx)) => {
                self.current = Some(job);
                let _ = tx.send(());
            }
            Some(Change::Cancel) => {
                if let Some(job) = &self.current {
                    job.cancel.store(true, Ordering::Release);
                }
            }
            None => (),
        }
    }
}
fn invalid() -> ServiceError {
    ServiceError::new(
        "invalid_study",
        "Expected a frozen review and exact trial ordinal",
    )
}

impl Service {
    pub(super) fn study_control(&mut self, cmd: &Command) -> Result<Value> {
        if cmd.id.is_empty()
            || cmd
                .args
                .as_object()
                .is_none_or(|a| a.len() != if cmd.op == "study.evaluate" { 3 } else { 2 })
            || cmd.args["review"].as_str().is_none()
            || cmd.args["ordinal"].as_u64().is_none()
        {
            return Err(invalid());
        }
        let ordinal = &cmd.args["ordinal"];
        let mut receipt = json!({"ok":true,"review":cmd.args["review"],"ordinal":ordinal});
        let active = self.studies.current.as_ref().filter(|job| job.running());
        if cmd.op == "study.cancel" {
            let job = active.ok_or_else(invalid)?;
            if job.request.project != cmd.project
                || job.request.expected_revision != cmd.expected_revision
                || job.request.args["review"] != cmd.args["review"]
                || job.request.args["ordinal"] != *ordinal
            {
                return Err(invalid());
            }
            self.studies.pending = Some(Change::Cancel);
            receipt["state"] = json!("cancellation_requested");
            return Ok(receipt);
        }
        if active.is_some() {
            return Err(ServiceError::new(
                "busy",
                "A study trial is already running",
            ));
        }
        let allowed = std::fs::read_to_string("/proc/thread-self/status")
            .map_err(|e| ServiceError::new("runtime", e.to_string()))?;
        let core = allowed
            .lines()
            .find_map(|s| s.strip_prefix("Cpus_allowed_list:"))
            .and_then(|s| s.trim().split([',', '-']).next()?.parse().ok())
            .ok_or_else(|| ServiceError::new("runtime", "Cannot determine study CPU"))?;
        let run = self.prepare_route_trial(cmd, core, |hgs| {
            let host =
                std::env::current_exe().map_err(|e| ServiceError::new("runtime", e.to_string()))?;
            let worker = host.with_file_name(if hgs { "hgs" } else { "route-trial" });
            let judge = host.with_file_name("studio-dispatch");
            for path in [&worker, &judge] {
                if !path.is_file() {
                    return Err(ServiceError::new(
                        "runtime",
                        format!("Missing installed study executable: {}", path.display()),
                    ));
                }
            }
            Ok((worker, judge))
        })?;
        let cancel = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(
            json!({"state":"running","ordinal":ordinal,"batch":cmd.op!="study.trial","reserved":cmd.op=="study.evaluate"}),
        ));
        let job = Job {
            request: cmd.clone(),
            cancel: cancel.clone(),
            status: status.clone(),
        };
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("study-trial".into())
            .spawn(move || {
                if rx.recv().is_err() {
                    return;
                }
                let outcome =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&cancel)));
                let mut view = status.lock().unwrap_or_else(|e| e.into_inner());
                match outcome {
                    Ok(Ok(coverage)) => {
                        view["state"] = if coverage["failed_check"] == true
                            && cancel.load(Ordering::Acquire)
                        {
                            json!("cancelled")
                        } else if coverage["exhausted"].is_string() {
                            json!("budget_exhausted")
                        } else if coverage["remaining_open"] == 0 && coverage["closed"] != true {
                            json!("complete")
                        } else {
                            coverage["rows"]
                                .as_array()
                                .and_then(|r| r.last())
                                .map(|r| r["state"].clone())
                                .unwrap_or(json!("unknown"))
                        }
                    }
                    Ok(Err(error)) => {
                        view["state"] = json!("failed");
                        view["error"] = json!(error.message);
                    }
                    Err(_) => {
                        view["state"] = json!("failed");
                        view["error"] = json!("Study worker stopped unexpectedly");
                    }
                }
            })
            .map_err(|e| ServiceError::new("runtime", e.to_string()))?;
        self.studies.pending = Some(Change::Start(job, tx));
        receipt["state"] = json!("accepted");
        Ok(receipt)
    }
}
