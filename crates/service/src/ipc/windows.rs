//! Named pipe `\\.\pipe\solverforge-studio-<digest>`: protected DACL for the
//! current user's SID only, remote clients rejected, first instance claimed by
//! one service. Each end compares the other process's token SID with its own.

use sha2::{Digest, Sha256};
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GENERIC_READ, GENERIC_WRITE,
    GetLastError, HANDLE, INVALID_HANDLE_VALUE, LocalFree,
};
use windows_sys::Win32::Security::Authorization as sddl;
use windows_sys::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, GetNamedPipeServerProcessId,
    PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES,
    PIPE_WAIT, WaitNamedPipeW,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};

const BUFFER: u32 = 64 * 1024;

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

/// The endpoint path for a data directory; `pipe_name` maps it to a pipe, so
/// its length is never limited.
pub fn endpoint(data: &Path) -> std::path::PathBuf {
    data.join("ipc/service.sock")
}

/// The pipe name for an endpoint path: the path names the data directory's
/// service, the digest keeps the pipe name short and free of separators.
fn pipe_name(endpoint: &Path) -> String {
    let digest = Sha256::digest(endpoint.to_string_lossy().as_bytes());
    let hex: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
    format!(r"\\.\pipe\solverforge-studio-{hex}")
}

/// One end of a connected pipe. `server` records which end we hold, so the
/// peer check asks for the other process.
pub struct Stream {
    file: File,
    server: bool,
}

impl Stream {
    pub fn try_clone(&self) -> io::Result<Self> {
        Ok(Self {
            file: self.file.try_clone()?,
            server: self.server,
        })
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.file.read(buf)
    }
}

impl Read for &Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        (&self.file).read(buf)
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.file.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// A SID-only security descriptor, kept alive with the listener.
struct Descriptor(PSECURITY_DESCRIPTOR);

// SAFETY: the descriptor is immutable after creation and freed once.
unsafe impl Send for Descriptor {}
unsafe impl Sync for Descriptor {}

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: allocated by ConvertStringSecurityDescriptorToSecurityDescriptorW.
        unsafe {
            LocalFree(self.0);
        }
    }
}

pub struct Listener {
    name: Vec<u16>,
    descriptor: Descriptor,
    /// The instance waiting for the next client; created before the previous
    /// one is handed out, so a client never finds no instance.
    pending: Mutex<Option<OwnedHandle>>,
}

impl Listener {
    fn instance(&self, first: bool) -> io::Result<OwnedHandle> {
        let attributes = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.descriptor.0,
            bInheritHandle: 0,
        };
        let mode = PIPE_ACCESS_DUPLEX
            | if first {
                FILE_FLAG_FIRST_PIPE_INSTANCE
            } else {
                0
            };
        // SAFETY: name is NUL-terminated; attributes outlive the call.
        let handle = unsafe {
            CreateNamedPipeW(
                self.name.as_ptr(),
                mode,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                BUFFER,
                BUFFER,
                0,
                &attributes,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            let err = io::Error::last_os_error();
            if first && err.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) {
                return Err(io::Error::other("a service already owns this socket"));
            }
            return Err(err);
        }
        // SAFETY: a valid handle we own from here on.
        Ok(unsafe { OwnedHandle::from_raw_handle(handle as RawHandle) })
    }

    pub fn accept(&self) -> io::Result<Stream> {
        let handle = match self.pending.lock().expect("listener lock").take() {
            Some(handle) => handle,
            None => self.instance(false)?,
        };
        // SAFETY: a valid pipe handle; no overlapped I/O.
        let ok =
            unsafe { ConnectNamedPipe(handle.as_raw_handle() as HANDLE, std::ptr::null_mut()) };
        // SAFETY: reads the calling thread's last error.
        if ok == 0 && unsafe { GetLastError() } != ERROR_PIPE_CONNECTED {
            return Err(io::Error::last_os_error());
        }
        *self.pending.lock().expect("listener lock") = Some(self.instance(false)?);
        Ok(Stream {
            file: File::from(handle),
            server: true,
        })
    }
}

