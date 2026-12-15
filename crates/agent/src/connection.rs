//! One authenticated WebSocket to the gateway, speaking JSON-RPC 2.0 frames
//! (`hermes-gateway-v1`). Loopback only, no Origin header, and the server
//! must select the protocol we asked for.

use crate::{AgentError, Attach};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::net::TcpStream;
use std::time::{Duration, Instant};
use tungstenite::client::IntoClientRequest;
use tungstenite::http::HeaderValue;
use tungstenite::protocol::WebSocket;
use tungstenite::{Message, client};

const TICKET_PREFIX: &str = "hermes-gateway-ticket.";

/// A frame the gateway sent that is not the reply to our call.
#[derive(Debug, Clone, PartialEq)]
pub enum Frame {
    /// `{"method":"event","params":{type, session_id, payload, seq, ...}}`
    Event(Value),
    /// A server request that expects our reply.
    Request {
        id: Value,
        method: String,
        params: Value,
    },
}

pub struct Connection {
    socket: WebSocket<TcpStream>,
    next_id: u64,
    pending: VecDeque<Frame>,
}

/// `ws://` on a loopback host, nothing else (gateway-internals: dial from
/// loopback; a remote host is reached through an SSH forward to loopback).
pub(crate) fn loopback_authority(url: &str) -> Result<String, AgentError> {
    let rest = url
        .strip_prefix("ws://")
        .ok_or_else(|| AgentError::Endpoint("not a ws:// URL".into()))?;
    let authority = rest.split('/').next().unwrap_or_default();
    let host = if let Some(v6) = authority.strip_prefix('[') {
        v6.split(']').next().unwrap_or_default()
    } else {
        authority.rsplit_once(':').map_or(authority, |(h, _)| h)
    };
    if matches!(host, "127.0.0.1" | "::1" | "localhost") && authority.contains(':') {
        Ok(authority.to_owned())
    } else {
        Err(AgentError::Endpoint(format!(
            "{host} is not a loopback address"
        )))
    }
}

impl Connection {
    /// Dial with `[protocol, ticket-subprotocol]`; the ticket is spent here.
    pub fn open(attach: Attach) -> Result<Self, AgentError> {
        let authority = loopback_authority(&attach.url)?;
        let transport = |e: &dyn std::fmt::Display| AgentError::Transport(e.to_string());
        let stream = TcpStream::connect(&authority).map_err(|e| transport(&e))?;
        Self::open_stream(attach, stream)
    }

    pub(crate) fn open_stream(attach: Attach, stream: TcpStream) -> Result<Self, AgentError> {
        let transport = |e: &dyn std::fmt::Display| AgentError::Transport(e.to_string());
        stream.set_nodelay(true).map_err(|e| transport(&e))?;
        let mut request = attach
            .url
            .as_str()
            .into_client_request()
            .map_err(|e| transport(&e))?;
        let offered = format!(
            "{}, {}",
            attach.protocol,
            attach.ticket.into_subprotocol(TICKET_PREFIX)
        );
        request.headers_mut().insert(
            "Sec-WebSocket-Protocol",
            HeaderValue::from_str(&offered)
                .map_err(|_| AgentError::Endpoint("unprintable subprotocol".into()))?,
        );
        let (socket, response) = client(request, stream).map_err(|e| match e {
            tungstenite::HandshakeError::Failure(err) => {
                AgentError::Transport(handshake_reason(&err))
            }
            tungstenite::HandshakeError::Interrupted(_) => {
                AgentError::Transport("handshake interrupted".into())
            }
        })?;
        let selected = response
            .headers()
            .get("Sec-WebSocket-Protocol")
            .and_then(|v| v.to_str().ok());
        if selected != Some(attach.protocol.as_str()) {
            return Err(AgentError::Endpoint(format!(
                "server selected {:?}, expected {}",
                selected, attach.protocol
            )));
        }
        Ok(Self {
            socket,
            next_id: 1,
            pending: VecDeque::new(),
        })
    }

