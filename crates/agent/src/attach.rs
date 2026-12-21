//! Discovery through the public `hermes gateway attach --json` contract
//! (gateway-internals.md "hermes gateway attach"). The command starts or
//! finds the owner for the active agent and mints one single-use ticket.

use crate::{AgentError, Ticket};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The owner's identity as discovery reports it.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Endpoint {
    pub profile_id: String,
    pub instance_id: String,
    #[serde(default)]
    pub runtime_protocol: Option<i64>,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub code_sha: Option<String>,
}

/// One attach verdict with its single-use ticket.
#[derive(Debug)]
pub struct Attach {
    pub url: String,
    pub protocol: String,
    pub endpoint: Endpoint,
    /// True when the gateway outlived `hermes update` (client and owner code differ).
    pub stale_owner: bool,
    pub ticket: Ticket,
}

#[derive(Deserialize)]
struct Reply {
    state: String,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    protocol: Option<String>,
    #[serde(default)]
    ticket: Option<String>,
    #[serde(default)]
    endpoint: Option<Endpoint>,
    #[serde(default)]
    client_code_sha: Option<String>,
}

/// The `hermes` executable: an explicit path, else the first on PATH, else
/// the per-user install location.
pub fn locate_hermes(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = explicit {
        return path.is_file().then(|| path.to_path_buf());
    }
    let name = if cfg!(windows) {
        "hermes.exe"
    } else {
        "hermes"
    };
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
        .or_else(|| {
            let home = std::env::var_os("HOME")?;
            let local = PathBuf::from(home).join(".local/bin").join(name);
            local.is_file().then_some(local)
        })
}

/// Run `hermes gateway attach --start --json` and parse its single line.
/// The ticket goes from the child's stdout straight into a `Ticket`.
pub fn attach(hermes: &Path) -> Result<Attach, AgentError> {
    discover(Command::new(hermes), true)
}

/// Request a ticket from an existing owner without starting another gateway.
pub fn attach_running(hermes: Command) -> Result<Attach, AgentError> {
    discover(hermes, false)
}

/// Compare an address-authenticated connection with the already running local
/// owner. Never start, recover or dial a different gateway for this check.
pub fn matches_running_owner(hermes: Command, endpoint: &Endpoint) -> bool {
    attach_running(hermes).is_ok_and(|local| {
        !endpoint.instance_id.is_empty()
            && local.endpoint.instance_id == endpoint.instance_id
            && local.endpoint.profile_id == endpoint.profile_id
    })
}

fn discover(mut hermes: Command, start: bool) -> Result<Attach, AgentError> {
    hermes.args(["gateway", "attach"]);
    if start {
        hermes.arg("--start");
    }
    let output = hermes
        .arg("--json")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|e| {
            AgentError::Unavailable(format!(
                "cannot run {}: {e}",
                hermes.get_program().to_string_lossy()
            ))
        })?;
    let line = String::from_utf8(output.stdout)
        .map_err(|_| AgentError::Unavailable("attach printed non-UTF-8 output".into()))?;
    parse(line.trim())
}

pub(crate) fn parse(line: &str) -> Result<Attach, AgentError> {
    let reply: Reply = serde_json::from_str(line)
        .map_err(|_| AgentError::Unavailable("attach printed no JSON verdict".into()))?;
    let (Some(url), Some(protocol), Some(ticket), Some(endpoint)) =
        (reply.url, reply.protocol, reply.ticket, reply.endpoint)
    else {
        return Err(AgentError::Refused {
            message: reply
                .message
                .unwrap_or_else(|| format!("gateway {}", reply.state)),
            state: reply.state,
        });
    };
    // Local discovery cannot claim an address-qualified remote identity.
    if endpoint.profile_id.is_empty() || endpoint.profile_id.contains("://") {
        return Err(AgentError::Endpoint(
            "Invalid gateway profile identity".into(),
        ));
    }
    let stale_owner = match (&reply.client_code_sha, &endpoint.code_sha) {
        (Some(client), Some(owner)) => client != owner,
        _ => false,
    };
    Ok(Attach {
        url,
        protocol,
        endpoint,
        stale_owner,
        ticket: Ticket::new(ticket),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ready_verdict_carries_endpoint_and_ticket() {
        let attach = parse(r#"{"state":"ready","url":"ws://127.0.0.1:9119/api/ws","protocol":"hermes-gateway-v1","protocols":["hermes-gateway-v1","hermes-gateway-ticket.abc"],"ticket":"abc","endpoint":{"profile_id":"/h","instance_id":"i1","runtime_protocol":1,"capabilities":["x"],"code_sha":"a"},"client_code_sha":"b"}"#).unwrap();
        assert_eq!(attach.url, "ws://127.0.0.1:9119/api/ws");
        assert_eq!(attach.endpoint.instance_id, "i1");
        assert!(attach.stale_owner);
        assert!(!format!("{attach:?}").contains("abc\""));
    }

    #[test]
    fn an_attach_reply_cannot_select_a_remote_destination() {
        let verdict = crate::fake::attach_verdict(1234, "same");
        let mut reply: serde_json::Value = serde_json::from_str(&verdict).unwrap();
        reply["endpoint"]["profile_id"] = serde_json::json!("https://other/profile");
        assert!(matches!(
            parse(&reply.to_string()),
            Err(AgentError::Endpoint(_))
        ));
    }

    #[test]
    fn a_refusal_keeps_the_gateway_message() {
        let err =
            parse(r#"{"state":"absent","reason_code":null,"message":"gateway absent: not ready"}"#)
                .unwrap_err();
        assert_eq!(err.code(), "gateway_refused");
        assert!(err.to_string().contains("gateway absent: not ready"));
    }

    #[test]
    fn non_json_output_is_unavailable() {
        assert_eq!(parse("Traceback").unwrap_err().code(), "hermes_unavailable");
    }
}
