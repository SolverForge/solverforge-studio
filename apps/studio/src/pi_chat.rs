//! Pi's owner and wire vocabulary stay separate from the gateway's admission fences.
use super::*;
use std::collections::BTreeMap;
#[cfg(not(target_os = "emscripten"))]
use studio_agent::pi::{self, Session};

#[cfg(not(target_os = "emscripten"))]
fn owner(link: &Link) -> Value {
    json!({"harness":"pi","gateway_profile":"local","request_id":link.binding})
}
#[cfg(not(target_os = "emscripten"))]
fn reserve(link: &mut Link) -> Result<(), AgentError> {
    let profile = json!({"harness":"pi","gateway_profile":"local"});
    let mut row = Value::Null;
    if !link.binding.is_empty() || !link.fresh {
        let lookup = if link.binding.is_empty() {
            profile.clone()
        } else {
            owner(link)
        };
        row = service(link, "conversation.current", lookup)?["conversation"].take();
    }
    if row.is_null() && !link.binding.is_empty() {
        return Err(AgentError::Protocol(
            "Pi session no longer belongs to this project".into(),
        ));
    }
    if row.is_null() {
        row = service(link, "conversation.reserve", profile)?["conversation"].take();
    }
    link.binding = row["request_id"]
        .as_str()
        .ok_or_else(|| AgentError::Protocol("Missing Pi binding".into()))?
        .into();
    if !row["session_id"].is_null() && row["session_id"] != link.binding {
        return Err(AgentError::Protocol("Wrong Pi owner".into()));
    }
    Ok(())
}
pub(super) fn model_menu(data: &Value) -> String {
    let mut groups = BTreeMap::<&str, Vec<&str>>::new();
    for item in data["models"].as_array().into_iter().flatten() {
        if let (Some(provider), Some(id)) = (item["provider"].as_str(), item["id"].as_str()) {
            groups.entry(provider).or_default().push(id);
        }
    }
    let providers: Vec<_> = groups
        .into_iter()
        .map(|(slug, models)| json!({"slug":slug,"name":slug,"models":models}))
        .collect();
    json!({"providers":providers}).to_string()
}
fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().into()
}
#[cfg(not(target_os = "emscripten"))]
fn update(thread: &Thread, link: &Link, session: &mut Session) -> Result<(), AgentError> {
    let state = session.call(json!({"type":"get_state"}))?;
    let model = text(&state["model"]["id"]);
    let provider = text(&state["model"]["provider"]);
    let mut title = text(&state["sessionName"]);
    if title.is_empty() && state["messageCount"].as_u64().unwrap_or_default() > 0 {
        let history = session.call(json!({"type":"get_messages"}))?;
        if let Some(first) = history["messages"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|msg| msg["role"] == "user")
        {
            title = message_text(first)
                .trim()
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .take(72)
                .collect();
            if !title.is_empty() {
                session.call(json!({"type":"set_session_name","name":title}))?;
            }
        }
    }
    if !model.is_empty() && model != "unknown" {
        remember_model(
            link,
            "pi",
            "local",
            &link.binding,
            &format!("{provider}/{model}"),
        );
    }
    if !title.is_empty() {
        let mut args = owner(link);
        args["title"] = json!(title);
        service(link, "conversation.title", args)?;
    }
    post(thread, move |mut conv| {
        conv.as_mut().set_title(QString::from(title.as_str()));
        conv.as_mut().set_model(QString::from(model.as_str()));
        conv.set_backend_detail(QString::from(
            format!("Local · {provider} · runs as your account").as_str(),
        ));
    });
    Ok(())
}
pub(super) fn history(message: &Value) -> Option<Row> {
    match message["role"].as_str()? {
        "user" => Some(snapshot_row(message)),
        "assistant" => {
            let mut row = snapshot_row(message);
            if row.text.is_empty() {
                row.text = text(&message["errorMessage"]);
            }
            (!row.text.is_empty()).then_some(row)
        }
        "toolResult" => {
            let mut row = Row::new(
                "tool",
                tool_row_text(&text(&message["toolName"]), Some(&message_text(message))),
            );
            row.id = text(&message["toolCallId"]);
            row.status = if message["isError"] == true {
                "failed"
            } else {
                "done"
            }
            .into();
            Some(row)
        }
        _ => None,
    }
}
pub(super) fn event(thread: &Thread, frame: Value) {
    post(thread, move |mut conv| {
        let msg = &frame["message"];
        match frame["type"].as_str().unwrap_or_default() {
            "agent_start" => {
                conv.as_mut().rust_mut().turns += 1;
                conv.set_busy(true);
            }
            "agent_end" => conv.set_busy(false),
            "message_start" if msg["role"] == "user" => conv.push(snapshot_row(msg)),
            "message_update" => {
                let delta = &frame["assistantMessageEvent"];
                if delta["type"] == "text_delta" {
                    let value = text(&delta["delta"]);
                    if conv.rows.last().is_some_and(|r| r.streaming) {
                        conv.update_last(|row| row.text.push_str(&value));
                    } else {
                        let mut row = Row::streaming("assistant");
                        row.text = value;
                        conv.push(row);
                    }
                }
            }
            "message_end" if msg["role"] == "assistant" => {
                if conv.rows.last().is_some_and(|r| r.streaming) {
                    conv.as_mut().update_last(|row| row.streaming = false);
                } else if let Some(row) = history(msg) {
                    conv.as_mut().push(row);
                }
                if let Some(count) = msg["usage"]["totalTokens"].as_u64() {
                    let usage = json!({"input":msg["usage"]["input"],"output":msg["usage"]["output"],"total":count,"calls":1});
                    conv.as_mut()
                        .set_usage(QString::from(usage.to_string().as_str()));
                }
                if msg["stopReason"] == "aborted" {
                    conv.notice("Stopped".into());
                }
            }
            "tool_execution_start" => {
                let mut row = Row::new(
                    "tool",
                    tool_row_text(&text(&frame["toolName"]), Some(&frame["args"].to_string())),
                );
                row.status = "running".into();
                row.id = text(&frame["toolCallId"]);
                conv.push(row);
            }
            "tool_execution_end" => {
                let id = text(&frame["toolCallId"]);
                conv.update_where(
                    |r| r.id == id && r.kind == "tool",
                    |r| {
                        r.status = if frame["isError"] == true {
                            "failed"
                        } else {
                            "done"
                        }
                        .into();
                        r.text
                            .push_str(&format!("\n{}", message_text(&frame["result"])));
                    },
                );
            }
            "auto_retry_start" => conv.notice("Pi is retrying the provider request.".into()),
            "compaction_start" => conv.notice("Pi is compacting this conversation.".into()),
            _ => {}
        }
    });
}
#[cfg(not(target_os = "emscripten"))]
fn send(
    session: &mut Session,
    link: &mut Link,
    thread: &Thread,
    id: String,
    message: String,
    files: Vec<String>,
    behavior: &str,
) -> Result<(), AgentError> {
    let result = (|| {
        link.check_project()?;
        let images = map_images(&files, pi::image)?;
        let pending = link
            .data
            .join("pi")
            .join(format!("{}.pending", link.binding));
        let record = json!({"id":id,"unknown":true,"text":message,"files":files,"reason":"Pi stopped before confirming delivery. Check history first."});
        std::fs::write(&pending, record.to_string())
            .map_err(|e| AgentError::Protocol(e.to_string()))?;
        let reply = session.call(
            json!({"type":"prompt","message":message,"images":images,"streamingBehavior":behavior}),
        );
        if !matches!(reply, Err(AgentError::Transport(_))) {
            let _ = std::fs::remove_file(pending);
        }
        reply.map(|_| ())
    })();
    if let Err(err) = result {
        failed_delivery(thread, &err, &id, &message, &files);
        if matches!(err, AgentError::Transport(_)) {
            return Err(err);
        }
        let state = session.call(json!({"type":"get_state"}))?;
        post(thread, move |mut conv| {
            conv.as_mut().set_busy(state["isStreaming"] == true)
        });
    }
    Ok(())
}
#[cfg(not(target_os = "emscripten"))]
pub(super) fn run(
    thread: &Thread,
    commands: &mpsc::Receiver<Command>,
    mut link: Link,
) -> Result<(), AgentError> {
    link.check_project()?;
    let binary = pi::executable()?;
    reserve(&mut link)?;
    let binding = link.binding.clone();
    post(thread, move |conv| {
        conv.set_binding_id(QString::from(binding.as_str()))
    });
    if link.project.is_empty() {
        link.cwd = pi::directory(&link.data)?.join("workspace");
        std::fs::create_dir_all(&link.cwd).map_err(|e| AgentError::Protocol(e.to_string()))?;
    }
    let mut session = Session::open(&binary, &link.data, &link.cwd, &link.binding)?;
    let mut args = owner(&link);
    args["session_id"] = json!(link.binding);
    service(&link, "conversation.bind", args)?;
    let catalog = session.call(json!({"type":"get_available_models"}))?;
    if !catalog["models"].as_array().is_some_and(|m| !m.is_empty()) {
        return Err(AgentError::Protocol(
            "Connect Pi in Settings → Connections, then retry.".into(),
        ));
    }
    let menu = model_menu(&catalog);
    let snapshot = session.call(json!({"type":"get_messages"}))?;
    let rows = snapshot["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(history)
        .collect();
    let folder = link.cwd.display().to_string();
    update(thread, &link, &mut session)?;
    let pending = link
        .data
        .join("pi")
        .join(format!("{}.pending", link.binding));
    if let Ok(record) = std::fs::read_to_string(&pending)
        && serde_json::from_str::<Value>(&record).is_ok()
    {
        post(thread, move |conv| {
            conv.delivery_failed(QString::from(record.as_str()))
        });
    }
    post(thread, move |mut conv| {
        conv.as_mut().replace_rows(rows);
        conv.as_mut().set_busy_input_mode(QString::from("steer"));
        conv.as_mut().set_models(QString::from(menu.as_str()));
        conv.as_mut()
            .set_working_folder(QString::from(folder.as_str()));
        conv.set_backend_state(QString::from("ready"));
    });
    loop {
        match commands.try_recv() {
            Err(mpsc::TryRecvError::Disconnected) | Ok(Command::Disconnect) => return Ok(()),
            Err(mpsc::TryRecvError::Empty) => {}
            Ok(Command::AdvanceProject(old, new)) => link.advance(&old, new),
            Ok(Command::Send {
                text,
                submission_id,
                attachments,
            }) => send(
                &mut session,
                &mut link,
                thread,
                submission_id,
                text,
                attachments,
                "followUp",
            )?,
            Ok(Command::Correct {
                text,
                submission_id,
                ..
            }) => send(
                &mut session,
                &mut link,
                thread,
                submission_id,
                text,
                vec![],
                "steer",
            )?,
            Ok(command) => {
                let request = match command {
                    Command::Stop => json!({"type":"abort"}),
                    Command::Rename { title } => json!({"type":"set_session_name","name":title}),
                    Command::SetModel(pick) => {
                        json!({"type":"set_model","provider":pick["provider"],"modelId":pick["model"]})
                    }
                    _ => {
                        post(thread, |conv| {
                            conv.notice("This action is unavailable in Pi.".into())
                        });
                        continue;
                    }
                };
                match session.call(request) {
                    Ok(_) => update(thread, &link, &mut session)?,
                    Err(err @ AgentError::Protocol(_)) => {
                        post(thread, move |conv| conv.notice(err.to_string()))
                    }
                    Err(err) => return Err(err),
                }
            }
        }
        if let Some(frame) = session.poll()? {
            if frame["type"] == "agent_end" {
                update(thread, &link, &mut session)?;
            }
            event(thread, frame);
        }
    }
}
