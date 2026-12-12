//! studio-service: SQLite persistence, artifact store, command dispatch,
//! event journal. No solver scoring, no model credentials (PLAN §3).

pub mod artifact;
pub mod dispatch;
pub mod journal;
pub mod store;
