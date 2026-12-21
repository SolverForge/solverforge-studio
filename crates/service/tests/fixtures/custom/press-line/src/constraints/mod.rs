//! Constraint definitions.
//!
//! Add constraint modules with `solverforge generate constraint ...`.
//! The neutral shell starts with an empty constraint set.

// @solverforge:begin constraint-modules
mod press_capacity;
mod short_runs;
// @solverforge:end constraint-modules

mod assemble;

pub use assemble::create_constraints;
