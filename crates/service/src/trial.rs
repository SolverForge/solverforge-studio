//! Serial Linux investigation worker. A worker sees its input stream, its
//! configuration and runtime libraries. No writable project or agent channel.
mod address_space;
mod checker;
pub(crate) mod disk;
mod journal;
mod matrix;
mod staging;
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use studio_project::RequestId;

// The desktop intentionally starts the service with a cleared environment.
// Only the manager client needs the local user runtime directory.
fn manager(tool: &str) -> io::Result<Command> {
    use std::os::unix::fs::MetadataExt;
    let uid = std::fs::metadata("/proc/self")?.uid();
    let mut command = Command::new(tool);
    command
        .env_clear()
        .env("XDG_RUNTIME_DIR", format!("/run/user/{uid}"));
    Ok(command)
}

enum Adapter<'a> {
    SolverForge { config: &'a Path, input: File },
    Hgs { case: &'a Path, fleet: usize },
}

pub struct TrialBudget {
    journal: journal::Journal,
    cpu: Duration,
    trial: Duration,
    memory: u64,
    output_left: u64,
    disk: Option<disk::Disk>,
    scratch: u64,
    core: u32,
    slice: String,
}

#[derive(serde::Serialize)]
pub struct Attempt {
    pub state: &'static str,
    pub elapsed_us: u128,
    pub cpu_us: Option<u64>,
    pub exit: Option<i32>,
    pub output: Option<serde_json::Value>,
}

// systemd-run can still be submitting the unit when a stop arrives. Require
// both a live owner and the same open permit at the point of activation.
struct Permit {
    file: File,
    usage: String,
}

impl Permit {
    fn issue(usage: &str) -> io::Result<Self> {
        Ok(Self {
            file: File::create_new(format!("{usage}.permit"))?,
            usage: usage.to_owned(),
        })
    }

    fn condition(&self) -> String {
        use std::os::fd::AsRawFd;
        format!(
            "ExecCondition=/usr/bin/test /proc/{}/fd/{} -ef {}.permit",
            std::process::id(),
            self.file.as_raw_fd(),
            self.usage
        )
    }

    fn revoke(usage: &str) -> io::Result<()> {
        match std::fs::remove_file(format!("{usage}.permit")) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        let _ = Self::revoke(&self.usage);
    }
}

fn stop(unit: &str) -> io::Result<()> {
    let status = manager("/usr/bin/systemctl")?
        .args(["--user", "stop", unit])
        .status()?;
    if !status.success() && journal::active(unit)? {
        return Err(io::Error::other("Worker stop not confirmed"));
    }
    Ok(())
}

impl TrialBudget {
    pub(crate) fn recover_study(path: &Path, review: &str) -> io::Result<()> {
        journal::Journal::recover_study(path, review)
    }

    pub fn open(
        path: &Path,
        wall: Duration,
        cpu: Duration,
        trial: Duration,
        memory: u64,
        output: u64,
        core: u32,
    ) -> io::Result<Self> {
        Self::open_study(path, wall, cpu, trial, memory, (output, 0), core)
    }

    pub(crate) fn open_study(
        path: &Path,
        wall: Duration,
        mut cpu: Duration,
        trial: Duration,
        memory: u64,
        (mut output_left, reserve): (u64, u64),
        core: u32,
    ) -> io::Result<Self> {
        if trial.is_zero()
            || trial > wall.min(cpu)
            || memory == 0
            || output_left == 0
            || core >= libc::CPU_SETSIZE as u32
        {
            return Err(io::Error::other("Invalid investigation limits"));
        }
        let result = manager("/usr/bin/systemctl")?
            .args([
                "--user",
                "show",
                "app.slice",
                "-p",
                "ControlGroup",
                "--value",
            ])
            .output()?;
        let slice = String::from_utf8_lossy(&result.stdout).trim().to_owned();
        if !result.status.success() || !slice.starts_with('/') || !slice.ends_with("/app.slice") {
            return Err(io::Error::other("User cgroup unavailable"));
        }
        let available = output_left + reserve;
        let disk = if reserve == 0 {
            None
        } else {
            let disk = disk::Disk::for_path(
                path.parent()
                    .ok_or_else(|| io::Error::other("Missing study directory"))?,
                available,
            )?;
            if disk.reserve != reserve {
                return Err(io::Error::other("Study disk allocation changed"));
            }
            Some(disk)
        };
        let limits = serde_json::json!({"wall":wall,"cpu":cpu,"trial":trial,"memory":memory,"output":available,"core":core});
        let journal = journal::Journal::open(path, limits, wall, disk.as_ref())?;
        journal.restore(&mut cpu, &mut output_left)?;
        Ok(Self {
            journal,
            cpu,
            trial,
            memory,
            output_left,
            disk,
            scratch: 0,
            core,
            slice,
        })
    }

    pub(crate) fn before_deadline(deadline: u64) -> io::Result<bool> {
        Ok(journal::now_us()? < deadline)
    }

    pub(crate) fn limit_deadline(&self, deadline: u64) -> io::Result<()> {
        self.journal
            .db
            .execute(
                "UPDATE budget SET deadline=min(deadline,?1) WHERE id=1",
                [deadline],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    pub(crate) fn disk_left(&self) -> u64 {
        self.output_left.saturating_sub(self.scratch)
    }

    pub(crate) fn reserve_scratch(&mut self, bytes: u64) -> io::Result<()> {
        if bytes >= self.disk_left() {
            return Err(io::Error::other(
                "Study disk limit reached while staging files",
            ));
        }
        self.scratch += bytes;
        Ok(())
    }

    pub(crate) fn release_scratch(&mut self, bytes: u64) {
        self.scratch -= bytes;
    }

    pub fn receipts(&self) -> io::Result<Vec<serde_json::Value>> {
        self.journal.receipts()
    }

    /// Consume the reservation before spawn. An uncertain launch or missing
    /// accounting record must never release the reservation for another trial.
    pub fn run(
        &mut self,
        executable: &Path,
        config: &Path,
        input: File,
        seed: u32,
        seconds: u64,
        cancel: &AtomicBool,
    ) -> io::Result<Attempt> {
        self.launch(
            executable,
            Adapter::SolverForge { config, input },
            seed,
            seconds,
            cancel,
        )
    }

    pub(crate) fn run_hgs(
        &mut self,
        executable: &Path,
        case: &Path,
        fleet: usize,
        seed: u32,
        seconds: u64,
        cancel: &AtomicBool,
    ) -> io::Result<Attempt> {
        if fleet == 0 || seed > i32::MAX as u32 {
            return Err(io::Error::other(
                "HGS requires a nonempty fleet and signed 32-bit seed",
            ));
        }
        self.launch(
            executable,
            Adapter::Hgs { case, fleet },
            seed,
            seconds,
            cancel,
        )
    }

    fn exhausted(
        wall: Duration,
        cpu: Duration,
        output: u64,
        trial: Duration,
    ) -> Option<&'static str> {
        if cpu < trial {
            Some("cpu")
        } else if wall < trial {
            Some("wall")
        } else if output == 0 {
            Some("output")
        } else {
            None
        }
    }

    fn output_limit(&self) -> io::Result<u64> {
        let bytes = self.disk_left().min(16 << 20);
        match &self.disk {
            Some(disk) => Ok(bytes.min(disk.room(&self.journal.db)?)),
            None => Ok(bytes),
        }
    }

    pub(crate) fn can_admit(&self) -> io::Result<bool> {
        Ok(Self::exhausted(
            self.journal.wall_left()?,
            self.cpu,
            self.output_limit()?,
            self.trial,
        )
        .is_none())
    }

    pub(crate) fn check_admission(&self) -> io::Result<()> {
        if !self.can_admit()? {
            return Err(io::Error::other("Investigation closed to new trials"));
        }
        Ok(())
    }

    fn launch(
        &mut self,
        executable: &Path,
        adapter: Adapter<'_>,
        seed: u32,
        seconds: u64,
        cancel: &AtomicBool,
    ) -> io::Result<Attempt> {
        let start = Instant::now();
        self.check_admission()?;
        let filter = address_space::filter()?;
        let exe = executable.canonicalize()?;
        let hgs = matches!(adapter, Adapter::Hgs { .. });
        let unit = format!("studio-{}.service", RequestId::generate().as_str());
        // The worker must not be able to forge usage in its JSON output.
        let usage = journal::usage_file(&unit)?;
        let stat = format!(
            "ExecStopPost=/usr/bin/cp /sys/fs/cgroup{}/{unit}/cpu.stat {usage}",
            self.slice
        );
        let limit = self.output_limit()? as usize;
        self.journal.reserve(&unit, seed)?;
        let cpu = std::mem::take(&mut self.cpu);
        let permit = Permit::issue(&usage)?;
        let remaining = self.journal.wall_left()?.min(cpu);
        let cancelled = cancel.load(Ordering::Acquire);
        if cancelled || remaining < self.trial || start.elapsed() >= self.trial {
            let attempt = Attempt {
                state: if cancelled { "cancelled" } else { "timeout" },
                elapsed_us: start.elapsed().as_micros(),
                cpu_us: Some(0),
                exit: None,
                output: None,
            };
            self.journal.commit(&unit, &attempt, 0, true)?;
            return Ok(attempt);
        }
        let mut command = manager("/usr/bin/systemd-run")?;
        command
            .args([
                "--user",
                "--wait",
                "--pipe",
                "--quiet",
                "--collect",
                "--slice=app.slice",
                "--unit",
                &unit,
            ])
            .args([
                "-p",
                &format!("CPUAffinity={}", self.core),
                // CPUAffinity sets the initial mask. Keep it fixed across
                // exec and thread creation for the entire worker unit.
                "-p",
                "SystemCallFilter=~sched_setaffinity",
                "-p",
                "SystemCallErrorNumber=EPERM",
                "-p",
                "TasksMax=16",
                "-p",
                "MemorySwapMax=0",
            ])
            .args([
                "-p",
                &format!("MemoryMax={}", self.memory),
                "-p",
                &format!("LimitAS={}", self.memory),
            ])
            .args([
                "-p",
                &permit.condition(),
                "-p",
                &format!(
                    "RuntimeMaxSec={}us",
                    self.trial
                        .saturating_sub(start.elapsed())
                        .as_micros()
                        .max(1)
                ),
                "-p",
                "KillSignal=SIGKILL",
                "-p",
                "TimeoutStopSec=100ms",
                "-p",
                &stat,
            ])
            .args([
                "/usr/bin/bwrap",
                // Bubblewrap consumes descriptor 2; Rust reopens it on startup.
                "--dev-bind",
                "/dev/null",
                "/dev/null",
                "--seccomp",
                "2",
                "--unshare-all",
                "--die-with-parent",
                "--new-session",
                "--clearenv",
            ])
            .args(["--ro-bind", "/usr/lib64", "/lib64", "--ro-bind"])
            .arg(exe)
            .args(["/worker", "--ro-bind"]);
        match adapter {
            Adapter::SolverForge { config, input } => {
                command
                    .arg(config.canonicalize()?)
                    .args([
                        "/trial.toml",
                        "--setenv",
                        "RAYON_NUM_THREADS",
                        "1",
                        "--setenv",
                        "STUDY_CONFIG",
                        "/trial.toml",
                    ])
                    .args([
                        "--setenv",
                        "STUDY_SECONDS",
                        &seconds.to_string(),
                        "--setenv",
                        "STUDY_SEED",
                        &seed.to_string(),
                        "--remount-ro",
                        "/",
                        "/worker",
                    ])
                    .stdin(input);
            }
            Adapter::Hgs { case, fleet } => {
                // HGS opens its solution by name. Use the existing bounded
                // pipe in its private PID namespace, never a writable directory.
                command
                    .arg(case.canonicalize()?)
                    .args([
                        "/case.vrp",
                        "--proc",
                        "/proc",
                        "--remount-ro",
                        "/proc",
                        "--remount-ro",
                        "/",
                        "/worker",
                        "/case.vrp",
                        "/proc/self/fd/1",
                        "-seed",
                        &seed.to_string(),
                        "-veh",
                        &fleet.to_string(),
                        "-round",
                        "1",
                        "-log",
                        "0",
                        "-t",
                        &seconds.to_string(),
                    ])
                    .stdin(Stdio::null());
            }
        }
        let mut child = command.stdout(Stdio::piped()).stderr(filter).spawn()?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("No worker pipe"))?;
        let overflow = AtomicBool::new(false);
        let (status, data, reason) = std::thread::scope(|scope| -> io::Result<_> {
            let reader = scope.spawn(|| -> io::Result<_> {
                let mut data = Vec::new();
                let mut buf = [0; 8192];
                loop {
                    let n = stdout.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    if data.len() + n > limit {
                        overflow.store(true, Ordering::Release);
                    } else {
                        data.extend_from_slice(&buf[..n]);
                    }
                }
                Ok(data)
            });
            let mut reason = None;
            let status = loop {
                if cancel.load(Ordering::Acquire) {
                    reason = Some("cancelled");
                } else if overflow.load(Ordering::Acquire) {
                    reason = Some("output_limit");
                } else if start.elapsed() >= self.trial {
                    reason = Some("timeout");
                }
                if let Some(status) = child.try_wait()? {
                    break status;
                }
                if reason.is_some() {
                    Permit::revoke(&usage)?;
                    if journal::active(&unit)? {
                        stop(&unit)?;
                    }
                    break child.wait()?;
                }
                std::thread::sleep(Duration::from_millis(2));
            };
            Ok((
                status,
                reader
                    .join()
                    .map_err(|_| io::Error::other("Worker output interrupted"))??,
                reason,
            ))
        })?;
        let elapsed = start.elapsed();
        let cpu_us = journal::measured(&usage);
        let raw = data.as_slice();
        let mut output = None;
        let state = if overflow.load(Ordering::Acquire) || raw.len() > limit {
            "output_limit"
        } else if let Some(reason) = reason {
            reason
        } else if elapsed > self.trial {
            "timeout"
        } else if cpu_us.is_none() {
            "unaccounted"
        } else if !status.success() {
            "error"
        } else {
            output = if hgs {
                std::str::from_utf8(raw)
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .map(serde_json::Value::from)
            } else {
                serde_json::from_slice(raw).ok()
            };
            if output.is_some() {
                "unjudged"
            } else {
                "invalid_output"
            }
        };
        let attempt = Attempt {
            state,
            elapsed_us: elapsed.as_micros(),
            cpu_us,
            exit: status.code(),
            output,
        };
        let closed = matches!(state, "cancelled" | "output_limit") || cpu_us.is_none();
        self.journal
            .commit(&unit, &attempt, raw.len() as u64, closed)?;
        let _ = std::fs::remove_file(usage);
        self.output_left = self.output_left.saturating_sub(raw.len() as u64);
        if !closed && let Some(used) = cpu_us {
            self.cpu = cpu.saturating_sub(Duration::from_micros(used));
        }
        Ok(attempt)
    }
}

#[test]
#[ignore = "requires a systemd user manager"]
fn delayed_submission_cannot_reuse_a_revoked_permit() {
    let unit = format!("studio-{}.service", RequestId::generate().as_str());
    let usage = journal::usage_file(&unit).unwrap();
    let permit = Permit::issue(&usage).unwrap();
    let condition = permit.condition();
    let submit = || {
        Command::new("/usr/bin/systemd-run")
            .args([
                "--user",
                "--wait",
                "--pipe",
                "--collect",
                "--quiet",
                "-p",
                &condition,
                "/usr/bin/printf",
                "launched",
            ])
            .output()
            .unwrap()
    };
    let control = submit();
    assert!(control.status.success());
    assert_eq!(control.stdout, b"launched");
    Permit::revoke(&usage).unwrap();
    let denied = submit();
    assert!(!denied.status.success());
    assert!(denied.stdout.is_empty());
    let _replacement = Permit::issue(&usage).unwrap();
    let stale = submit();
    assert!(!stale.status.success());
    assert!(stale.stdout.is_empty());
}
