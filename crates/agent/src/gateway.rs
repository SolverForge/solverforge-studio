//! The session operations Studio uses, over one connection. Sessions,
//! models, skills and approvals belong to the gateway; Studio only asks.

use crate::{AgentError, Connection, Endpoint, Frame, attach};
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;

const CALL: Duration = Duration::from_secs(30);
const CLIENT_NAME: &str = "solverforge-studio";

/// One canonical session event (`method: "event"`). The owner spreads the
/// claimed execution's stamp beside `type`/`payload`, never inside it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SessionEvent {
    pub kind: String,
    pub session_id: String,
    pub seq: Option<i64>,
    /// `authority_epoch`: an opaque owner identity, never ordered.
    pub epoch: Value,
    pub generation: Option<i64>,
    pub admission_id: Option<String>,
    pub payload: Value,
}

impl SessionEvent {
    fn from_params(params: Value) -> Self {
        Self {
            kind: params["type"].as_str().unwrap_or_default().to_owned(),
            session_id: params["session_id"].as_str().unwrap_or_default().to_owned(),
            seq: params["seq"].as_i64(),
            epoch: params
                .get("authority_epoch")
                .cloned()
                .unwrap_or(Value::Null),
            generation: params["execution_generation"].as_i64(),
            admission_id: params["admission_id"].as_str().map(str::to_owned),
            payload: params.get("payload").cloned().unwrap_or(Value::Null),
        }
    }
}

pub struct Gateway {
    connection: Connection,
    _tunnel: Option<crate::ssh::Tunnel>,
    pub endpoint: Endpoint,
    pub stale_owner: bool,
    /// `runtime.describe` as the owner answered it.
    pub describe: Value,
}

impl Gateway {
    /// Attach through the CLI, dial, describe and label the connection.
    pub fn connect(hermes: &Path) -> Result<Self, AgentError> {
        Self::open_direct(attach::attach(hermes)?)
    }

    /// Dial, describe and label from an already-built attach verdict — how
    /// tests and the scripted fake gateway skip discovery.
    pub fn open_direct(attach: attach::Attach) -> Result<Self, AgentError> {
        Self::open(attach, None)
    }

    pub(crate) fn open_forwarded(
        attach: attach::Attach,
        stream: std::net::TcpStream,
        tunnel: crate::ssh::Tunnel,
    ) -> Result<Self, AgentError> {
        Self::open(attach, Some((stream, tunnel)))
    }

    fn open(
        attach: attach::Attach,
        forward: Option<(std::net::TcpStream, crate::ssh::Tunnel)>,
    ) -> Result<Self, AgentError> {
        let endpoint = attach.endpoint.clone();
        let stale_owner = attach.stale_owner;
        let (mut connection, tunnel) = match forward {
            None => (Connection::open(attach)?, None),
            Some((stream, tunnel)) => (Connection::open_stream(attach, stream)?, Some(tunnel)),
        };
        let describe = connection.call("runtime.describe", json!({}), CALL)?;
        if describe["instance_id"].as_str() != Some(endpoint.instance_id.as_str()) {
            return Err(AgentError::Protocol(
                "the gateway that answered is not the one discovery named".into(),
            ));
        }
        Self::identified(connection, endpoint, stale_owner, describe, tunnel)
    }

    pub fn connect_remote(
        address: &crate::GatewayAddress,
        credential: &crate::Credential,
    ) -> Result<Self, AgentError> {
        let mut connection = Connection::connect_remote(address, credential)?;
        let describe = connection.call("runtime.describe", json!({}), CALL)?;
        let endpoint: Endpoint = serde_json::from_value(describe.clone())
            .map_err(|_| AgentError::Protocol("Gateway did not describe its identity".into()))?;
        if endpoint.instance_id.is_empty() || endpoint.profile_id.is_empty() {
            return Err(AgentError::Protocol("Missing gateway identity".into()));
        }
        Self::identified(connection, endpoint, false, describe, None)
    }