/// Claim the pipe's first instance; a running service already owns it.
pub fn bind(endpoint: &Path) -> io::Result<Listener> {
    if exists(endpoint) {
        return Err(io::Error::other("a service already owns this socket"));
    }
    let sid = token_sid(current_process_token()?)?;
    let sddl = wide(&format!("D:P(A;;GA;;;{sid})"));
    let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: sddl is NUL-terminated; the descriptor is freed by `Descriptor`.
    let ok = unsafe {
        sddl::ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            sddl::SDDL_REVISION_1,
            &mut descriptor,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    let listener = Listener {
        name: wide(&pipe_name(endpoint)),
        descriptor: Descriptor(descriptor),
        pending: Mutex::new(None),
    };
    let first = listener.instance(true)?;
    *listener.pending.lock().expect("listener lock") = Some(first);
    Ok(listener)
}

pub fn connect(endpoint: &Path) -> io::Result<Stream> {
    let name = wide(&pipe_name(endpoint));
    for _ in 0..50 {
        // SAFETY: name is NUL-terminated.
        let handle = unsafe {
            CreateFileW(
                name.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if handle != INVALID_HANDLE_VALUE {
            // SAFETY: a valid handle we own.
            let file = unsafe { File::from_raw_handle(handle as RawHandle) };
            return Ok(Stream {
                file,
                server: false,
            });
        }
        // SAFETY: reads the calling thread's last error.
        if unsafe { GetLastError() } != ERROR_PIPE_BUSY {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: name is NUL-terminated.
        unsafe {
            WaitNamedPipeW(name.as_ptr(), 100);
        }
    }
    Err(io::Error::other("the service pipe stayed busy"))
}

pub fn exists(endpoint: &Path) -> bool {
    let name = wide(&pipe_name(endpoint));
    // SAFETY: name is NUL-terminated; a zero timeout only checks presence.
    unsafe {
        WaitNamedPipeW(name.as_ptr(), 1) != 0
            || GetLastError() == windows_sys::Win32::Foundation::ERROR_SEM_TIMEOUT
    }
}

/// Pipes opened without overlapped I/O have no per-read deadline; the
/// service answers one line per request, and a hung service is replaced by
/// its build check instead.
pub fn set_timeouts(_stream: &Stream, _timeout: Duration) -> io::Result<()> {
    Ok(())
}

/// The process at the other end runs under our own user SID.
pub fn peer_is_owner(stream: &Stream) -> io::Result<bool> {
    let pipe = stream.file.as_raw_handle() as HANDLE;
    let mut pid = 0u32;
    // SAFETY: a valid pipe handle and an out parameter.
    let ok = unsafe {
        if stream.server {
            GetNamedPipeClientProcessId(pipe, &mut pid)
        } else {
            GetNamedPipeServerProcessId(pipe, &mut pid)
        }
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: OpenProcess returns null on failure, checked below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: owned from here; closed on drop.
    let process = unsafe { OwnedHandle::from_raw_handle(process as RawHandle) };
    let peer = token_sid(process_token(process.as_raw_handle() as HANDLE)?)?;
    Ok(peer == token_sid(current_process_token()?)?)
}

fn current_process_token() -> io::Result<OwnedHandle> {
    // SAFETY: the pseudo-handle needs no closing.
    process_token(unsafe { GetCurrentProcess() })
}

fn process_token(process: HANDLE) -> io::Result<OwnedHandle> {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: a valid process handle and an out parameter.
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a valid handle we own.
    Ok(unsafe { OwnedHandle::from_raw_handle(token as RawHandle) })
}

/// The token's user SID in string form (`S-1-5-21-...`).
fn token_sid(token: OwnedHandle) -> io::Result<String> {
    let handle = token.as_raw_handle() as HANDLE;
    let mut needed = 0u32;
    // SAFETY: a size query with a null buffer.
    unsafe {
        GetTokenInformation(handle, TokenUser, std::ptr::null_mut(), 0, &mut needed);
    }
    let mut buffer = vec![0u64; (needed as usize).div_ceil(8).max(1)];
    // SAFETY: buffer is at least `needed` bytes and 8-byte aligned.
    if unsafe {
        GetTokenInformation(
            handle,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            needed,
            &mut needed,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: GetTokenInformation(TokenUser) wrote a TOKEN_USER at the start.
    let user = unsafe { &*(buffer.as_ptr() as *const TOKEN_USER) };
    let mut text: *mut u16 = std::ptr::null_mut();
    // SAFETY: a valid SID; the string is freed below.
    if unsafe { sddl::ConvertSidToStringSidW(user.User.Sid, &mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a NUL-terminated wide string from the call above.
    let sid = unsafe {
        let len = (0..).take_while(|&i| *text.add(i) != 0).count();
        let value = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
        LocalFree(text.cast());
        value
    };
    drop(token);
    Ok(sid)
}
