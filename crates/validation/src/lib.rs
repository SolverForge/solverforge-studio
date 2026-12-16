//! studio-validation: the independent judge, decision mappings and
//! differential tests. The judge never calls the candidate's score function
//! (PLAN §6): it recounts crates against the business contract.

pub mod dispatch;
pub mod formulation;
pub mod mapping;
pub mod routing;

pub use dispatch::{Instance, Van, judge};
pub use mapping::dispatch_mapping;
pub use studio_project::Candidate;
