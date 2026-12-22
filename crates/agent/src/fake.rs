//! A scripted fake Hermes gateway for tests and the desktop dev loop. It
//! speaks just enough of `hermes-gateway-v1` over one loopback WebSocket:
//! discovery, session snapshots, prompts, controls and execution-stamped
//! events. It never talks to a model, so Studio's wire behavior is checked
//! without spending tokens.
//!
//! The scenario lives in [`Script`]: which controls are refused, what
//! `config.get` answers and the turn a `prompt.submit` starts. Every call is
//! recorded, so tests assert on what Studio actually sent.

use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::Write as _;
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tungstenite::{Message, accept_hdr};

const PROTOCOL: &str = "hermes-gateway-v1";
const SESSION: &str = "fake-session-1";

/// One queued event and the moment it may leave.
struct Due {
    at: Instant,
    terminal: bool,
    message: String,
}

#[derive(Default)]
struct ScriptInner {
    #[cfg(test)]
    remote: Option<(&'static str, &'static str)>,
    rich: bool,
    active_admission: Option<String>,
    refuse_interrupts: bool,
    busy_input_mode: &'static str,
    approval_mode: Option<String>,
    /// Every `prompt.submit` starts a turn spread over this duration.
    auto_turn: Option<Duration>,
    generation: i64,
    edits: i64,
    history: Option<Vec<Value>>,
    session: Option<String>,
    model: Option<String>,
    busy: bool,
    /// A Stop held the queue (`hold_queue`): submissions wait until
    /// `prompt.resume_queue` or the FIFO drains them.
    held: bool,
    /// Queued admissions, FIFO: `{admission_id, input_id, text, status}`.
    pending: VecDeque<Value>,
    next_admission: u64,
    lose_queue_reply: bool,
    approvals: VecDeque<Value>,
    events_sent: i64,
    outgoing: VecDeque<Due>,
    calls: Vec<(String, Value)>,
}

/// The scenario one fake gateway runs.
#[derive(Default)]
pub struct Script(Mutex<ScriptInner>);

impl Script {
    /// Reproduce a live transcript with both tool outcomes and wide blocks.
    pub fn rich_transcript(&self) {
        self.0.lock().unwrap().rich = true;
    }
    /// Another viewer answers the first request before this client's click arrives.
    pub fn competing_approvals(&self) {
        let mut inner = self.0.lock().unwrap();
        inner.generation = 1;
        inner.busy = true;
        for (id, command) in [("p1", "mkdir reports"), ("p2", "mkdir exports")] {
            inner
                .approvals
                .push_back(json!({"kind":"approval", "prompt_id":id,
                "execution_generation":1, "choices":["once","deny"],
                "description":"Create directory", "command":command}));
        }
    }

    pub fn lose_next_queue_reply(&self) {
        self.0.lock().unwrap().lose_queue_reply = true;
    }

    pub fn new() -> Self {
        Self::default()
    }

    /// Every `session.interrupt` is refused as `stale_generation`, as if the
    /// turn had ended between the click and the control.
    pub fn refuse_interrupts(&self) -> &Self {
        self.0.lock().unwrap().refuse_interrupts = true;
        self
    }

    /// The backend's `display.busy_input_mode` answer.
    pub fn busy_input_mode(&self, mode: &'static str) -> &Self {
        self.0.lock().unwrap().busy_input_mode = mode;
        self
    }

    /// Every `prompt.submit` starts a turn spread over `spread`, so a live
    /// dev session behaves like a real one without a model behind it.
    pub fn auto_turn(&self, spread: Duration) -> &Self {
        self.0.lock().unwrap().auto_turn = Some(spread);
        self
    }

    /// Queue one execution-stamped session event.
    pub fn stamp(&self, kind: &str, payload: Value) -> &Self {
        self.stamp_later(kind, payload, Duration::ZERO)
    }

    /// Queue one execution-stamped session event that leaves after `delay`.
    /// A `message.start` claims the next generation; every other kind names
    /// the generation it was queued under. Busy flips off only when the
    /// completion actually leaves (the pump), never at queue time.
    pub fn stamp_later(&self, kind: &str, payload: Value, delay: Duration) -> &Self {
        let mut inner = self.0.lock().unwrap();
        inner.events_sent += 1;
        let params = json!({
            "type": kind,
            "session_id": inner.session.as_deref().unwrap_or(SESSION),
            "seq": inner.events_sent,
            "admission_id": inner.active_admission,
            "authority_epoch": 7,
            "execution_generation": inner.generation,
            "payload": payload,
        });
        let message = json!({"method": "event", "params": params}).to_string();
        inner.outgoing.push_back(Due {
            terminal: kind == "message.complete",
            at: Instant::now() + delay,
            message,
        });
        self
    }

