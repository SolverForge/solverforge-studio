//! Local single-use tickets and remote credentials never print their values.

use crate::{AgentError, Gateway, GatewayAddress};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

pub struct Credential(Zeroizing<String>);

impl Credential {
    pub fn new(value: String) -> Result<Self, crate::AgentError> {
        if value.trim().is_empty() || value.chars().any(char::is_control) {
            return Err(crate::AgentError::SignIn);
        }
        Ok(Self(Zeroizing::new(value)))
    }

    pub(crate) fn query_value(&self) -> impl std::fmt::Display + '_ {
        percent_encoding::utf8_percent_encode(&self.0, percent_encoding::NON_ALPHANUMERIC)
    }
}

impl std::fmt::Debug for Credential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Credential(<redacted>)")
    }
}

/// A verified remote sign-in. Keep this in the desktop process, never in the
/// service or a project. Reconnecting cannot change the address or profile.
pub struct SignIn {
    address: GatewayAddress,
    profile: String,
    token: Credential,
}

impl SignIn {
    pub fn verify(
        address: GatewayAddress,
        token: Credential,
    ) -> Result<(Self, Gateway), AgentError> {
        let gateway = Gateway::connect_remote(&address, &token)?;
        let profile = gateway.endpoint.profile_id.clone();
        Ok((
            Self {
                address,
                profile,
                token,
            },
            gateway,
        ))
    }

    pub fn reconnect(&self) -> Result<Gateway, AgentError> {
        let gateway = Gateway::connect_remote(&self.address, &self.token)?;
        if gateway.endpoint.profile_id != self.profile {
            return Err(AgentError::Endpoint(
                "Gateway profile changed. Sign in again.".into(),
            ));
        }
        Ok(gateway)
    }

    pub fn profile(&self) -> &str {
        &self.profile
    }

    pub fn address(&self) -> &GatewayAddress {
        &self.address
    }

    /// Only call after the user selects Remember me. The password used for
    /// the native exchange is not part of this type.
    pub fn remember(&self) -> Result<(), AgentError> {
        let entry = entry(&self.address, &self.profile)?;
        entry.set_password(&self.token.0).map_err(storage_error)?;
        let saved = Zeroizing::new(entry.get_password().map_err(storage_error)?);
        if saved != self.token.0 {
            return Err(AgentError::Unavailable(
                "Could not verify the saved gateway token".into(),
            ));
        }
        Ok(())
    }

    pub fn restore(
        address: GatewayAddress,
        profile: String,
    ) -> Result<(Self, Gateway), AgentError> {
        let token = Credential::new(
            entry(&address, &profile)?
                .get_password()
                .map_err(storage_error)?,
        )?;
        let login = Self {
            address,
            profile,
            token,
        };
        let gateway = login.reconnect()?;
        Ok((login, gateway))
    }

    pub fn forget(address: &GatewayAddress, profile: &str) -> Result<(), AgentError> {
        match entry(address, profile)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(storage_error(error)),
        }
    }
}

fn entry(address: &GatewayAddress, profile: &str) -> Result<keyring::Entry, AgentError> {
    // Keep profile paths out of the system wallet's visible item labels.
    let account = format!(
        "{:x}",
        Sha256::digest(format!("{}\0{profile}", address.origin()))
    );
    keyring::Entry::new("ai.solverforge.studio.hermes", &account).map_err(storage_error)
}

fn storage_error(error: keyring::Error) -> AgentError {
    match error {
        keyring::Error::NoEntry => AgentError::SignIn,
        _ => AgentError::Unavailable(
            "Unlock the system credential store or sign in without Remember me".into(),
        ),
    }
}

pub struct Ticket(String);

impl Ticket {
    pub fn new(value: String) -> Self {
        Self(value)
    }

    /// Consume the ticket into the subprotocol that carries it.
    pub(crate) fn into_subprotocol(self, prefix: &str) -> String {
        format!("{prefix}{}", self.0)
    }
}

impl std::fmt::Debug for Ticket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ticket(<redacted>)")
    }
}

#[cfg(test)]
mod tests {
    use super::Ticket;

    #[test]
    fn debug_never_shows_the_ticket() {
        let ticket = Ticket::new("s3cret-ticket".into());
        assert!(!format!("{ticket:?}").contains("s3cret"));
        assert_eq!(ticket.into_subprotocol("p."), "p.s3cret-ticket");
    }
}
