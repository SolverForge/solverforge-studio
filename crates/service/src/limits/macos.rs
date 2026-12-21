//! Darwin does not enforce a resident memory limit via setrlimit. Supervise
//! the worker while its caller may be blocked on either control pipe.
use std::io;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const SAMPLE: Duration = Duration::from_millis(5);

pub(crate) struct Worker {
    pub(crate) stdin: Option<ChildStdin>,
    pub(crate) stdout: Option<ChildStdout>,
    child: Arc<Mutex<Child>>,
    monitor: Option<JoinHandle<()>>,
}

impl From<Child> for Worker {
    fn from(mut child: Child) -> Self {
        Self {
            stdin: child.stdin.take(),
            stdout: child.stdout.take(),
            child: Arc::new(Mutex::new(child)),
            monitor: None,
        }
    }
}

impl Worker {
    pub(crate) fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child.lock().unwrap().try_wait()
    }

    pub(crate) fn kill(&mut self) -> io::Result<()> {
        self.child.lock().unwrap().kill()
    }

    pub(crate) fn wait(&mut self) -> io::Result<ExitStatus> {
        self.stdin.take();
        loop {
            if let Some(status) = self.try_wait()? {
                return Ok(status);
            }
            thread::sleep(SAMPLE);
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.kill();
        let _ = self.wait();
        if let Some(monitor) = self.monitor.take() {
            monitor.thread().unpark();
            let _ = monitor.join();
        }
    }
}

fn resident(pid: u32) -> Option<u64> {
    let mut info = std::mem::MaybeUninit::<libc::proc_taskinfo>::uninit();
    let size = size_of::<libc::proc_taskinfo>() as i32;
    // SAFETY: the buffer matches the flavor and is only read on a full write.
    unsafe {
        let written = libc::proc_pidinfo(
            pid as i32,
            libc::PROC_PIDTASKINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        );
        (written == size).then(|| info.assume_init().pti_resident_size)
    }
}

pub(super) fn spawn(
    exe: &Path,
    cores: usize,
    memory_mb: u64,
    timeout: Duration,
) -> io::Result<Worker> {
    let bytes = memory_mb
        .checked_mul(1024 * 1024)
        .ok_or_else(|| io::Error::other("memory budget overflow"))?;
    let cpu = timeout.as_secs_f64().ceil() as u64;
    let seconds = cpu.saturating_mul(cores as u64);
    let limit = libc::rlimit {
        rlim_cur: seconds,
        rlim_max: seconds,
    };
    let mut command = Command::new(exe);
    command
        .env_clear()
        .env("RAYON_NUM_THREADS", cores.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // SAFETY: only set the child limit and capture errno before exec.
    unsafe {
        command.pre_exec(move || {
            if libc::setrlimit(libc::RLIMIT_CPU, &limit) != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let start = Instant::now();
    let mut worker = Worker::from(command.spawn()?);
    let child = Arc::clone(&worker.child);
    worker.monitor = Some(thread::Builder::new().spawn(move || {
        loop {
            {
                // Serialize observation and termination with reaping: a reused PID
                // must never be measured or signalled after the worker exits.
                let mut child = child.lock().unwrap();
                if let Ok(Some(_)) = child.try_wait() {
                    return;
                }
                if start.elapsed() >= timeout || resident(child.id()).is_none_or(|rss| rss > bytes)
                {
                    let _ = child.kill();
                    return;
                }
            }
            thread::park_timeout(SAMPLE);
        }
    })?);
    Ok(worker)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wall_deadline_stops_a_worker_blocked_on_input() {
        assert!(resident(std::process::id()).unwrap() > 0);
        let start = Instant::now();
        let mut worker = spawn(Path::new("/bin/cat"), 1, 256, Duration::from_millis(100)).unwrap();
        let _open_pipe = worker.stdin.take().unwrap();
        while worker.try_wait().unwrap().is_none() {
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::sleep(SAMPLE);
        }
        assert!(start.elapsed() >= Duration::from_millis(100));
        assert!(!worker.wait().unwrap().success());
    }
}
