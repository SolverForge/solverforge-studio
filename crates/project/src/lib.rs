//! studio-project: durable records owned by the project layer.
//! No Qt, no network, no process launch.

pub mod candidate;
pub mod id;
pub mod paired;
pub mod revision;
pub mod search;

pub use candidate::{
    Assignment, Candidate, DecisionId, MappingEntry, Severity, SourceSpan, ValidationReport,
    Verdict, Violation,
};
pub use id::{
    BuildId, CandidateId, DatasetId, DatasetRevisionId, IdKind, IdKindLabel, JobId, ProfileId,
    ProjectId, RequestId, RevisionId, RunId,
};
pub use revision::{Change, Part, Revision, RevisionDigest, RevisionGraph};
