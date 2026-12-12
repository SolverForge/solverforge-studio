//! The WebSocket ticket is the connection's only credential. It is never
//! printed: Debug and Display redact it, and it is consumed by one dial.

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
