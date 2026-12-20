//! Local single-use tickets and remote credentials never print their values.

pub struct Credential(String);

impl Credential {
    pub fn new(value: String) -> Result<Self, crate::AgentError> {
        if value.trim().is_empty() || value.chars().any(char::is_control) {
            return Err(crate::AgentError::SignIn);
        }
        Ok(Self(value))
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
