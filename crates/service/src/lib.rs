//! studio-service: SQLite persistence, artifact store, command dispatch,
//! event journal, local IPC. No solver scoring, no model credentials.

pub mod artifact;
pub mod client;
pub mod commands;
pub mod dispatch;
pub mod ipc;
pub mod journal;
pub mod legacy_archive;
pub mod limits;
pub mod optimizer;
pub mod preferences;
mod process;
mod receipts;
pub mod server;
pub mod store;
pub mod workbench;
