//! Errors carry a stable code the UI can act on; messages never include a
//! ticket or the subprotocol list.

#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    /// `hermes` could not be run or printed no verdict.
    #[error("hermes unavailable: {0}")]
    Unavailable(String),
    /// The gateway answered with a non-attachable verdict.
    #[error("gateway {state}: {message}")]
    Refused { state: String, message: String },
    #[error("Sign in again")]
    SignIn,
    #[error("The project revision changed. Reopen the project and review it before sending.")]
    StaleRevision,
    #[error("The working folder differs from the saved project. Reopen the original folder.")]
    FolderMismatch,
    /// The gateway address or protocol was rejected.
    #[error("gateway endpoint rejected: {0}")]
    Endpoint(String),
    #[error("transport: {0}")]
    Transport(String),
    /// A JSON-RPC error reply.
    #[error("{method} refused: {message}")]
    Rpc {
        method: String,
        code: i64,
        message: String,
        /// The owner's typed refusal (`reason`, current fences), or null.
        data: serde_json::Value,
    },
    #[error("timed out waiting for {0}")]
    Timeout(String),
    #[error("protocol: {0}")]
    Protocol(String),
}

impl AgentError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::SignIn => "sign_in_required",
            Self::StaleRevision => "stale_revision",
            Self::FolderMismatch => "folder_mismatch",
            Self::Unavailable(_) => "hermes_unavailable",
            Self::Refused { .. } => "gateway_refused",
            Self::Endpoint(_) => "endpoint_rejected",
            Self::Transport(_) => "transport",
            Self::Rpc { .. } => "rpc_error",
            Self::Timeout(_) => "timeout",
            Self::Protocol(_) => "protocol",
        }
    }
}
