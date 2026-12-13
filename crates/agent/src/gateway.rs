//! The session operations Studio uses, over one connection. Sessions,
//! models, skills and approvals belong to the gateway; Studio only asks.

use crate::{AgentError, Connection, Endpoint, Frame, attach};
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;

const CALL: Duration = Duration::from_secs(30);
const CLIENT_NAME: &str = "solverforge-studio";

/// One canonical session event (`method: "event"`).
#[derive(Debug, Clone, PartialEq)]
pub struct SessionEvent {
    pub kind: String,
    pub session_id: String,
    pub seq: Option<i64>,
    pub payload: Value,
}

impl SessionEvent {
    fn from_params(params: Value) -> Self {
        Self {
            kind: params["type"].as_str().unwrap_or_default().to_owned(),
            session_id: params["session_id"].as_str().unwrap_or_default().to_owned(),
            seq: params["seq"].as_i64(),
            payload: params.get("payload").cloned().unwrap_or(Value::Null),
        }
    }
}

pub struct Gateway {
    connection: Connection,
    pub endpoint: Endpoint,
    pub stale_owner: bool,
    /// `runtime.describe` as the owner answered it.
    pub describe: Value,
}

impl Gateway {
    /// Attach through the CLI, dial, describe and label the connection.
    pub fn connect(hermes: &Path) -> Result<Self, AgentError> {
        let attach = attach::attach(hermes)?;
        let endpoint = attach.endpoint.clone();
        let stale_owner = attach.stale_owner;
        let mut connection = Connection::open(attach)?;
        let describe = connection.call("runtime.describe", json!({}), CALL)?;
        if describe["instance_id"].as_str() != Some(endpoint.instance_id.as_str()) {
            return Err(AgentError::Protocol(
                "the gateway that answered is not the one discovery named".into(),
            ));
        }
        let mut gateway = Self {
            connection,
            endpoint,
            stale_owner,
            describe,
        };
        if gateway.has_capability("client-identity-v1") {
            // An older owner refuses the label; that refusal is harmless.
            let _ = gateway.connection.call(
                "client.capabilities",
                json!({"client": gateway.client_label(true)}),
                CALL,
            );
        }
        Ok(gateway)
    }

    pub fn has_capability(&self, name: &str) -> bool {
        self.describe["capabilities"]
            .as_array()
            .is_some_and(|caps| caps.iter().any(|c| c == name))
    }

    fn accepts_create_parameter(&self, name: &str) -> bool {
        self.describe["session_create"]["parameters"]
            .as_array()
            .is_some_and(|params| params.iter().any(|p| p == name))
    }

    fn client_label(&self, with_kind: bool) -> Value {
        let mut label = json!({"name": CLIENT_NAME, "version": env!("CARGO_PKG_VERSION")});
        if with_kind {
            label["kind"] = "desktop".into();
        }
        label
    }

    /// Create (or, for a repeated `request_id`, reuse) a GUI session.
    pub fn create_session(
        &mut self,
        request_id: &str,
        cwd: Option<&Path>,
    ) -> Result<Value, AgentError> {
        let mut params = json!({"request_id": request_id, "source": "gui"});
        if let Some(cwd) = cwd {
            params["cwd"] = cwd.to_string_lossy().into_owned().into();
        }
        if self.accepts_create_parameter("client") {
            params["client"] = self.client_label(self.has_capability("client-identity-v1"));
        }
        self.connection.call("session.create", params, CALL)
    }

    /// Attach this connection to a session and read its snapshot.
    pub fn resume(&mut self, session_id: &str) -> Result<Value, AgentError> {
        self.connection
            .call("session.resume", json!({"session_id": session_id}), CALL)
    }

    /// Durable admission of one prompt. The same `submission_id` is the same
    /// request: a retry after a lost reply cannot queue a second turn.
    pub fn submit(
        &mut self,
        session_id: &str,
        submission_id: &str,
        text: &str,
    ) -> Result<Value, AgentError> {
        self.connection.call(
            "prompt.submit",
            json!({"session_id": session_id, "submission_id": submission_id, "text": text}),
            CALL,
        )
    }

    /// Answer a pending approval (`once`, `session`, `always` or `deny`).
    pub fn respond_approval(
        &mut self,
        session_id: &str,
        prompt: &Value,
        choice: &str,
    ) -> Result<Value, AgentError> {
        self.connection.call(
            "approval.respond",
            json!({
                "session_id": session_id,
                "prompt_id": prompt["prompt_id"],
                "execution_generation": prompt["execution_generation"],
                "choice": choice,
            }),
            CALL,
        )
    }

    /// Stop the running turn. The owner names it by execution generation,
    /// read fresh, so a stop never lands on a later turn.
    pub fn interrupt(&mut self, session_id: &str) -> Result<Value, AgentError> {
        let snapshot = self.resume(session_id)?;
        self.connection.call(
            "session.interrupt",
            json!({
                "session_id": session_id,
                "execution_generation": snapshot["execution_generation"],
            }),
            CALL,
        )
    }

    /// Any other read or call the owner advertises.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, AgentError> {
        self.connection.call(method, params, CALL)
    }

    /// The next session event. Server requests are declined: Studio does not
    /// claim `server_requests`, so the owner should not send any.
    pub fn next_event(&mut self, timeout: Duration) -> Result<Option<SessionEvent>, AgentError> {
        loop {
            match self.connection.next_frame(timeout)? {
                Some(Frame::Event(params)) => return Ok(Some(SessionEvent::from_params(params))),
                Some(Frame::Request { id, .. }) => {
                    self.connection.reply(id, json!({"declined": true}))?;
                }
                None => return Ok(None),
            }
        }
    }

    pub fn close(self) {
        self.connection.close();
    }
}
