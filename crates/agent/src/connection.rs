//! One authenticated WebSocket to the gateway, speaking JSON-RPC 2.0 frames
//! (`hermes-gateway-v1`). Local tickets stay on loopback. The server
//! must select the protocol we asked for.

use crate::{AgentError, Attach};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};
use tungstenite::client::IntoClientRequest;
use tungstenite::http::HeaderValue;
use tungstenite::protocol::WebSocket;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, client_tls};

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
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
    next_id: u64,
    pending: VecDeque<Frame>,
}

/// A credential-free origin. Both REST and WebSocket requests must go to
/// this exact authority, including any explicit port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewayAddress {
    authority: String,
    secure: bool,
}

impl GatewayAddress {
    pub fn parse(address: &str) -> Result<Self, AgentError> {
        let invalid = || {
            AgentError::Endpoint(
                "Enter a gateway address without credentials, query or fragment".into(),
            )
        };
        let address = address.trim();
        if address.contains(['@', '?', '#', '\\']) || address.chars().any(char::is_control) {
            return Err(invalid());
        }
        let uri = address
            .parse::<tungstenite::http::Uri>()
            .map_err(|_| invalid())?;
        let secure = match uri.scheme_str() {
            Some("https" | "wss") => true,
            Some("http" | "ws") => false,
            _ => return Err(invalid()),
        };
        if !matches!(uri.path(), "" | "/" | "/api/ws") {
            return Err(invalid());
        }
        let authority = uri.authority().ok_or_else(invalid)?;
        let host = authority.host();
        let suffix = &authority.as_str()[host.len()..];
        if host.is_empty() || (!suffix.is_empty() && !matches!(authority.port_u16(), Some(1..))) {
            return Err(invalid());
        }
        Ok(Self {
            authority: authority.as_str().to_ascii_lowercase(),
            secure,
        })
    }

    pub fn origin(&self) -> String {
        let scheme = if self.secure { "https" } else { "http" };
        format!("{scheme}://{}", self.authority)
    }

    pub fn websocket(&self) -> String {
        let scheme = if self.secure { "wss" } else { "ws" };
        format!("{scheme}://{}/api/ws", self.authority)
    }
}

/// Automatic discovery may spend a single-use ticket only on loopback.
pub(crate) fn loopback_authority(url: &str) -> Result<String, AgentError> {
    let address = GatewayAddress::parse(url)?;
    let authority = address
        .authority
        .parse::<tungstenite::http::uri::Authority>()
        .map_err(|_| AgentError::Endpoint("invalid local gateway".into()))?;
    if url.starts_with("ws://")
        && authority.port_u16().is_some()
        && matches!(authority.host(), "127.0.0.1" | "[::1]" | "localhost")
    {
        Ok(address.authority)
    } else {
        Err(AgentError::Endpoint(
            "expected a loopback WebSocket with a port".into(),
        ))
    }
}

impl Connection {
    /// Connect only to the selected authority. Never follow an upgrade redirect.
    pub fn connect_remote(
        address: &GatewayAddress,
        credential: &crate::secret::Credential,
    ) -> Result<Self, AgentError> {
        let url = address.websocket();
        let uri = url
            .parse::<tungstenite::http::Uri>()
            .map_err(|_| AgentError::Endpoint("Invalid gateway address".into()))?;
        let host = uri.host().unwrap_or_default().trim_matches(['[', ']']);
        let port = uri
            .port_u16()
            .unwrap_or(if address.secure { 443 } else { 80 });
        let timeout = Duration::from_secs(10);
        let deadline = Instant::now() + timeout;
        let transport = |e: std::io::Error| AgentError::Transport(e.to_string());
        let mut last = AgentError::Transport("No gateway address resolved".into());
        for peer in (host, port).to_socket_addrs().map_err(transport)? {
            let stream = match TcpStream::connect_timeout(
                &peer,
                deadline.saturating_duration_since(Instant::now()),
            ) {
                Ok(s) => s,
                Err(e) => {
                    last = transport(e);
                    continue;
                }
            };
            stream.set_read_timeout(Some(timeout)).map_err(transport)?;
            stream.set_write_timeout(Some(timeout)).map_err(transport)?;
            stream.set_nodelay(true).map_err(transport)?;
            // Hermes selects a subprotocol only for ticket-based admission.
            let request = format!("{url}?token={}", credential.query_value())
                .into_client_request()
                .map_err(|_| AgentError::Endpoint("Invalid gateway request".into()))?;
            return Self::upgrade(request, stream, None);
        }
        Err(last)
    }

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
        Self::upgrade(request, stream, Some(&attach.protocol))
    }

    fn upgrade(
        request: tungstenite::http::Request<()>,
        stream: TcpStream,
        protocol: Option<&str>,
    ) -> Result<Self, AgentError> {
        let (socket, response) = client_tls(request, stream).map_err(|e| match e {
            tungstenite::HandshakeError::Failure(tungstenite::Error::Http(response))
                if matches!(response.status().as_u16(), 401 | 403) =>
            {
                AgentError::SignIn
            }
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
        if selected != protocol {
            return Err(AgentError::Endpoint(
                "Gateway did not select the requested protocol".into(),
            ));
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
        match self.socket.get_ref() {
            MaybeTlsStream::Plain(tcp) => tcp,
            MaybeTlsStream::Rustls(tls) => &tls.sock,
            _ => {
                return Err(AgentError::Transport(
                    "Unsupported gateway transport".into(),
                ));
            }
        }
        .set_read_timeout(Some(timeout.max(Duration::from_millis(1))))
        .map_err(|e| AgentError::Transport(e.to_string()))?;
        match self.socket.read() {
            Ok(Message::Text(text)) => serde_json::from_str(text.as_str())
                .map(Some)
                .map_err(|e| AgentError::Protocol(e.to_string())),
            Ok(Message::Close(Some(frame))) if matches!(u16::from(frame.code), 4401 | 4403) => {
                Err(AgentError::SignIn)
            }
            Ok(Message::Close(_)) => Err(AgentError::Transport(
                "gateway closed the connection".into(),
            )),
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
    fn remote_addresses_keep_their_authority_and_transport() {
        for (input, origin, ws) in [
            (
                "http://10.0.0.2:9119",
                "http://10.0.0.2:9119",
                "ws://10.0.0.2:9119/api/ws",
            ),
            (
                "ws://[::1]:9119/api/ws",
                "http://[::1]:9119",
                "ws://[::1]:9119/api/ws",
            ),
            (
                "https://Example.org/",
                "https://example.org",
                "wss://example.org/api/ws",
            ),
            (
                "wss://example.org:8443",
                "https://example.org:8443",
                "wss://example.org:8443/api/ws",
            ),
        ] {
            let endpoint = GatewayAddress::parse(input).unwrap();
            assert_eq!(endpoint.origin(), origin);
            assert_eq!(endpoint.websocket(), ws);
        }
    }

    #[test]
    fn invalid_addresses_never_echo_secrets() {
        for input in [
            "https://user:private@example.org",
            "ws://host?token=private",
            "https://host/#private",
            "http://host/private",
            "http://host:99999",
            "http://host:0",
            "file:///private",
            "alias",
        ] {
            let error = GatewayAddress::parse(input).unwrap_err();
            assert!(!error.to_string().contains("private"));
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
