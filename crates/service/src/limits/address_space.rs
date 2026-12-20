//! Keep the worker inside one address space while allowing solver threads.
use std::io;

// Linux classic BPF: each instruction is code, true skip, false skip, operand.
fn program() -> io::Result<Vec<libc::sock_filter>> {
    let arch = match std::env::consts::ARCH {
        "x86_64" => 0xc000003e,
        "aarch64" if cfg!(target_endian = "little") => 0xc00000b7,
        _ => return Err(io::Error::other("Unsupported worker architecture")),
    };
    let mut rules = Vec::new();
    let mut emit = |code, jt, jf, k| rules.push(libc::sock_filter { code, jt, jf, k });
    const LOAD: u16 = 0x20;
    const EQ: u16 = 0x15;
    const RET: u16 = 0x06;
    const AND: u16 = 0x54;
    let deny = libc::SECCOMP_RET_ERRNO | libc::EPERM as u32;
    emit(LOAD, 0, 0, 4); // seccomp_data.arch
    emit(EQ, 1, 0, arch);
    emit(RET, 0, 0, deny);
    emit(LOAD, 0, 0, 0); // seccomp_data.nr
    #[cfg(target_arch = "x86_64")]
    {
        emit(0x45, 0, 1, 0x40000000); // reject the alternate x32 ABI
        emit(RET, 0, 0, deny);
        for syscall in [libc::SYS_fork, libc::SYS_vfork] {
            emit(EQ, 0, 1, syscall as u32);
            emit(RET, 0, 0, deny);
        }
    }
    emit(EQ, 0, 1, libc::SYS_sched_setaffinity as u32);
    emit(RET, 0, 0, deny);
    // clone3's flags are behind a pointer. Ask libc to use inspectable clone.
    emit(EQ, 0, 1, libc::SYS_clone3 as u32);
    emit(RET, 0, 0, libc::SECCOMP_RET_ERRNO | libc::ENOSYS as u32);
    emit(EQ, 0, 4, libc::SYS_clone as u32);
    emit(LOAD, 0, 0, 16); // low word of seccomp_data.args[0]
    let required = (libc::CLONE_THREAD | libc::CLONE_VM) as u32;
    emit(AND, 0, 0, required);
    emit(EQ, 1, 0, required);
    emit(RET, 0, 0, deny);
    emit(RET, 0, 0, libc::SECCOMP_RET_ALLOW);
    Ok(rules)
}

pub(super) fn isolate() -> io::Result<impl FnMut() -> io::Result<()>> {
    let mut rules = program()?;
    Ok(move || {
        let filter = libc::sock_fprog {
            len: rules.len() as _,
            filter: rules.as_mut_ptr(),
        };
        // SAFETY: the kernel copies the entire program synchronously. The
        // backing allocation stays live throughout both calls.
        unsafe {
            if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0
                || libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &filter) != 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    })
}

#[test]
fn worker_can_exec_but_cannot_fork() {
    use std::{os::unix::process::CommandExt, process::Command};
    let mut command = Command::new("/usr/bin/true");
    let isolate = isolate().unwrap();
    // SAFETY: both hooks use only syscalls; a child exits without touching
    // the parent's allocator or runtime if the filter fails to deny fork.
    unsafe {
        command.pre_exec(isolate).pre_exec(|| match libc::fork() {
            0 => libc::_exit(1),
            -1 if io::Error::last_os_error().raw_os_error() == Some(libc::EPERM) => Ok(()),
            _ => Err(io::Error::from_raw_os_error(libc::EINVAL)),
        });
    }
    assert!(command.status().unwrap().success());
}
