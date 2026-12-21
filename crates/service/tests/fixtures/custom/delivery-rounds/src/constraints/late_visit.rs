use crate::domain::{Plan, Visit};
use solverforge::prelude::*;
use solverforge::IncrementalConstraint;

/// SOFT: a van reaches each stop by its promised time; every minute late costs one.
pub fn constraint() -> impl IncrementalConstraint<Plan, HardSoftScore> {
    ConstraintFactory::<Plan, HardSoftScore>::new()
        .for_each(Plan::visits())
        .filter(unary_condition)
        .penalize(unary_weight)
        .named("late_visit")
}

/// Selects each Visit reached after its promised time.
fn unary_condition(visit: &Visit) -> bool {
    minutes_late(visit) > 0
}

/// One soft point per minute late.
fn unary_weight(visit: &Visit) -> HardSoftScore {
    HardSoftScore::of_soft(minutes_late(visit))
}

fn minutes_late(visit: &Visit) -> i64 {
    visit
        .arrival
        .map_or(0, |arrival| (arrival - visit.promised).max(0))
}
