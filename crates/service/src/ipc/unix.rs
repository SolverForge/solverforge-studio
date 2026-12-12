//! Unix domain socket in a 0700 directory, mode 0600, `SO_PEERCRED` check.

use std::io;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::time::Duration;

pub type Stream = UnixStream;

pub struct Listener(UnixListener);

impl Listener {
    pub fn accept(&self) -> io::Result<Stream> {
        self.0.accept().map(|(stream, _)| stream)
    }
}

/// Bind with owner-only permissions. A stale socket from a dead service is
/// replaced; a live one means another writer and is refused.
pub fn bind(endpoint: &Path) -> io::Result<Listener> {
    use std::os::unix::fs::{FileTypeExt, PermissionsExt};
    if let Some(parent) = endpoint.parent() {
        std::fs::create_dir_all(parent)?;
        std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))?;
    }
    if endpoint.exists() {
        if !endpoint.symlink_metadata()?.file_type().is_socket()
            || !matches!(UnixStream::connect(endpoint), Err(e) if e.kind() == io::ErrorKind::ConnectionRefused)
        {
            return Err(io::Error::other("a service already owns this socket"));
        }
        std::fs::remove_file(endpoint)?;
    }
    let listener = UnixListener::bind(endpoint)?;
    std::fs::set_permissions(endpoint, std::fs::Permissions::from_mode(0o600))?;
    Ok(Listener(listener))
}

pub fn connect(endpoint: &Path) -> io::Result<Stream> {
    UnixStream::connect(endpoint)
}

pub fn exists(endpoint: &Path) -> bool {
    endpoint.exists()
}

pub fn set_timeouts(stream: &Stream, timeout: Duration) -> io::Result<()> {
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))
}

/// The peer's effective uid equals ours.
#[cfg(target_os = "macos")]
pub fn peer_is_owner(stream: &Stream) -> io::Result<bool> {
    use std::os::fd::AsRawFd;
    let (mut uid, mut gid) = (0, 0);
    // SAFETY: stream owns a live fd; both outputs point to writable values.
    if unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(uid == unsafe { libc::geteuid() })
}

#[cfg(not(target_os = "macos"))]
pub fn peer_is_owner(stream: &Stream) -> io::Result<bool> {
    use std::os::fd::AsRawFd;
    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: `cred` and `len` are valid for the duration of the call and
    // sized for SO_PEERCRED's `ucred`.
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut cred as *mut libc::ucred).cast(),
            &mut len,
        )
    };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: getuid has no preconditions.
    Ok(cred.uid == unsafe { libc::getuid() })
}
