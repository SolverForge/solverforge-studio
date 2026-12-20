//! Create the engine suspended so no model code runs before admission.
use std::{
    io,
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{HANDLE, INVALID_HANDLE_VALUE},
    System::{Diagnostics::ToolHelp::*, JobObjects::*, Threading::*},
};

fn owned(raw: HANDLE) -> io::Result<OwnedHandle> {
    if raw.is_null() || raw == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: all callers transfer a fresh, closeable kernel handle.
    Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
}

pub fn available() -> io::Result<Vec<usize>> {
    let (mut process, mut system) = (0, 0);
    // SAFETY: both out pointers refer to writable affinity masks.
    if unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut process, &mut system) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if process == 0 {
        return Err(io::Error::other("No single processor group available"));
    }
    Ok((0..usize::BITS as usize)
        .filter(|i| process & (1usize << i) != 0)
        .collect())
}

fn configure<T>(job: &OwnedHandle, class: JOBOBJECTINFOCLASS, info: &T) -> io::Result<()> {
    // SAFETY: callers pair each class with the corresponding Win32 record.
    if unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            class,
            std::ptr::from_ref(info).cast(),
            size_of::<T>() as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn resume(child: &Child) -> io::Result<()> {
    // SAFETY: snapshot and thread handles remain owned during enumeration. A
    // newly created suspended process has just its initial thread.
    unsafe {
        let snapshot = owned(CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0))?;
        let mut entry = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        let mut found = Thread32First(snapshot.as_raw_handle(), &mut entry);
        while found != 0 {
            if entry.th32OwnerProcessID == child.id() {
                let thread = owned(OpenThread(
                    THREAD_SUSPEND_RESUME | THREAD_QUERY_LIMITED_INFORMATION,
                    0,
                    entry.th32ThreadID,
                ))?;
                if GetProcessIdOfThread(thread.as_raw_handle()) != child.id() {
                    return Err(io::Error::other("Worker thread changed owner"));
                }
                return match ResumeThread(thread.as_raw_handle()) {
                    1 => Ok(()),
                    u32::MAX => Err(io::Error::last_os_error()),
                    _ => Err(io::Error::other("Unexpected worker suspend count")),
                };
            }
            entry.dwSize = size_of::<THREADENTRY32>() as u32;
            found = Thread32Next(snapshot.as_raw_handle(), &mut entry);
        }
        Err(io::Error::other("Cannot locate suspended worker thread"))
    }
}

pub fn spawn(exe: &Path, cores: &[usize], memory_mb: u64, timeout: Duration) -> io::Result<Child> {
    let begin = Instant::now();
    // SAFETY: null attributes and name create a private non-inheritable job.
    let job = owned(unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) })?;
    let limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
        BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION {
            LimitFlags: JOB_OBJECT_LIMIT_PROCESS_MEMORY
                | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
                | JOB_OBJECT_LIMIT_AFFINITY
                | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            ActiveProcessLimit: 1,
            Affinity: cores.iter().fold(0usize, |mask, c| mask | (1usize << c)),
            ..Default::default()
        },
        ProcessMemoryLimit: (memory_mb as usize)
            .checked_mul(1024 * 1024)
            .ok_or_else(|| io::Error::other("Memory limit overflow"))?,
        ..Default::default()
    };
    configure(&job, JobObjectExtendedLimitInformation, &limits)?;
    // SAFETY: ALL_PROCESSOR_GROUPS requests the machine-wide CPU count.
    let total = unsafe { GetActiveProcessorCount(u16::MAX) };
    if total == 0 {
        return Err(io::Error::last_os_error());
    }
    let rate = JOBOBJECT_CPU_RATE_CONTROL_INFORMATION {
        ControlFlags: JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP,
        Anonymous: JOBOBJECT_CPU_RATE_CONTROL_INFORMATION_0 {
            CpuRate: (10000 * cores.len() as u32 / total).max(1),
        },
    };
    configure(&job, JobObjectCpuRateControlInformation, &rate)?;
    let mut command = Command::new(exe);
    command
        .creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW)
        .env_clear()
        .env("RAYON_NUM_THREADS", cores.len().to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for key in ["SystemRoot", "WINDIR"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    let mut child = command.spawn()?;
    let launch = (|| -> io::Result<()> {
        // SAFETY: child and job are live; the child has not executed yet.
        if unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let process = child.as_raw_handle();
        // SAFETY: duplicate the process handle so waiting outlives Child.
        let process = unsafe { std::os::windows::io::BorrowedHandle::borrow_raw(process) }
            .try_clone_to_owned()?;
        std::thread::Builder::new()
            .name("engine-deadline".into())
            .spawn(move || {
                let ms = timeout
                    .saturating_sub(begin.elapsed())
                    .as_millis()
                    .min(u128::from(u32::MAX - 1)) as u32;
                // SAFETY: the watchdog owns both handles. Closing the last job
                // handle on timeout or service exit terminates the worker.
                unsafe {
                    WaitForSingleObject(process.as_raw_handle(), ms);
                }
                drop(job);
            })?;
        resume(&child)
    })();
    if let Err(e) = launch {
        let _ = child.kill();
        let _ = child.wait();
        return Err(e);
    }
    Ok(child)
}
