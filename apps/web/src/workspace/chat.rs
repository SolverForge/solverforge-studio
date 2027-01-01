//! One native Pi owner per Studio binding, independent of browser lifetimes.
use super::*;
use std::{
    collections::{HashMap, VecDeque},
    sync::{Mutex, mpsc},
    time::{Duration, Instant},
};
use studio_agent::{
    modeling::Toolkit,
    pi::{self, Session},
};

#[derive(Default)]
pub(super) struct Chats(Mutex<HashMap<String, Live>>);
struct Live {
    tx: mpsc::SyncSender<Call>,
    thread: std::thread::JoinHandle<()>,
}
struct Call {
    op: String,
    args: Value,
    reply: mpsc::Sender<io::Result<Value>>,
}
struct Owner {
    project: Option<String>,
    binding: String,
    folder: PathBuf,
    revision: Value,
    pi: Session,
    events: VecDeque<(Value, usize)>,
    bytes: usize,
    cursor: u64,
    state: Value,
}
fn field<'a>(args: &'a Value, key: &str) -> io::Result<&'a str> {
    args[key]
        .as_str()
        .ok_or_else(|| io::Error::other(format!("Missing {key}")))
}
fn images(args: &Value) -> io::Result<Vec<Value>> {
    let Some(value) = args.get("images") else {
        return Ok(Vec::new());
    };
    let files = value
        .as_array()
        .filter(|v| v.len() <= 10)
        .ok_or_else(|| io::Error::other("Attach up to ten images"))?;
    let mut total = 0;
    files
        .iter()
        .map(|file| {
            let bytes = STANDARD
                .decode(file.as_str().unwrap_or_default())
                .map_err(io::Error::other)?;
            total += bytes.len();
            if total > 10 * 1024 * 1024 {
                return Err(io::Error::other("Attachments exceed 10 MiB"));
            }
            pi::image(&bytes).map_err(io::Error::other)
        })
        .collect()
}

#[test]
fn attachments_use_pi_content_detection_not_paths() {
    assert!(images(&json!({"images":["YWJj"]})).is_err());
    assert!(images(&json!({"images":vec!["R0lGODlh";11]})).is_err());
    assert_eq!(
        images(&json!({"images":["R0lGODlh"]})).unwrap()[0]["mimeType"],
        "image/gif"
    );
}

