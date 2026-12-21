use crate::domain::{Plan, Press};
use solverforge::prelude::*;
use solverforge::IncrementalConstraint;

/// HARD: a press runs no more batches than its capacity.
pub fn constraint() -> impl IncrementalConstraint<Plan, HardSoftScore> {
    ConstraintFactory::<Plan, HardSoftScore>::new()
        .for_each(Plan::presses())
        .filter(unary_condition)
        .penalize(hard_weight(unary_weight))
        .named("press_capacity")
}

/// Selects each Press over its capacity.
fn unary_condition(entity: &Press) -> bool {
    entity.batches.len() > entity.capacity
}

/// One hard point per batch over capacity.
fn unary_weight(entity: &Press) -> HardSoftScore {
    HardSoftScore::of_hard((entity.batches.len() - entity.capacity) as i64)
}
