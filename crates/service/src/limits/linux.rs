use super::{address_space, manager};
use std::os::fd::AsRawFd;
use std::{
    io::{self, BufRead},
    os::unix::process::CommandExt,
    path::Path,
    process::{Child, Command, Stdio},
    time::Duration,
};

pub(super) fn available() -> io::Result<Vec<usize>> {
    // SAFETY: the kernel fills the zero-initialized cpu_set_t before it is read.
    unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        if libc::sched_getaffinity(0, size_of_val(&set), &mut set) != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((0..libc::CPU_SETSIZE as usize)
            .filter(|&i| libc::CPU_ISSET(i, &set))
            .collect())
    }
}

// A scope execs in place: the service retains the worker PID, both control
// pipes and wait status. The manager never supplies the engine environment.
pub(super) fn spawn(
    exe: &Path,
    cpus: &[usize],
    memory_mb: u64,
    timeout: Duration,
) -> io::Result<Child> {
    // The service binary nearest this executable: beside it when installed,
    // and up the profile directory for test binaries, which Cargo places in
    // `deps/` or, since its build-dir layout, in `build/<package>/<hash>/out/`.
    let this = std::env::current_exe()?;
    let helper = this
        .ancestors()
        .skip(1)
        .map(|dir| dir.join("studio-service"))
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("studio-service not found above {}", this.display()),
            )
        })?;
    let mask = cpus
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let mut child = manager("/usr/bin/systemd-run")?
        .args([
            "--user",
            "--scope",
            "--quiet",
            "--collect",
            "--expand-environment=no",
            "-p",
            &format!("AllowedCPUs={mask}"),
            "-p",
            &format!("CPUQuota={}%", cpus.len() * 100),
            "-p",
            &format!("MemoryMax={memory_mb}M"),
            "-p",
            "MemorySwapMax=0",
            "-p",
            "TasksMax=64",
            "-p",
            &format!("RuntimeMaxSec={}ms", timeout.as_millis().max(1)),
        ])
        .arg(helper)
        .arg("--engine-scope")
        .arg(std::process::id().to_string())
        .arg(mask)
        .arg(memory_mb.to_string())
        .arg(exe.canonicalize()?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut line = String::new();
    let mut diagnostic = io::BufReader::new(child.stderr.take().unwrap());
    // Bound a stalled manager before the scope (and its timer) exists.
    let mut fd = libc::pollfd {
        fd: diagnostic.get_ref().as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: fd is a single live descriptor borrowed from diagnostic.
    let result = match unsafe { libc::poll(&mut fd, 1, 5000) } {
        -1 => Err(io::Error::last_os_error()),
        0 => Err(io::Error::other(
            "Timed out waiting for the user systemd manager",
        )),
        _ => diagnostic.read_line(&mut line),
    };
    if result.is_err() || line.trim() != "ready" {
        let _ = child.kill();
        let _ = child.wait();
        result?;
        return Err(io::Error::other(if line.is_empty() {
            "Worker exited before confirming resource limits"
        } else {
            line.trim()
        }));
    }
    Ok(child)
}

/// Linux user managers may accept CPU and memory properties without the
/// corresponding controllers delegated. Also enforce the exact affinity and
/// a hard address-space ceiling, inherited by threads but never a second process.
pub fn enter() -> io::Result<()> {
    let mut args = std::env::args_os().skip(2);
    let invalid = || io::Error::other("Invalid engine scope arguments");
    let parent = args
        .next()
        .ok_or_else(invalid)?
        .to_string_lossy()
        .parse::<i32>()
        .map_err(|_| invalid())?;
    let mask = args.next().ok_or_else(invalid)?;
    let memory = args
        .next()
        .ok_or_else(invalid)?
        .to_string_lossy()
        .parse::<u64>()
        .map_err(|_| invalid())?
        .checked_mul(1 << 20)
        .ok_or_else(invalid)?;
    let exe = args.next().ok_or_else(invalid)?;
    let cpus = mask
        .to_string_lossy()
        .split(',')
        .map(str::parse::<usize>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| invalid())?;
    let group = std::fs::read_to_string("/proc/self/cgroup")?;
    let scope = group
        .lines()
        .find_map(|s| s.strip_prefix("0::/"))
        .ok_or_else(|| io::Error::other("Cannot locate worker cgroup"))?;
    let max = std::fs::read_to_string(Path::new("/sys/fs/cgroup").join(scope).join("pids.max"))?;
    if max.trim() != "64" {
        return Err(io::Error::other("TasksMax was not enforced"));
    }
    let mut constrain = address_space::isolate()?;
    // SAFETY: every CPU index is checked; the mask and limit live through
    // their respective syscalls. This process is the single-threaded helper.
    unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        for &cpu in &cpus {
            if cpu >= libc::CPU_SETSIZE as usize {
                return Err(invalid());
            }
            libc::CPU_SET(cpu, &mut set);
        }
        let limit = libc::rlimit {
            rlim_cur: memory,
            rlim_max: memory,
        };
        if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) != 0
            || libc::sched_setaffinity(0, size_of_val(&set), &set) != 0
            || libc::setrlimit(libc::RLIMIT_AS, &limit) != 0
        {
            return Err(io::Error::last_os_error());
        }
        if libc::getppid() != parent {
            return Err(io::Error::other("Service exited during launch"));
        }
    }
    if available()? != cpus {
        return Err(io::Error::other("CPU affinity did not match reservation"));
    }
    constrain()?;
    let mut engine = Command::new(exe);
    engine
        .env_clear()
        .env("RAYON_NUM_THREADS", cpus.len().to_string())
        .stderr(Stdio::null());
    eprintln!("ready");
    Err(engine.exec())
}
