//! Resources reserved for one run from initial evaluation through judging.
#[cfg(target_os = "linux")]
mod address_space;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;
use crate::dispatch::ServiceError;
#[cfg(target_os = "linux")]
pub use linux::enter;
#[cfg(target_os = "linux")]
use std::{io, process::Command};
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub(crate) use macos::Worker;
#[cfg(not(target_os = "macos"))]
pub(crate) use std::process::Child as Worker;
use std::{path::Path, time::Duration};

// The desktop intentionally starts the service with a cleared environment.
// Only the manager client needs the local user runtime directory.
#[cfg(target_os = "linux")]
pub(crate) fn manager(tool: &str) -> io::Result<Command> {
    use std::os::unix::fs::MetadataExt;
    let uid = std::fs::metadata("/proc/self")?.uid();
    let mut command = Command::new(tool);
    command
        .env_clear()
        .env("XDG_RUNTIME_DIR", format!("/run/user/{uid}"));
    Ok(command)
}

pub(crate) struct Allocation {
    pub cores: Vec<usize>,
    memory_mb: u64,
    deadline: Option<std::time::Instant>,
}

fn unavailable(error: impl std::fmt::Display) -> ServiceError {
    ServiceError::new("limits_unavailable", error.to_string())
}

impl Allocation {
    pub fn available() -> Result<Vec<usize>, ServiceError> {
        #[cfg(target_os = "linux")]
        return linux::available().map_err(unavailable);
        #[cfg(windows)]
        return windows::available().map_err(unavailable);
        #[cfg(not(any(windows, target_os = "linux")))]
        Ok((0..std::thread::available_parallelism()
            .map_err(unavailable)?
            .get())
            .collect())
    }

    pub fn reserve(
        solve: &serde_json::Value,
        busy: &[usize],
    ) -> Result<Option<Self>, ServiceError> {
        let available = Self::available()?;
        let count = solve["cores"].as_u64().unwrap_or(1);
        if count == 0 || count > available.len() as u64 {
            return Err(unavailable(format!(
                "Requested {count} cores, {} available",
                available.len()
            )));
        }
        let cores: Vec<_> = available
            .into_iter()
            .filter(|c| !busy.contains(c))
            .take(count as usize)
            .collect();
        Ok((cores.len() == count as usize).then_some(Self {
            cores,
            memory_mb: solve["memory_mb"].as_u64().unwrap_or(4096),
            deadline: None,
        }))
    }

    pub fn cap_memory(&mut self, cap: u64) -> u64 {
        self.memory_mb = self.memory_mb.min(cap);
        self.memory_mb
    }
    pub fn set_deadline(&mut self, remaining: Duration) {
        self.deadline = Some(std::time::Instant::now() + remaining);
    }
    pub fn expired(&self) -> bool {
        self.deadline
            .is_some_and(|end| std::time::Instant::now() >= end)
    }
    pub fn spawn(&self, exe: &Path, timeout: Duration) -> Result<Worker, ServiceError> {
        let timeout = self.deadline.map_or(timeout, |end| {
            timeout.min(end.saturating_duration_since(std::time::Instant::now()))
        });
        if timeout.is_zero() {
            return Err(ServiceError::new(
                "budget_spent",
                "Experiment wall deadline reached",
            ));
        }
        if !exe.is_file() {
            return Err(ServiceError::new(
                "engine_unavailable",
                "The model engine is missing",
            ));
        }
        #[cfg(target_os = "linux")]
        {
            linux::spawn(exe, &self.cores, self.memory_mb, timeout).map_err(unavailable)
        }
        #[cfg(windows)]
        {
            windows::spawn(exe, &self.cores, self.memory_mb, timeout).map_err(unavailable)
        }
        #[cfg(target_os = "macos")]
        {
            macos::spawn(exe, self.cores.len(), self.memory_mb, timeout).map_err(unavailable)
        }
        #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
        {
            Err(unavailable(format!(
                "Cannot enforce {} MiB for {timeout:?} on this system",
                self.memory_mb
            )))
        }
    }
}
