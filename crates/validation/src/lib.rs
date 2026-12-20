//! studio-validation: the independent judge, decision mappings and
//! differential tests. The judge never calls the candidate's score function
//! (PLAN §6): it recounts quantities against the business contract.

pub mod capacity;
pub mod one_hot;

#[cfg(feature = "worker")]
pub mod check;
#[cfg(feature = "worker")]
pub mod formulation;
#[cfg(feature = "worker")]
pub mod routing;

pub use studio_project::Candidate;