    /// The turn a `prompt.submit` starts: reasoning, one tool call, then the
    /// reply, spread over `spread`. Use `Duration::ZERO` for deterministic
    /// tests. Everything the turn stamps names its one generation.
    pub fn turn(&self, spread: Duration) -> &Self {
        self.0.lock().unwrap().generation += 1;
        if self.0.lock().unwrap().rich {
            let intro = "### Morning routes\n\n**Two vans** cover `C-101`. See [HiGHS](https://highs.dev).\n\n- Check capacity\n- Compare *distance*\n\n> The return trip counts.\n\n";
            let code = "```sh\nhighs --time_limit 60 --solution_file bakery-morning.lp.sol bakery-morning.lp\n```\n\n";
            let table = "| Result | Distance |\n|---|---:|\n| Your 60-second solve | 119.273 km |";
            return self.stamp("tool.start",json!({"tool_id":"one","name":"read_file","args_text":"load.lp"}))
                .stamp_later("tool.complete",json!({"tool_id":"one","name":"read_file","summary":"read load.lp","duration_s":0.4}),spread/5)
                .stamp_later("tool.start",json!({"tool_id":"two","name":"terminal","args_text":"highs missing.lp"}),spread/4)
                .stamp_later("tool.complete",json!({"tool_id":"two","name":"terminal","summary":"missing.lp not found","is_error":true}),spread/2)
                .stamp_later("message.start",json!({}),spread/2)
                .stamp_later("message.delta",json!({"text":intro}),spread*3/5)
                .stamp_later("message.delta",json!({"text":code}),spread*7/10)
                .stamp_later("message.delta",json!({"text":table}),spread*4/5)
                .stamp_later("message.complete",json!({"text":format!("{intro}{code}{table}"),"status":"complete"}),spread);
        }
        self.stamp("reasoning.delta", json!({"text": "Reading the formulation. "}))
            .stamp_later("reasoning.available", json!({"text": "Reading the formulation. The capacity check runs per van."}), spread / 6)
            .stamp_later("tool.start", json!({"tool_id": "t1", "name": "read_file", "args_text": "load.lp"}), spread / 4)
            .stamp_later("tool.complete", json!({"tool_id": "t1", "name": "read_file", "summary": "read load.lp", "duration_s": 0.4}), spread / 2)
            .stamp("message.start", json!({}))
            .stamp_later(
                "message.delta",
                json!({"text": "Working on it. "}),
                spread * 3 / 4,
            )
            .stamp_later(
                "message.complete",
                json!({"text": "Working on it. Done.", "status": "complete", "usage":{"input":31,"output":12,"total":43,"calls":1}}),
                spread,
            )
    }

    /// Every call the client made, in order.
    pub fn calls(&self) -> Vec<(String, Value)> {
        self.0.lock().unwrap().calls.clone()
    }

    /// A finished turn releases the FIFO unless a Stop held it: the next
    /// queued submission runs.
    fn advance(&self, spread: Duration) {
        let mut inner = self.0.lock().unwrap();
        if inner.held || inner.busy || inner.pending.is_empty() {
            return;
        }
        inner.active_admission = inner
            .pending
            .pop_front()
            .and_then(|row| row["admission_id"].as_str().map(str::to_owned));
        inner.busy = true;
        drop(inner);
        self.turn(spread);
    }
}

fn snapshot_from(inner: &ScriptInner) -> Value {
    json!({
        "session_id": inner.session.as_deref().unwrap_or(SESSION),
        "revision": 1 + inner.edits,
        "execution_generation": inner.generation,
        "running": inner.busy,
        "queue_held": inner.held,
        "pending": (inner.rich && inner.busy).then(||json!({"admission_id":inner.active_admission.as_deref().unwrap_or("live"),"status":"started","text":"Active input"})).into_iter().chain(inner.pending.iter().cloned()).collect::<Vec<_>>(),
        "prompts": inner.approvals,
        "messages": inner.history.clone().unwrap_or_else(||vec![
            json!({"role": "user", "content": "hello", "row_id":11}),
            json!({"role": "assistant", "content": "Ready.","row_id":12}),
        ]),
        "title": if inner.session.is_some() {"Branched conversation"}else{"Scripted session"},
        "model": inner.model.as_deref().unwrap_or("fake-model"),
        "approval_mode": inner.approval_mode.as_deref().unwrap_or("manual"),
        "skills": ["humanizer"],
    })
}