fn service(project: Option<&str>, op: &str, args: Value) -> io::Result<Value> {
    let reply = client::request(Path::new(SERVICE), op, project, args)?;
    if reply["ok"] != true {
        return Err(io::Error::other(
            reply["error"]
                .as_str()
                .unwrap_or("Project unavailable")
                .to_owned(),
        ));
    }
    Ok(reply)
}
fn context(project: Option<&str>) -> io::Result<(PathBuf, Value)> {
    let data = Path::new(DATA);
    if project.is_some() {
        let current = service(project, "project.context", json!({}))?;
        let path = project_path(data, field(&current, "folder")?, false)?;
        return Ok((path, json!(field(&current, "revision")?)));
    }
    let folder = pi::directory(data)
        .map_err(io::Error::other)?
        .join("workspace");
    std::fs::create_dir_all(&folder)?;
    Ok((folder, Value::Null))
}
impl Chats {
    pub(super) fn call(
        &self,
        op: String,
        project: Option<String>,
        args: Value,
    ) -> io::Result<Value> {
        let data = Path::new(DATA);
        if op == "pi.configure" {
            let binary = pi::executable().map_err(io::Error::other)?;
            pi::login::configure(
                &binary,
                data,
                field(&args, "provider")?,
                field(&args, "key")?.to_owned(),
                args["logout"] == true,
            )
            .map_err(io::Error::other)?;
            return Ok(json!({"ok":true}));
        }
        if op == "pi.modeling" {
            Toolkit::installed()
                .and_then(|tools| tools.check())
                .map_err(io::Error::other)?;
            return Ok(json!({"ok":true}));
        }
        let mut owners = self
            .0
            .lock()
            .map_err(|_| io::Error::other("Session directory unavailable"))?;
        owners.retain(|_, live| !live.thread.is_finished());
        let sender = if op == "pi.attach" {
            let project = project.filter(|id| !id.is_empty());
            let (folder, revision) = context(project.as_deref())?;
            if project.is_some() && Path::new(field(&args, "folder")?) != folder {
                return Err(io::Error::other("Project folder changed"));
            }
            let mut profile = json!({"harness":"pi","gateway_profile":"local"});
            let selected = field(&args, "binding")?;
            let mut row = Value::Null;
            if !selected.is_empty() || args["fresh"] != true {
                if !selected.is_empty() {
                    profile["request_id"] = json!(selected);
                }
                row=service(project.as_deref(),"conversation.current",profile.clone())?["conversation"].take();
            }
            if row.is_null() {
                if !selected.is_empty() {
                    return Err(io::Error::other("Unknown Pi binding"));
                }
                row=service(project.as_deref(),"conversation.reserve",profile.clone())?["conversation"].take();
            }
            let binding = field(&row, "request_id")?.to_owned();
            if !row["session_id"].is_null() && row["session_id"] != binding {
                return Err(io::Error::other("Pi owner mismatch"));
            }
            if !owners.contains_key(&binding) {
                if owners.len() >= 8 {
                    return Err(io::Error::other("Too many live Pi sessions"));
                }
                let pi = Session::open(
                    &pi::executable().map_err(io::Error::other)?,
                    data,
                    &folder,
                    &binding,
                )
                .map_err(io::Error::other)?;
                profile["request_id"] = json!(binding);
                profile["session_id"] = json!(binding);
                service(project.as_deref(), "conversation.bind", profile)?;
                let owner = Owner {
                    project,
                    binding: binding.clone(),
                    folder,
                    revision,
                    pi,
                    events: VecDeque::new(),
                    cursor: 0,
                    bytes: 0,
                    state: json!({}),
                };
                let (tx, rx) = mpsc::sync_channel(16);
                let thread = std::thread::Builder::new().spawn(move || owner.run(rx))?;
                owners.insert(binding.clone(), Live { tx, thread });
            }
            binding
        } else {
            field(&args, "session")?.to_owned()
        };
        let tx = owners
            .get(&sender)
            .ok_or_else(|| io::Error::other("Reopen this Pi session"))?;
        let (reply, rx) = mpsc::channel();
        match tx.tx.try_send(Call { op, args, reply }) {
            Ok(()) => {}
            Err(mpsc::TrySendError::Full(_)) => return Err(io::Error::other("Pi is busy")),
            Err(mpsc::TrySendError::Disconnected(_)) => {
                owners.remove(&sender);
                return Err(io::Error::other("Reconnect Pi to check history"));
            }
        }
        drop(owners);
        rx.recv_timeout(Duration::from_secs(90))
            .map_err(|_| io::Error::other("Pi disconnected. Check history before resending."))?
    }
}

