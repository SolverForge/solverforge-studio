//! studio-agent: discovery of and transport to a Hermes gateway. Studio is a
//! client of the gateway's sessions; it runs no LLM loop of its own (PLAN §3).

pub mod attach;
pub mod auth;
pub mod connection;
pub mod error;
pub mod fake;
pub mod gateway;
pub mod modeling;
pub mod pi;
pub mod protocol;
pub mod secret;

pub use attach::{Attach, Endpoint};
pub use connection::{Connection, Frame, GatewayAddress};
pub use error::AgentError;
pub use gateway::{Gateway, SessionEvent};
pub use protocol::{Admission, Fences, undelivered_correction};
pub use secret::{Credential, SignIn, Ticket};
