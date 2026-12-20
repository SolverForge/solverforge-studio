//! Gateway-owned sign-in. Native password login exchanges a one-time code;
//! browser session cookies are never used as bearer credentials.
use crate::{AgentError, Credential, GatewayAddress};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::time::Duration;

#[derive(Debug, PartialEq, Eq)]
pub enum Provider {
    SessionToken,
    Password(String),
    Unsupported(String),
}

fn http() -> ureq::Agent {
    ureq::Agent::config_builder()
        .max_redirects(0)
        .proxy(None)
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into()
}

fn transport(error: ureq::Error) -> AgentError {
    match error {
        ureq::Error::StatusCode(401 | 403) => AgentError::SignIn,
        ureq::Error::StatusCode(code) => {
            AgentError::Transport(format!("Gateway returned HTTP {code}"))
        }
        ureq::Error::Timeout(_) => AgentError::Timeout("gateway sign-in".into()),
        ureq::Error::Io(e) => AgentError::Transport(e.kind().to_string()),
        _ => AgentError::Transport(
            "Gateway request failed; check the address and TLS certificate".into(),
        ),
    }
}

fn invalid() -> AgentError {
    AgentError::Protocol("Invalid gateway sign-in response".into())
}
fn response(mut reply: ureq::http::Response<ureq::Body>) -> Result<Value, AgentError> {
    if !reply.status().is_success() {
        return Err(invalid());
    }
    let body = reply
        .body_mut()
        .with_config()
        .limit(256 * 1024)
        .read_to_vec()
        .map_err(transport)?;
    serde_json::from_slice(&body).map_err(|_| invalid())
}

impl GatewayAddress {
    pub fn providers(&self) -> Result<Vec<Provider>, AgentError> {
        let agent = http();
        let origin = self.origin();
        let status = response(
            agent
                .get(format!("{origin}/api/status"))
                .call()
                .map_err(transport)?,
        )?;
        let names = status["auth_providers"].as_array().ok_or_else(invalid)?;
        let interactive = if names.iter().any(|name| name != "session-token") {
            response(
                agent
                    .get(format!("{origin}/api/auth/providers"))
                    .call()
                    .map_err(transport)?,
            )?
        } else {
            Value::Null
        };
        names
            .iter()
            .map(|name| {
                let name = name.as_str().ok_or_else(invalid)?;
                if name == "session-token" {
                    return Ok(Provider::SessionToken);
                }
                if interactive["providers"].as_array().is_some_and(|p| {
                    p.iter()
                        .any(|item| item["name"] == name && item["supports_password"] == true)
                }) {
                    Ok(Provider::Password(name.into()))
                } else {
                    Ok(Provider::Unsupported(name.into()))
                }
            })
            .collect()
    }

    pub fn password_login(
        &self,
        provider: &str,
        username: &str,
        password: &str,
    ) -> Result<Credential, AgentError> {
        if !self
            .providers()?
            .contains(&Provider::Password(provider.into()))
        {
            return Err(AgentError::Unavailable(
                "Sign in with this provider is not supported yet".into(),
            ));
        }
        let agent = http();
        let origin = self.origin();
        let random = || URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>());
        let verifier = random();
        let state = random();
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        // Hermes returns the callback as JSON. Validate it in memory, never dial it.
        const CALLBACK: &str = "http://127.0.0.1/callback";
        let start = agent
            .get(format!("{origin}/auth/native/authorize"))
            .query("provider", provider)
            .query("code_challenge_method", "S256")
            .query("code_challenge", &challenge)
            .query("state", &state)
            .query("redirect_uri", CALLBACK)
            .call()
            .map_err(transport)?;
        if start.status() != 302
            || start
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                != Some("/login")
        {
            return Err(invalid());
        }
        let cookies = start
            .headers()
            .get_all("set-cookie")
            .iter()
            .filter_map(|v| v.to_str().ok()?.split(';').next())
            .collect::<Vec<_>>()
            .join("; ");
        if cookies.is_empty() {
            return Err(invalid());
        }
        let login = response(
            agent
                .post(format!("{origin}/auth/password-login"))
                .header("Origin", &origin)
                .header("Cookie", cookies)
                .header("Content-Type", "application/json")
                .send(
                    json!({"provider":provider,"username":username,"password":password})
                        .to_string(),
                )
                .map_err(transport)?,
        )?;
        let code = login["next"]
            .as_str()
            .and_then(|url| url.strip_prefix(CALLBACK))
            .and_then(|q| q.strip_prefix("?code="))
            .and_then(|q| q.strip_suffix(&format!("&state={state}")))
            .filter(|s| {
                !s.is_empty()
                    && s.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            })
            .ok_or_else(invalid)?;
        let bearer = response(
            agent
                .post(format!("{origin}/auth/native/token"))
                .header("Content-Type", "application/json")
                .send(json!({"code":code,"code_verifier":verifier}).to_string())
                .map_err(transport)?,
        )?;
        Credential::new(bearer["access_token"].as_str().ok_or_else(invalid)?.into())
    }
}
