//! Unix domain socket in a 0700 directory, mode 0600, `SO_PEERCRED` check.

use std::io;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub type Stream = UnixStream;

/// The socket for a data directory. Unix socket paths are short (104 bytes on
/// macOS, 108 on Linux), so a deep data directory gets a digest-named socket in
/// the per-user runtime directory instead of failing to bind.
pub fn endpoint(data: &Path) -> PathBuf {
    use sha2::{Digest, Sha256};
    let local = data.join("ipc/service.sock");
    // SAFETY: sockaddr_un is plain data; an all-zero value is valid.
    let limit = unsafe { std::mem::zeroed::<libc::sockaddr_un>() }
        .sun_path
        .len();
    if local.as_os_str().len() < limit {
        return local;
    }
    let digest = Sha256::digest(data.as_os_str().as_encoded_bytes());
    let hex: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .unwrap_or_else(std::env::temp_dir)
        .join(format!("solverforge-studio-{hex}/service.sock"))
}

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
    // Only a directory we own can hold our service's socket.
    use std::os::unix::fs::MetadataExt;
    if let Some(parent) = endpoint.parent()
        && let Ok(meta) = parent.metadata()
        // SAFETY: geteuid has no preconditions.
        && meta.uid() != unsafe { libc::geteuid() }
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the service socket directory belongs to another user",
        ));
    }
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