fn record(inner: &mut ScriptInner, method: &str, params: &Value) {
    inner.calls.push((method.to_owned(), params.clone()));
    println!(
        "CALL {method} [busy={} pending={} gen={} held={}]",
        inner.busy,
        inner.pending.len(),
        inner.generation,
        inner.held
    );
    // The example binary logs to a file, whose buffer would hide calls.
    std::io::stdout().flush().ok();
}

type Children = Arc<Mutex<std::collections::HashMap<String, Arc<Script>>>>;

/// Answer one JSON-RPC frame. Queued events leave through the pump thread.
fn handle(
    root: &Arc<Script>,
    children: &Children,
    active: &Mutex<Arc<Script>>,
    line: &str,
) -> Vec<String> {
    let frame = match serde_json::from_str::<Value>(line) {
        Ok(frame) => frame,
        Err(_) => return Vec::new(),
    };
    let Some(id) = frame.get("id").cloned() else {
        return Vec::new();
    };
    let method = frame["method"].as_str().unwrap_or_default().to_owned();
    let params = frame.get("params").cloned().unwrap_or(Value::Null);
    let sid = params["session_id"].as_str().unwrap_or(SESSION);
    let script = children
        .lock()
        .unwrap()
        .get(sid)
        .cloned()
        .unwrap_or_else(|| root.clone());
    if method == "session.resume" || method == "prompt.submit" {
        *active.lock().unwrap() = script.clone();
    }
    let mut terminal = None;
    let reply = {
        let mut inner = script.0.lock().unwrap();
        if inner.refuse_interrupts && method == "session.interrupt" {
            record(&mut inner, &method, &params);
            json!({
                "jsonrpc": "2.0", "id": id,
                "error": {"code": 4009, "message": "that turn already ended",
                          "data": {"reason": "stale_generation"}},
            })
        } else {
            match method.as_str() {
                "runtime.describe" => json!({"jsonrpc": "2.0", "id": id, "result": {
                    "profile_id": profile_id(&inner),
                    "instance_id": "fake-instance",
                    "capabilities": ["client-identity-v1", "plugin-rpc-v1"],
                    "session_create": {"parameters": ["client"]},
                }}),
                "session.create" | "session.resume" | "session.info" => {
                    record(&mut inner, &method, &params);
                    let snap = snapshot_from(&inner);
                    json!({"jsonrpc": "2.0", "id": id, "result": snap})
                }
                "image.attach_bytes"
                    if params["content_base64"]
                        .as_str()
                        .is_some_and(|s| s.starts_with("iVBOR")) =>
                {
                    json!({"jsonrpc":"2.0","id":id,"result":{"path":"/fake/cache/image.png","mime":"image/png"}})
                }
                "session.mutate"
                    if params["operation"] == "branch" || params["operation"] == "rewind" =>
                {
                    record(&mut inner, &method, &params);
                    let branch = params["operation"] == "branch";
                    let mut snapshot = snapshot_from(&inner);
                    let rows = snapshot["messages"].as_array_mut().unwrap();
                    let key = if branch {
                        "through_message_id"
                    } else {
                        "target_message_id"
                    };
                    if let Some(i) = rows.iter().position(|m| {
                        m["row_id"] == params["payload"][key] && (branch || m["role"] == "user")
                    }) && params["session_id"] == inner.session.as_deref().unwrap_or(SESSION)
                        && !inner.busy
                        && params["expected_revision"] == inner.edits + 1
                        && params["expected_generation"] == inner.generation
                    {
                        inner.edits += 1;
                        let mut result = json!({"revision":inner.edits+1,"session_id":sid,"operation":params["operation"]});
                        if branch {
                            rows.truncate(i + 1);
                            let mut children = children.lock().unwrap();
                            let child = format!("child-{}", children.len() + 1);
                            result["branched_session_id"] = json!(child);
                            let instance = ScriptInner {
                                session: Some(child.clone()),
                                history: Some(rows.clone()),
                                model: inner.model.clone(),
                                auto_turn: inner.auto_turn,
                                busy_input_mode: inner.busy_input_mode,
                                ..Default::default()
                            };
                            children.insert(child, Arc::new(Script(Mutex::new(instance))));
                        } else {
                            rows.truncate(i);
                            inner.history = Some(rows.clone());
                        }
                        json!({"jsonrpc":"2.0","id":id,"result":result})
                    } else {
                        json!({"jsonrpc":"2.0","id":id,"error":{"code":4009,"message":"stale history","data":{"reason":"revision_conflict"}}})
                    }
                }
                "config.set" if params["key"] == "approvals.mode" => {
                    record(&mut inner, &method, &params);
                    inner.approval_mode = params["value"].as_str().map(str::to_owned);
                    json!({"jsonrpc":"2.0","id":id,"result":{"key":"approvals.mode","value":params["value"]}})
                }
                "config.set" => json!({"jsonrpc":"2.0","id":id,"error":{"code":4009,
                    "message":"use_session_mutation_model","data":{"reason":"use_session_mutation_model"}}}),
                "session.mutate" if params["operation"] == "model" => {
                    record(&mut inner, &method, &params);
                    let payload = &params["payload"];
                    let revision = 1 + inner.edits;
                    let generation = inner.generation;
                    let reason = if params["session_id"]
                        != inner.session.as_deref().unwrap_or(SESSION)
                        || params["request_id"].as_str().is_none_or(str::is_empty)
                        || !payload["model"].is_string()
                        || !payload["provider"].is_string()
                    {
                        Some("invalid_params")
                    } else if params["expected_revision"] != revision {
                        Some("revision_conflict")
                    } else if params["expected_generation"] != generation {
                        Some("stale_generation")
                    } else if inner.busy {
                        Some("session_busy")
                    } else {
                        None
                    };
                    if let Some(reason) = reason {
                        json!({"jsonrpc":"2.0","id":id,"error":{"code":4009,"message":reason,
                            "data":{"reason":reason,"revision":revision,"execution_generation":generation}}})
                    } else if payload["model"] == "gpt-5.2-expensive"
                        && payload["confirm"] != format!("guard-{revision}-{generation}")
                    {
                        json!({"jsonrpc":"2.0","id":id,"result":{"session_id":sid,"operation":"model",
                            "status":"confirmation_required","confirm_required":true,"confirm":format!("guard-{revision}-{generation}"),
                            "confirm_message":"This model costs more per turn."}})
                    } else {
                        inner.model = payload["model"].as_str().map(str::to_owned);
                        inner.edits += 1;
                        let info = snapshot_from(&inner);
                        drop(inner);
                        script.stamp_later("session.info", info, Duration::ZERO);
                        json!({"jsonrpc":"2.0","id":id,"result":{"session_id":sid,"operation":"model",
                            "revision":revision+1,"model":payload["model"]}})
                    }
                }
                "client.capabilities" | "session.mutate" => {
                    record(&mut inner, &method, &params);
                    json!({"jsonrpc": "2.0", "id": id, "result": {"ok": true}})
                }
                "config.get" => json!({"jsonrpc": "2.0", "id": id, "result": {
                    "key": params["key"],
                    "value": inner.busy_input_mode,
                }}),
                "model.options" if params["picker_usage"] == true => json!({
                    "jsonrpc":"2.0", "id":id, "result":{"providers":[]}
                }),
                "model.options" => json!({"jsonrpc": "2.0", "id": id, "result": {
                    "providers": [
                        {"slug": "openai", "name": "OpenAI",
                         "models": ["gpt-5.2", "gpt-5.2-expensive"],
                         "is_current": true},
                        {"slug": "anthropic", "name": "Anthropic",
                         "models": ["claude-fake-4"], "is_current": false},
                    ],
                }}),
                "prompt.submit" => {
                    record(&mut inner, &method, &params);
                    let auto = inner.auto_turn;
                    let text = params["text"].as_str().unwrap_or_default().to_owned();
                    if inner.busy {
                        // FIFO: the submission waits behind the running turn.
                        let admission = {
                            inner.next_admission += 1;
                            let admission = json!({
                                "admission_id": format!("adm-{}", inner.next_admission),
                                "input_id": params["submission_id"],
                                "text": text,
                                "status": "queued",
                            });
                            inner.pending.push_back(admission.clone());
                            if std::mem::take(&mut inner.lose_queue_reply) {
                                return Vec::new();
                            }
                            admission
                        };
                        json!({"jsonrpc": "2.0", "id": id, "result": {
                            "session_id": sid, "status": "queued",
                            "admission_id": admission["admission_id"],
                        }})
                    } else {
                        inner.busy = true;
                        inner.active_admission = None;
                        let mut rows = snapshot_from(&inner)["messages"]
                            .as_array()
                            .unwrap()
                            .clone();
                        inner.edits += 1;
                        rows.push(json!({"role":"user","content":text,"row_id":100+inner.edits,"attachments":params["attachments"]}));
                        inner.history = Some(rows);
                        if let Some(spread) = auto {
                            // Queue the turn's frames now; turn() claims the
                            // generation and the pump sends each frame when due.
                            std::mem::drop(inner);
                            script.turn(spread);
                            inner = script.0.lock().unwrap();
                        }
                        json!({"jsonrpc": "2.0", "id": id, "result": {
                            "session_id": sid, "status": "started",
                            "execution_generation": inner.generation,
                        }})
                    }
                }
                "session.interrupt" => {
                    record(&mut inner, &method, &params);
                    if params["hold_queue"] == true {
                        // A person's Stop parks the queue.
                        inner.held = true;
                    }
                    if inner.busy {
                        inner.busy = false;
                        // Stop and normal completion compete for the same turn under the lock.
                        inner.outgoing.clear();
                        inner.events_sent += 1;
                        terminal = Some(json!({"method":"event","params":{
                            "type":"message.complete", "session_id":sid, "seq":inner.events_sent,
                            "authority_epoch":7, "execution_generation":inner.generation,
                            "payload":{"status":"interrupted","text":""}
                        }}).to_string());
                        json!({"jsonrpc": "2.0", "id": id, "result": {
                            "status": "interrupted", "interrupted": true}})
                    } else {
                        json!({"jsonrpc": "2.0", "id": id, "result": {
                            "status": "not_interrupted", "interrupted": false}})
                    }
                }
                "prompt.resume_queue" => {
                    record(&mut inner, &method, &params);
                    inner.held = false;
                    let advance = (!inner.busy && !inner.pending.is_empty())
                        .then(|| inner.auto_turn.unwrap_or_default());
                    let reply =
                        json!({"jsonrpc": "2.0", "id": id, "result": snapshot_from(&inner)});
                    drop(inner);
                    if let Some(spread) = advance {
                        script.advance(spread);
                    }
                    reply
                }
                "prompt.cancel" => {
                    record(&mut inner, &method, &params);
                    let admission_id = params["admission_id"].as_str().unwrap_or_default();
                    inner
                        .pending
                        .retain(|row| row["admission_id"] != params["admission_id"]);
                    json!({"jsonrpc": "2.0", "id": id, "result": {
                        "admission_id": admission_id, "status": "terminal"}})
                }
                "session.steer" | "session.redirect" => {
                    record(&mut inner, &method, &params);
                    json!({"jsonrpc": "2.0", "id": id, "result": {
                        "status": "redirected",
                        "text": params["text"],
                        "execution_generation": inner.generation,
                        "authority_epoch": 7,
                    }})
                }
                "approval.respond" | "clarify.respond" => {
                    record(&mut inner, &method, &params);
                    let key = &params["prompt_id"];
                    if params["execution_generation"] != inner.generation {
                        json!({"jsonrpc":"2.0","id":id,"error":{"code":4009,"message":"stale generation","data":{"reason":"stale_generation"}}})
                    } else {
                        let current = inner
                            .approvals
                            .front()
                            .is_some_and(|p| p["prompt_id"] == *key);
                        if current
                            && (method != "approval.respond"
                                || !matches!(params["choice"].as_str(), Some("once" | "deny")))
                        {
                            json!({"jsonrpc":"2.0","id":id,"error":{"code":-32602,"message":"invalid_params"}})
                        } else {
                            if current {
                                inner.approvals.pop_front();
                                inner.busy = !inner.approvals.is_empty();
                            }
                            let status = if current && key != "p1" {
                                "resolved"
                            } else {
                                "already_resolved"
                            };
                            json!({"jsonrpc":"2.0","id":id,"result":{"status":status,"prompt_id":key}})
                        }
                    }
                }
                "slash.exec" => json!({"jsonrpc": "2.0", "id": id, "result": {
                    "type": "exec", "output": format!("ran {}", params["command"])}}),
                _ => json!({"jsonrpc": "2.0", "id": id, "error": {
                    "code": -32601, "message": format!("unknown method {method}")}}),
            }
        }
    };
    std::iter::once(reply.to_string()).chain(terminal).collect()
}

