//! worker-highs: safe owned HiGHS wrapper for validation and repair jobs.
//! No UI callbacks, no shared mutable handles (PLAN §3/§6).

pub mod ffi;
pub mod worker;

pub use worker::{HighsError, HighsJob, Outcome};