    fn identified(
        connection: Connection,
        endpoint: Endpoint,
        stale_owner: bool,
        describe: Value,
        tunnel: Option<crate::ssh::Tunnel>,
    ) -> Result<Self, AgentError> {
        let mut gateway = Self {
            connection,
            _tunnel: tunnel,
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
        self.call("session.resume", json!({"session_id": session_id}))
    }

    /// Upload only selected bytes. The authority chooses the path and sniffs the type.
    pub fn stage_image(&mut self, sid: &str, bytes: &[u8]) -> Result<(String, String), AgentError> {
        use base64::prelude::*;
        let staged = self.call(
            "image.attach_bytes",
            json!({"session_id":sid,"content_base64":BASE64_STANDARD.encode(bytes)}),
        )?;
        match (staged["path"].as_str(), staged["mime"].as_str()) {
            (
                Some(path),
                Some(mime @ ("image/png" | "image/jpeg" | "image/webp" | "image/gif")),
            ) if !path.is_empty() => Ok((path.to_owned(), mime.to_owned())),
            _ => Err(AgentError::Protocol("Invalid image staging receipt".into())),
        }
    }

    /// Durable admission of one prompt. The same `submission_id` is the same
    /// request: a retry after a lost reply cannot queue a second turn.
    /// Attachments are gateway staging receipts, never workstation paths.
    pub fn submit(
        &mut self,
        session_id: &str,
        submission_id: &str,
        text: &str,
        attachments: &[(String, String)],
    ) -> Result<Value, AgentError> {
        let mut params =
            json!({"session_id": session_id, "submission_id": submission_id, "text": text});
        if !attachments.is_empty() {
            params["attachments"] = json!(
                attachments
                    .iter()
                    .map(|(path, mime)| json!({"path": path, "mime": mime}))
                    .collect::<Vec<_>>()
            );
        }
        self.connection.call("prompt.submit", params, CALL)
    }

    /// Only a matching resolution receipt confirms that this viewer answered.
    pub fn respond(
        &mut self,
        fences: &crate::Fences,
        sid: &str,
        displayed: &Value,
        response: &str,
    ) -> Result<(), AgentError> {
        if !fences.still_open(displayed) {
            return Err(AgentError::Protocol(
                "The displayed request changed or expired.".into(),
            ));
        }
        let (method, field) = match displayed["kind"].as_str() {
            Some("approval")
                if matches!(response, "once" | "deny")
                    && displayed["choices"]
                        .as_array()
                        .is_some_and(|options| options.iter().any(|option| option == response)) =>
            {
                ("approval.respond", "choice")
            }
            Some("clarify") => ("clarify.respond", "answer"),
            _ => {
                return Err(AgentError::Protocol(
                    "Response not offered by the gateway.".into(),
                ));
            }
        };
        let id = displayed["prompt_id"].as_str().unwrap_or_default();
        let receipt = self.call(method, fences.answer(sid, id, field, json!(response))?)?;
        match (receipt["prompt_id"] == id, receipt["status"].as_str()) {
            (true, Some("resolved")) => Ok(()),
            (true, Some("already_resolved")) => Err(AgentError::Protocol(
                "The request was already resolved.".into(),
            )),
            _ => Err(AgentError::Protocol(
                "The gateway did not confirm this response.".into(),
            )),
        }
    }

    /// The session routes this profile-wide setting to its owning gateway.
    pub fn change_approvals(
        &mut self,
        sid: &str,
        expected: &str,
        mode: &str,
    ) -> Result<(), AgentError> {
        if !matches!(mode, "manual" | "smart" | "off") || sid.is_empty() {
            return Err(AgentError::Protocol(
                "Invalid approval mode or session.".into(),
            ));
        }
        let current = self.call("session.info", json!({"session_id":sid}))?;
        if current["approval_mode"] != expected {
            return Err(AgentError::Protocol(
                "Approval mode changed elsewhere. Reopen the selector.".into(),
            ));
        }
        if expected == mode {
            return Ok(());
        }
        let reply = self.call(
            "config.set",
            json!({"session_id":sid,"key":"approvals.mode","value":mode}),
        )?;
        let saved = self.call("session.info", json!({"session_id":sid}))?;
        if reply["key"] != "approvals.mode"
            || reply["value"] != mode
            || saved["approval_mode"] != mode
        {
            return Err(AgentError::Protocol(
                "Hermes did not confirm the approval mode.".into(),
            ));
        }
        Ok(())
    }

    /// Fetch configured models. `picker_usage` requests usage alone, never a catalog.
    pub fn model_catalog(&mut self, sid: &str) -> Result<Value, AgentError> {
        self.call("model.options", json!({"session_id":sid}))
    }

    /// Session edits are fenced at the last state visible to this client.
    pub fn mutate(
        &mut self,
        fences: &mut crate::Fences,
        sid: &str,
        operation: &str,
        payload: Value,
    ) -> Result<Value, AgentError> {
        let params = fences.mutation(sid, operation, payload, operation != "rename")?;
        let reply = self.call("session.mutate", params.clone());
        match &reply {
            Ok(receipt) => fences.applied(&params, receipt),
            Err(err) => fences.refused(&params, err),
        }
        reply
    }

    /// Any other read or call the owner advertises. Controls, answers and
    /// edits take their params from [`crate::Fences`].
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, AgentError> {
        if !matches!(method, "session.resume" | "session.info") {
            return self.connection.call(method, params, CALL);
        }
        let expected = params["session_id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or_else(|| AgentError::Protocol("Select a session first".into()))?
            .to_owned();
        let result = self.connection.call(method, params, CALL)?;
        // Hermes includes the identity on snapshots but may omit it on info.
        if (method == "session.resume" || result.get("session_id").is_some())
            && result["session_id"] != expected
        {
            return Err(AgentError::Protocol(format!(
                "{method} did not confirm the selected session"
            )));
        }
        Ok(result)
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