    /// Send one request and wait for its reply; frames that arrive meanwhile
    /// are kept for `next_frame` in order.
    pub fn call(
        &mut self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, AgentError> {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline
                .checked_duration_since(Instant::now())
                .ok_or_else(|| AgentError::Timeout(method.to_owned()))?;
            let Some(frame) = self.read(left)? else {
                continue;
            };
            if frame.get("id") == Some(&json!(id)) && frame.get("method").is_none() {
                if let Some(error) = frame.get("error") {
                    return Err(AgentError::Rpc {
                        method: method.to_owned(),
                        code: error["code"].as_i64().unwrap_or_default(),
                        message: error["message"].as_str().unwrap_or("refused").to_owned(),
                        data: error.get("data").cloned().unwrap_or(Value::Null),
                    });
                }
                return Ok(frame.get("result").cloned().unwrap_or(Value::Null));
            }
            if let Some(other) = classify(frame) {
                self.pending.push_back(other);
            }
        }
    }

    /// The next event or server request, waiting at most `timeout`.
    pub fn next_frame(&mut self, timeout: Duration) -> Result<Option<Frame>, AgentError> {
        if let Some(frame) = self.pending.pop_front() {
            return Ok(Some(frame));
        }
        let deadline = Instant::now() + timeout;
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            match self.read(left)? {
                Some(frame) => {
                    if let Some(frame) = classify(frame) {
                        return Ok(Some(frame));
                    }
                }
                None => return Ok(None),
            }
        }
        Ok(None)
    }

    /// Answer a server request.
    pub fn reply(&mut self, id: Value, result: Value) -> Result<(), AgentError> {
        self.send(&json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }

    pub fn close(mut self) {
        let _ = self.socket.close(None);
        let _ = self.socket.flush();
    }

    fn send(&mut self, frame: &Value) -> Result<(), AgentError> {
        self.socket
            .send(Message::text(frame.to_string()))
            .map_err(|e| AgentError::Transport(e.to_string()))
    }

    /// One text frame, or `None` when nothing arrived in `timeout`.
    fn read(&mut self, timeout: Duration) -> Result<Option<Value>, AgentError> {
        self.socket
            .get_ref()
            .set_read_timeout(Some(timeout.max(Duration::from_millis(1))))
            .map_err(|e| AgentError::Transport(e.to_string()))?;
        match self.socket.read() {
            Ok(Message::Text(text)) => serde_json::from_str(text.as_str())
                .map(Some)
                .map_err(|e| AgentError::Protocol(e.to_string())),
            Ok(Message::Close(frame)) => Err(AgentError::Transport(format!(
                "gateway closed the connection{}",
                frame.map(|f| format!(": {}", f.reason)).unwrap_or_default()
            ))),
            Ok(_) => Ok(None),
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                Ok(None)
            }
            Err(e) => Err(AgentError::Transport(e.to_string())),
        }
    }
}

fn classify(frame: Value) -> Option<Frame> {
    let method = frame.get("method")?.as_str()?.to_owned();
    let params = frame.get("params").cloned().unwrap_or(Value::Null);
    if method == "event" {
        return Some(Frame::Event(params));
    }
    let id = frame.get("id")?.clone();
    Some(Frame::Request { id, method, params })
}

/// The HTTP status of a refused upgrade, without echoing request headers
/// (they carry the ticket).
fn handshake_reason(err: &tungstenite::Error) -> String {
    match err {
        tungstenite::Error::Http(response) => {
            format!("upgrade refused: HTTP {}", response.status())
        }
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_loopback_websockets_are_dialed() {
        assert_eq!(
            loopback_authority("ws://127.0.0.1:9119/api/ws").unwrap(),
            "127.0.0.1:9119"
        );
        assert_eq!(
            loopback_authority("ws://[::1]:9119/api/ws").unwrap(),
            "[::1]:9119"
        );
        for bad in [
            "wss://127.0.0.1:1/api/ws",
            "ws://10.0.0.2:9119/api/ws",
            "ws://127.0.0.1.evil:1/x",
            "http://127.0.0.1:1/",
        ] {
            assert_eq!(
                loopback_authority(bad).unwrap_err().code(),
                "endpoint_rejected",
                "{bad}"
            );
        }
    }

    #[test]
    fn events_and_server_requests_are_told_apart() {
        let event =
            classify(json!({"jsonrpc":"2.0","method":"event","params":{"type":"message.delta"}}));
        assert_eq!(event, Some(Frame::Event(json!({"type":"message.delta"}))));
        let ask =
            classify(json!({"jsonrpc":"2.0","id":"q1","method":"clarify.request","params":{}}));
        assert!(matches!(ask, Some(Frame::Request { method, .. }) if method == "clarify.request"));
        assert_eq!(classify(json!({"jsonrpc":"2.0","id":3,"result":{}})), None);
    }
}
