use crate::domain::{Plan, Press};
use solverforge::prelude::*;
use solverforge::IncrementalConstraint;

/// SOFT: keep the presses even: each press costs the square of its batch count.
pub fn constraint() -> impl IncrementalConstraint<Plan, HardSoftScore> {
    ConstraintFactory::<Plan, HardSoftScore>::new()
        .for_each(Plan::presses())
        .filter(unary_condition)
        .penalize(unary_weight)
        .named("short_runs")
}

/// Selects each Press that runs a batch.
fn unary_condition(entity: &Press) -> bool {
    !entity.batches.is_empty()
}

/// The square of the press's batch count.
fn unary_weight(entity: &Press) -> HardSoftScore {
    let batches = entity.batches.len() as i64;
    HardSoftScore::of_soft(batches * batches)
}