/// Serve connections forever. Each frame's reply goes out first, then the
/// events the call queued, each no earlier than its scheduled moment.
pub fn serve(listener: TcpListener, script: Arc<Script>) -> std::io::Result<()> {
    let children = Children::default();
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            continue;
        };
        let script = script.clone();
        let children = children.clone();
        std::thread::spawn(move || {
            let _ = serve_one(stream, script, children);
        });
    }
    Ok(())
}

fn profile_id(_script: &ScriptInner) -> &'static str {
    #[cfg(test)]
    if let Some((profile, _)) = _script.remote {
        return profile;
    }
    "/fake"
}
fn serve_one(
    stream: TcpStream,
    script: Arc<Script>,
    children: Children,
) -> tungstenite::Result<()> {
    // A second socket for the scheduled events, cloned before the accept
    // consumes the handshake.
    let writer_socket = stream.try_clone()?;
    let callback = |_request: &tungstenite::http::Request<()>,
                    mut response: tungstenite::http::Response<()>| {
        #[cfg(test)]
        if let Some((_, token)) = script.0.lock().unwrap().remote {
            if _request.uri().path() != "/api/ws"
                || _request.uri().query() != Some(token)
                || _request.headers().contains_key("Sec-WebSocket-Protocol")
            {
                return Err(tungstenite::http::Response::builder()
                    .status(401)
                    .body(None)
                    .unwrap());
            }
            return Ok(response);
        }
        response.headers_mut().insert(
            "Sec-WebSocket-Protocol",
            tungstenite::http::HeaderValue::from_static(PROTOCOL),
        );
        Ok(response)
    };
    // A failed handshake is that connection's problem; the listener goes on.
    let mut socket = match accept_hdr(stream, callback) {
        Ok(socket) => socket,
        Err(_) => return Ok(()),
    };
    // A pump sends the script's queued events as they fall due; the reader
    // loop stays free to answer calls meanwhile.
    let active = Arc::new(Mutex::new(script.clone()));
    let pump_script = Arc::downgrade(&active);
    std::thread::spawn(move || {
        let mut writer = tungstenite::WebSocket::from_raw_socket(
            writer_socket,
            tungstenite::protocol::Role::Server,
            None,
        );
        loop {
            std::thread::sleep(Duration::from_millis(40));
            let Some(active) = pump_script.upgrade() else {
                return;
            };
            let script = active.lock().unwrap().clone();
            let now = Instant::now();
            let mut due = Vec::new();
            {
                let mut inner = script.0.lock().unwrap();
                let mut keep = VecDeque::new();
                for item in inner.outgoing.drain(..) {
                    if item.at <= now {
                        due.push(item);
                    } else {
                        keep.push_back(item);
                    }
                }
                if due.iter().any(|item| item.terminal) {
                    inner.busy = false;
                }
                inner.outgoing = keep;
            }
            for item in due {
                if writer.send(Message::text(item.message)).is_err() {
                    return;
                }
                if item.terminal {
                    let spread = script.0.lock().unwrap().auto_turn.unwrap_or_default();
                    script.advance(spread);
                }
            }
        }
    });
    loop {
        let line = match socket.read()? {
            Message::Text(line) => line,
            Message::Ping(payload) => {
                socket.send(Message::Pong(payload))?;
                continue;
            }
            Message::Close(_) => break,
            _ => continue,
        };
        let replies = handle(&script, &children, &active, line.as_str());
        if replies.is_empty() {
            break;
        }
        for reply in replies {
            socket.send(Message::text(reply))?;
        }
    }
    Ok(())
}

/// The `hermes gateway attach --json` verdict for this gateway: the shell
/// shim `ci/fakegw/hermes` prints it, so discovery finds the scripted owner.
pub fn attach_verdict(port: u16, code_sha: &str) -> String {
    json!({
        "state": "ready",
        "url": format!("ws://127.0.0.1:{port}/api/ws"),
        "protocol": PROTOCOL,
        "ticket": "fake-ticket",
        "endpoint": {
            "profile_id": "/fake",
            "instance_id": "fake-instance",
            "runtime_protocol": 1,
            "capabilities": ["client-identity-v1"],
            "code_sha": code_sha,
        },
        "client_code_sha": code_sha,
    })
    .to_string()
}

#[cfg(test)]
mod remote;
