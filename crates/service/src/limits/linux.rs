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

// Installed binaries must never search arbitrary ancestors for a helper.
// Cargo test binaries live below the profile in one of two layouts.
fn service_dir(executable: &Path) -> &Path {
    let dir = executable.parent().unwrap_or(executable);
    if executable.ends_with("studio-service") {
        return dir;
    }
    if dir.ends_with("deps") {
        return dir.parent().unwrap_or(dir);
    }
    if dir.ends_with("out")
        && let Some(build) = dir.ancestors().nth(3).filter(|p| p.ends_with("build"))
    {
        return build.parent().unwrap_or(dir);
    }
    dir
}

// A scope execs in place: the service retains the worker PID, both control
// pipes and wait status. The manager never supplies the engine environment.
pub(super) fn spawn(
    exe: &Path,
    cpus: &[usize],
    memory_mb: u64,
    timeout: Duration,
) -> io::Result<Child> {
    let this = std::env::current_exe()?;
    let helper = service_dir(&this).join("studio-service");
    let mask = cpus
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(",");
    // The appliance runs with its own immutable cgroup limit. The helper
    // verifies pids.max before exec in either launch mode. No user bus or
    // runtime socket is mounted into the container.
    let mut launch = if cfg!(feature = "container-worker") {
        let mut command = Command::new(&helper);
        command.env_clear();
        command
    } else {
        let mut scope = manager("/usr/bin/systemd-run")?;
        scope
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
            .arg(&helper);
        scope
    };
    let mut child = launch
        .arg("--engine-scope")
        .arg(std::process::id().to_string())
        .arg(mask)
        .arg(memory_mb.to_string())
        .arg(exe.canonicalize()?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    #[cfg(feature = "container-worker")]
    if let Err(error) = enforce_deadline(&child, timeout) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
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

// A pidfd always refers to this worker, even after wait() and PID reuse.
// A blocking poll consumes no CPU, and returns at once on cancellation.
#[cfg(feature = "container-worker")]
fn enforce_deadline(child: &Child, timeout: Duration) -> io::Result<()> {
    use std::os::fd::{FromRawFd, OwnedFd};
    let millis = i32::try_from(timeout.as_millis().max(1))
        .map_err(|_| io::Error::other("Worker deadline is too long"))?;
    // SAFETY: the PID is an unreaped direct child; flags are zero.
    let raw = unsafe { libc::syscall(libc::SYS_pidfd_open, child.id(), 0) };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: pidfd_open returned a new descriptor owned by this scope.
    let pid = unsafe { OwnedFd::from_raw_fd(raw as i32) };
    std::thread::Builder::new().spawn(move || {
        let mut p = libc::pollfd {
            fd: pid.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: pid owns the descriptor throughout both syscalls; a null
        // siginfo pointer requests the normal kernel-generated signal.
        unsafe {
            if libc::poll(&mut p, 1, millis) <= 0 {
                libc::syscall(
                    libc::SYS_pidfd_send_signal,
                    p.fd,
                    libc::SIGKILL,
                    std::ptr::null::<libc::siginfo_t>(),
                    0,
                );
            }
        }
    })?;
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(feature = "container-worker")]
    fn deadline_terminates_only_the_owned_worker() {
        use std::os::unix::process::ExitStatusExt;
        let mut child = Command::new("/bin/sleep").arg("3").spawn().unwrap();
        enforce_deadline(&child, Duration::from_millis(20)).unwrap();
        assert_eq!(child.wait().unwrap().signal(), Some(libc::SIGKILL));
    }

    #[test]
    fn helper_lookup_is_bounded_to_the_install_or_cargo_profile() {
        for (exe, expected) in [
            ("/opt/bin/studio", "/opt/bin"),
            ("/opt/deps/studio-service", "/opt/deps"),
            ("/debug/deps/workbench-test", "/debug"),
            ("/debug/build/pkg/hash/out/workbench-test", "/debug"),
            ("/opt/other/pkg/hash/out/studio", "/opt/other/pkg/hash/out"),
        ] {
            assert_eq!(service_dir(Path::new(exe)), Path::new(expected));
        }
    }
}
