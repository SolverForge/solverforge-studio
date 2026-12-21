//! One owner per conversation. RPC IDs correlate replies; they are not receipts.
use crate::AgentError as Error;
use command_group::{CommandGroup, GroupChild};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    fs::{self, File},
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

pub mod login;
const MAX: u64 = 64 * 1024 * 1024;
const WAIT: Duration = Duration::from_secs(30);
fn lost(_: impl std::fmt::Display) -> Error {
    Error::Transport("Pi disconnected. Reopen this session to check delivery.".into())
}
fn local(e: io::Error) -> Error {
    Error::Protocol(format!("Pi: {e}"))
}
pub fn executable() -> Result<PathBuf, Error> {
    let path = std::env::current_exe()
        .map_err(local)?
        .with_file_name("pi")
        .join(format!("pi{}", std::env::consts::EXE_SUFFIX));
    if !path.is_file() {
        return Err(Error::Protocol(
            "Pi runtime missing. Repair the Studio installation.".into(),
        ));
    }
    Ok(path)
}
fn environment() -> impl Iterator<Item = (String, std::ffi::OsString)> {
    [
        "HOME",
        "PATH",
        "USER",
        "LANG",
        "TMPDIR",
        "TEMP",
        "TMP",
        "SystemRoot",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "COMSPEC",
        "PATHEXT",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "XDG_RUNTIME_DIR",
        "SSL_CERT_FILE",
        "SSL_CERT_DIR",
    ]
    .into_iter()
    .filter_map(|k| std::env::var_os(k).map(|v| (k.to_owned(), v)))
}
pub fn directory(data: &Path) -> Result<PathBuf, Error> {
    let path = data.join("pi");
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(&path).map_err(local)?;
    Ok(path)
}
fn frame(input: &mut impl BufRead) -> Result<Value, Error> {
    let mut line = Vec::new();
    input
        .take(MAX + 1)
        .read_until(b'\n', &mut line)
        .map_err(lost)?;
    if line.last() != Some(&b'\n') || line.len() as u64 > MAX {
        return Err(lost("frame"));
    }
    serde_json::from_slice(&line).map_err(lost)
}

pub struct Session {
    child: GroupChild,
    _lease: File,
    input: mpsc::SyncSender<Vec<u8>>,
    output: mpsc::Receiver<Result<Value, Error>>,
    events: VecDeque<Value>,
    serial: u64,
    folder: PathBuf,
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Session {
    pub fn open(binary: &Path, data: &Path, cwd: &Path, binding: &str) -> Result<Self, Error> {
        if !binding.starts_with("studio-")
            || !binding
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err(Error::Protocol("Invalid Pi binding".into()));
        }
        let agent = directory(data)?;
        let folder = agent.join("sessions").join(binding);
        fs::create_dir_all(&folder).map_err(local)?;
        let lease = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(folder.join("writer.lock"))
            .map_err(local)?;
        lease
            .try_lock()
            .map_err(|_| Error::Protocol("Pi session already open in another window".into()))?;
        let mut cmd = Command::new(binary);
        cmd.env_clear()
            .envs(environment())
            .env("PI_OFFLINE", "1")
            .current_dir(cwd)
            .args(["--mode", "rpc", "--no-approve", "--agent-dir"])
            .arg(&agent)
            .arg("--session-dir")
            .arg(&folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some(bin) = binary.parent().and_then(Path::parent) {
            crate::modeling::Toolkit::beside(bin).configure_pi(&mut cmd)?;
        }
        #[cfg(windows)]
        cmd.args(["--tools", "read,edit,write,powershell"]);
        let mut saved = None;
        for entry in fs::read_dir(&folder).map_err(local)? {
            let entry = entry.map_err(local)?;
            if entry.path().extension().is_some_and(|s| s == "jsonl") {
                if !entry.file_type().map_err(local)?.is_file() || saved.is_some() {
                    return Err(Error::Protocol("Ambiguous Pi session file".into()));
                }
                saved = Some(entry.path());
            }
        }
        if let Some(path) = saved {
            cmd.arg("--session").arg(path);
        } else if folder.join("submitted").try_exists().map_err(local)? {
            return Err(Error::Protocol(
                "Pi history missing. Check the original session before sending again.".into(),
            ));
        } else {
            cmd.args(["--session-id", binding]);
        }
        let mut group = cmd.group();
        #[cfg(windows)]
        group.kill_on_drop(true);
        #[cfg(windows)]
        group.creation_flags(0x08000000);
        let mut child = group.spawn().map_err(local)?;
        let mut writer = child.inner().stdin.take().unwrap();
        let mut reader = BufReader::new(child.inner().stdout.take().unwrap());
        let (input, rx) = mpsc::sync_channel::<Vec<u8>>(1);
        let (tx, output) = mpsc::sync_channel(64);
        thread::spawn(move || {
            while let Ok(data) = rx.recv() {
                if writer.write_all(&data).is_err() {
                    break;
                }
            }
        });
        thread::spawn(move || {
            loop {
                let value = frame(&mut reader);
                let done = value.is_err();
                if tx.send(value).is_err() || done {
                    break;
                }
            }
        });
        let mut session = Self {
            child,
            _lease: lease,
            input,
            output,
            events: VecDeque::new(),
            serial: 0,
            folder,
        };
        let state = session.call(json!({"type":"get_state"}))?;
        if state["sessionId"] != binding
            || state["sessionFile"]
                .as_str()
                .and_then(|s| Path::new(s).parent())
                != Some(session.folder.as_path())
        {
            return Err(Error::Protocol("Pi returned a different session".into()));
        }
        Ok(session)
    }
    pub fn call(&mut self, mut command: Value) -> Result<Value, Error> {
        self.serial += 1;
        let id = self.serial.to_string();
        command["id"] = json!(id);
        let mut data = serde_json::to_vec(&command).map_err(lost)?;
        if data.len() as u64 >= MAX {
            return Err(Error::Protocol("Pi input too large".into()));
        }
        data.push(b'\n');
        if command["type"] == "prompt" {
            File::create(self.folder.join("submitted"))
                .map_err(local)?
                .sync_all()
                .map_err(local)?;
        }
        self.input.try_send(data).map_err(lost)?;
        let deadline = Instant::now() + WAIT;
        loop {
            let mut value = self
                .output
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .map_err(lost)??;
            if value["type"] == "response" {
                if value["id"] != id || value["command"] != command["type"] {
                    return Err(lost("correlation"));
                }
                if value["success"] != true {
                    return Err(Error::Protocol(
                        value["error"]
                            .as_str()
                            .unwrap_or("Pi refused the command")
                            .to_owned(),
                    ));
                }
                return Ok(value["data"].take());
            }
            if self.events.len() >= 4096 {
                return Err(lost("overflow"));
            }
            self.events.push_back(value);
        }
    }
    pub fn poll(&mut self) -> Result<Option<Value>, Error> {
        if let Some(event) = self.events.pop_front() {
            return Ok(Some(event));
        }
        match self.output.recv_timeout(Duration::from_millis(20)) {
            Ok(value) => value.map(Some),
            Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
            Err(e) => Err(lost(e)),
        }
    }
}

pub fn image(bytes: &[u8]) -> Result<Value, Error> {
    use base64::prelude::*;
    let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "image/jpeg"
    } else if bytes.starts_with(b"GIF89a") || bytes.starts_with(b"GIF87a") {
        "image/gif"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "image/webp"
    } else {
        return Err(Error::Protocol("Select PNG, JPEG, GIF or WebP".into()));
    };
    Ok(json!({"type":"image","mimeType":mime,"data":BASE64_STANDARD.encode(bytes)}))
}
