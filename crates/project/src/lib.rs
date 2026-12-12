//! studio-project: durable records owned by the project layer.
//! No Qt, no network, no process launch (PLAN §3).

pub mod candidate;
pub mod id;
pub mod revision;

pub use candidate::{
    Assignment, Candidate, DecisionId, MappingEntry, Severity, SourceSpan, ValidationReport,
    Verdict, Violation,
};
pub use id::{CandidateId, IdKind, IdKindLabel, JobId, ProjectId, RequestId, RevisionId, RunId};
pub use revision::{Change, Part, Revision, RevisionDigest, RevisionGraph};
