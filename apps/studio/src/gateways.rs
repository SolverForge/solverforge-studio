//! Desktop-only authentication. Settings contain identity and opt-in metadata only.
use crate::settings;
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};
use studio_agent::{AgentError, Credential, Gateway, GatewayAddress, SignIn, auth::Provider};

static CURRENT: Mutex<Option<Arc<SignIn>>> = Mutex::new(None);
pub const LEGACY: &str = "This project used an SSH connection, which Studio no longer supports. Enter the gateway's address.";

pub fn selected(settings: &Value) -> &str {
    match &settings["gateway_host"] {
        Value::Null | Value::Bool(false) => "",
        value => value["address"]
            .as_str()
            .filter(|s| GatewayAddress::parse(s).is_ok())
            .unwrap_or("legacy"),
    }
}

fn local() -> Result<Gateway, AgentError> {
    let hermes = studio_agent::attach::locate_hermes(None)
        .ok_or_else(|| AgentError::Unavailable("hermes is not installed for this user".into()))?;
    Gateway::connect(&hermes)
}

pub fn connect(data: &Path, origin: &str) -> Result<Gateway, AgentError> {
    let prefs = settings::read(data);
    let selected = selected(&prefs);
    if selected == "legacy" || origin == "legacy" {
        return Err(AgentError::Endpoint(LEGACY.into()));
    }
    if selected != origin {
        return Err(AgentError::Endpoint(format!(
            "Offline: select {} in Connections",
            if origin.is_empty() {
                "this computer"
            } else {
                origin
            }
        )));
    }
    if origin.is_empty() {
        return local();
    }
    let address = GatewayAddress::parse(origin)?;
    let saved = &prefs["gateway_host"];
    let profile = saved["profile"].as_str().ok_or(AgentError::SignIn)?;
    let current = CURRENT.lock().unwrap().clone();
    if let Some(login) = current.filter(|l| l.address() == &address && l.profile() == profile) {
        return login.reconnect();
    }
    if saved["remember"] != true {
        return Err(AgentError::SignIn);
    }
    let (login, gateway) = SignIn::restore(address, profile.to_owned())?;
    CURRENT
        .lock()
        .unwrap()
        .get_or_insert_with(|| Arc::new(login));
    Ok(gateway)
}

pub fn discover(origin: &str) -> Result<Value, AgentError> {
    let address = GatewayAddress::parse(origin)?;
    let mut methods = Vec::new();
    for provider in address.providers()? {
        match provider {
            Provider::Password(name) => methods.push(json!({"name":name,"password":true})),
            Provider::SessionToken => {
                methods.push(json!({"name":"session-token","password":false}))
            }
            Provider::Unsupported(_) => (),
        }
    }
    if methods.is_empty() {
        return Err(AgentError::Unavailable(
            "Sign in with this provider is not supported yet".into(),
        ));
    }
    Ok(json!({"address":address.origin(),"methods":methods}))
}

pub fn forget(mut saved: Value) -> Result<Value, AgentError> {
    if saved["remember"] != true {
        return Err(AgentError::SignIn);
    }
    let address = GatewayAddress::parse(saved["address"].as_str().ok_or(AgentError::SignIn)?)?;
    let profile = saved["profile"].as_str().ok_or(AgentError::SignIn)?;
    SignIn::forget(&address, profile)?;
    saved["remember"] = json!(false);
    Ok(saved)
}
pub fn authenticate(
    saved: Value,
    origin: &str,
    method: &str,
    user: &str,
    secret: String,
    remember: bool,
) -> Result<(Value, String), AgentError> {
    let (login, gateway) = if origin.is_empty() {
        (None, local()?)
    } else {
        let address = GatewayAddress::parse(origin)?;
        let token = if method == "session-token" {
            Credential::new(secret)?
        } else {
            address.password_login(method, user, &secret)?
        };
        let (login, gateway) = SignIn::verify(address, token)?;
        (Some(login), gateway)
    };
    let metadata = if let Some(login) = &login {
        if remember {
            login.remember()?;
        } else if saved["remember"] == true
            && saved["address"] == login.address().origin()
            && saved["profile"] == login.profile()
        {
            forget(saved)?;
        }
        json!({"address":login.address().origin(),"profile":login.profile(),"remember":remember})
    } else {
        Value::Bool(false)
    };
    let version = gateway.describe["version"]
        .as_str()
        .or(gateway.endpoint.code_sha.as_deref())
        .unwrap_or("version unavailable");
    let detail = format!("Connected · {} · {version}", gateway.endpoint.profile_id);
    *CURRENT.lock().unwrap() = login.map(Arc::new);
    Ok((metadata, detail))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_ssh_project_asks_for_an_address() {
        assert_eq!(selected(&json!({"gateway_host":"old-alias"})), "legacy");
    }
    #[test]
    fn saved_address_never_falls_back_to_local() {
        let dir = std::env::temp_dir().join(format!("studio-gateway-{}", std::process::id()));
        settings::write(
            &dir,
            "gateway_host",
            json!({"address":"https://one.test","profile":"p","remember":false}),
        )
        .unwrap();
        for origin in ["", "https://two.test"] {
            assert!(matches!(
                connect(&dir, origin),
                Err(AgentError::Endpoint(_))
            ));
        }
        assert!(matches!(
            connect(&dir, "https://one.test"),
            Err(AgentError::SignIn)
        ));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
