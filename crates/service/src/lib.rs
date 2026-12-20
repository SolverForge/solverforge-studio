//! studio-service: SQLite persistence, artifact store, command dispatch,
//! event journal, local IPC. No solver scoring, no model credentials (PLAN §3).

pub mod artifact;
pub mod client;
pub mod dispatch;
pub mod ipc;
pub mod journal;
pub mod legacy_archive;
pub mod limits;
pub mod mcp;
pub mod optimizer;
pub mod preferences;
mod process;
pub mod server;
pub mod store;
#[cfg(target_os = "linux")]
pub mod trial;
pub mod workbench;
