//! Single-threaded Qt client. Only the appliance owns a Pi process.
use super::*;
use crate::web::request;
use std::sync::Arc;

#[derive(Clone)]
pub(super) struct Sender {
    thread: Arc<Thread>,
    session: String,
}
fn failure(mut conv: Pin<&mut qobject::Conversation>, reply: &Value) {
    conv.as_mut().rust_mut().commands = None;
    conv.as_mut().set_busy(false);
    conv.as_mut().set_backend_detail(QString::from(
        reply["error"].as_str().unwrap_or("Reconnect Pi."),
    ));
    conv.set_backend_state(QString::from("disconnected"));
}
impl Sender {
    pub(super) fn send(&self, command: Command) -> Result<(), ()> {
        let mut recovery = None;
        let (op, mut args) = match command {
            Command::Send {
                text,
                submission_id,
                attachments,
            } => {
                let mut record =
                    json!({"id":submission_id,"text":text,"files":attachments,"unknown":false});
                let images = match crate::web::images(&attachments) {
                    Ok(images) => images,
                    Err(e) => {
                        record["reason"] = json!(e.to_string());
                        post(&self.thread, move |conv| {
                            conv.delivery_failed(QString::from(record.to_string().as_str()))
                        });
                        return Err(());
                    }
                };
                recovery = Some(record);
                (
                    "pi.prompt",
                    json!({"message":text,"submission":submission_id,"images":images}),
                )
            }
            Command::Correct {
                text,
                submission_id,
                steer,
            } => {
                recovery = Some(json!({"id":submission_id,"text":text,"files":[]}));
                (
                    "pi.prompt",
                    json!({"message":text,"submission":submission_id,"steer":steer}),
                )
            }
            Command::Stop => ("pi.stop", json!({})),
            Command::SetModel(pick) => ("pi.model", pick),
            Command::Rename { title } => ("pi.rename", json!({"title":title})),
            Command::AdvanceProject(old, new) => {
                ("pi.advance", json!({"previous":old,"revision":new}))
            }
            Command::Disconnect => return Ok(()),
            _ => {
                post(&self.thread, |conv| {
                    conv.notice("This action is unavailable in browser Pi.".into())
                });
                return Err(());
            }
        };
        args["session"] = json!(self.session);
        let thread = self.thread.clone();
        request(op, "", "", args, move |reply| {
            post(&thread, move |mut conv| {
                if op == "pi.stop" {
                    conv.finish_stop(
                        reply["ok"] == true,
                        reply["error"].as_str().unwrap_or_default().into(),
                    );
                    return;
                }
                if reply["ok"] != true {
                    conv.as_mut().set_busy(false);
                    if let Some(mut record) = recovery {
                        record["unknown"] = json!(true);
                        record["reason"] =
                            json!("Pi did not confirm delivery. Check history before resending.");
                        conv.as_mut()
                            .delivery_failed(QString::from(record.to_string().as_str()));
                    }
                    conv.notice(
                        reply["error"]
                            .as_str()
                            .unwrap_or("Pi refused the action")
                            .into(),
                    );
                }
            })
        });
        Ok(())
    }
    fn poll(self, cursor: u64) {
        request(
            "pi.events",
            "",
            "",
            json!({"session":self.session,"cursor":cursor}),
            move |reply| {
                if reply["ok"] != true {
                    post(&self.thread, move |conv| failure(conv, &reply));
                    return;
                }
                for frame in reply["events"].as_array().into_iter().flatten() {
                    pi_chat::event(&self.thread, frame.clone())
                }
                post(&self.thread, move |mut conv| {
                    state(conv.as_mut(), &reply);
                    if let Some(tx) = conv.commands.clone() {
                        tx.poll(reply["cursor"].as_u64().unwrap_or_default());
                    }
                });
            },
        );
    }
}
fn state(mut conv: Pin<&mut qobject::Conversation>, reply: &Value) {
    conv.as_mut()
        .set_title(QString::from(reply["title"].as_str().unwrap_or_default()));
    conv.as_mut()
        .set_model(QString::from(reply["model"].as_str().unwrap_or_default()));
    conv.set_backend_detail(QString::from(reply["provider"].as_str().unwrap_or("Pi")));
}
impl qobject::Conversation {
    pub fn connect_backend(
        mut self: Pin<&mut Self>,
        data_dir: &QString,
        project_id: &QString,
        session_folder: &QString,
        binding: &QString,
        _host: &QString,
        fresh: bool,
    ) {
        if self.commands.is_some() || self.backend_state.to_string() == "connecting" {
            return;
        }
        self.as_mut().rust_mut().drafts = PathBuf::from(data_dir.to_string()).join("drafts");
        self.as_mut().set_backend_state(QString::from("connecting"));
        let thread = Arc::new(Thread {
            handle: self.qt_thread(),
            generation: self.generation,
        });
        request(
            "pi.attach",
            &project_id.to_string(),
            "",
            json!({"folder":session_folder.to_string(),"binding":binding.to_string(),"fresh":fresh}),
            move |reply| {
                let handle = thread.clone();
                post(&thread, move |mut conv| {
                    if reply["ok"] != true {
                        failure(conv, &reply);
                        return;
                    }
                    if !reply["models"]
                        .as_array()
                        .is_some_and(|models| !models.is_empty())
                    {
                        failure(
                            conv,
                            &json!({"error":"Connect Pi in Settings → Connections, then retry."}),
                        );
                        return;
                    }
                    let session = reply["session"].as_str().unwrap_or_default();
                    conv.as_mut().set_binding_id(QString::from(session));
                    conv.as_mut().set_working_folder(QString::from(
                        reply["folder"].as_str().unwrap_or_default(),
                    ));
                    conv.as_mut().set_busy_input_mode(QString::from("steer"));
                    conv.as_mut()
                        .set_models(QString::from(pi_chat::model_menu(&reply).as_str()));
                    conv.as_mut().replace_rows(
                        reply["messages"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(pi_chat::history)
                            .collect(),
                    );
                    state(conv.as_mut(), &reply);
                    conv.as_mut().set_busy(reply["busy"] == true);
                    let tx = Sender {
                        thread: handle,
                        session: session.into(),
                    };
                    conv.as_mut().rust_mut().commands = Some(tx.clone());
                    conv.set_backend_state(QString::from("ready"));
                    tx.poll(reply["cursor"].as_u64().unwrap_or_default());
                });
            },
        );
    }
}