impl Owner {
    fn rpc(&mut self, body: Value) -> io::Result<Value> {
        self.pi.call(body).map_err(io::Error::other)
    }
    fn refresh(&mut self) -> io::Result<()> {
        let state = self.rpc(json!({"type":"get_state"}))?;
        let title = state["sessionName"].as_str().unwrap_or_default();
        let model = state["model"]["id"].as_str().unwrap_or_default();
        let provider = state["model"]["provider"].as_str().unwrap_or_default();
        let mut row = json!({"harness":"pi","gateway_profile":"local","request_id":self.binding,"session_id":self.binding});
        if !title.is_empty() && self.state["title"] != title {
            row["title"] = json!(title);
            service(self.project.as_deref(), "conversation.title", row.clone())?;
        }
        if !model.is_empty()
            && model != "unknown"
            && (self.state["model"] != model || self.state["provider"] != provider)
        {
            row["model"] = json!(format!("{provider}/{model}"));
            service(self.project.as_deref(), "conversation.model", row)?;
        }
        self.state = json!({"ok":true,"model":model,"provider":provider,"title":title,"busy":state["isStreaming"]});
        Ok(())
    }
    fn execute(&mut self, op: &str, args: Value) -> io::Result<Value> {
        match op {
            "pi.attach" => {
                let catalog = self.rpc(json!({"type":"get_available_models"}))?;
                self.refresh()?;
                if !catalog["models"]
                    .as_array()
                    .is_some_and(|models| !models.is_empty())
                {
                    return Err(io::Error::other(
                        "Connect Pi in Settings → Connections, then retry.",
                    ));
                }
                let mut reply = self.state.clone();
                reply["models"] = Value::Array(
                    catalog["models"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|m| json!({"provider":m["provider"],"id":m["id"]}))
                        .collect(),
                );
                reply["folder"] = json!(self.folder);
                reply["session"] = json!(self.binding);
                reply["cursor"] = json!(self.cursor);
                reply["messages"] = self.rpc(json!({"type":"get_messages"}))?["messages"].take();
                return Ok(reply);
            }
            "pi.events" => {
                let cursor = args["cursor"]
                    .as_u64()
                    .ok_or_else(|| io::Error::other("Invalid cursor"))?;
                let skip = cursor
                    .checked_sub(self.cursor - self.events.len() as u64)
                    .filter(|_| cursor <= self.cursor)
                    .ok_or_else(|| io::Error::other("Reopen Pi to refresh history"))?;
                let mut reply = self.state.clone();
                reply["events"] = Value::Array(
                    self.events
                        .iter()
                        .skip(skip as usize)
                        .map(|(event, _)| event.clone())
                        .collect(),
                );
                reply["cursor"] = json!(self.cursor);
                return Ok(reply);
            }
            "pi.prompt" => {
                if context(self.project.as_deref())? != (self.folder.clone(), self.revision.clone())
                {
                    return Err(io::Error::other("Project changed. Reopen before sending."));
                }
                let message = field(&args, "message")?;
                let behavior = if args["steer"] == true {
                    "steer"
                } else {
                    "followUp"
                };
                self.rpc(json!({"type":"prompt","message":message,"images":images(&args)?,"streamingBehavior":behavior}))?;
            }
            "pi.advance"
                if args["previous"] == self.revision
                    && args["revision"] == context(self.project.as_deref())?.1 =>
            {
                self.revision = args["revision"].clone()
            }
            "pi.stop" => {
                self.rpc(json!({"type":"abort"}))?;
            }
            "pi.model" => {
                self.rpc(json!({"type":"set_model","provider":field(&args,"provider")?,"modelId":field(&args,"model")?}))?;
                self.refresh()?;
            }
            "pi.rename" => {
                self.rpc(json!({"type":"set_session_name","name":field(&args,"title")?}))?;
                self.refresh()?;
            }
            _ => return Err(io::Error::other("Unsupported Pi action")),
        }
        Ok(json!({"ok":true}))
    }
    fn run(mut self, rx: mpsc::Receiver<Call>) {
        let mut waiting = Vec::new();
        let mut last = Instant::now();
        loop {
            if let Ok(call) = rx.try_recv() {
                last = Instant::now();
                if call.op == "pi.events" && call.args["cursor"] == self.cursor {
                    waiting.push((last, call));
                } else {
                    let result = self.execute(&call.op, call.args);
                    // A missing model must not pin an unauthenticated Pi after login.
                    let detach =
                        call.op == "pi.attach" && result.is_err() && self.state["busy"] != true;
                    let _ = call.reply.send(result);
                    if detach {
                        break;
                    }
                }
            }
            match self.pi.poll() {
                Ok(Some(frame)) => {
                    last = Instant::now();
                    if frame["type"] == "agent_start" {
                        self.state["busy"] = json!(true);
                    }
                    if frame["type"] == "agent_end" && self.refresh().is_err() {
                        break;
                    }
                    let size = frame.to_string().len();
                    self.events.push_back((frame, size));
                    self.cursor += 1;
                    self.bytes += size;
                    while self.bytes > 4 * 1024 * 1024 || self.events.len() > 4096 {
                        self.bytes -= self.events.pop_front().unwrap().1;
                    }
                }
                Ok(None) => {}
                Err(_) => break,
            }
            while waiting.first().is_some_and(|(start, call)| {
                start.elapsed() >= Duration::from_secs(2) || call.args["cursor"] != self.cursor
            }) {
                let (_, call) = waiting.remove(0);
                let _ = call.reply.send(self.execute(&call.op, call.args));
            }
            if last.elapsed() > Duration::from_secs(300) && self.state["busy"] != true {
                break;
            }
        }
    }
}
