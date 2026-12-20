use crate::domain::{CrateItem, Plan};
use solverforge::IncrementalConstraint;
use solverforge::prelude::*;

/// SOFT: Minimize the additional minutes on Van 2.
pub fn constraint() -> impl IncrementalConstraint<Plan, HardSoftScore> {
    ConstraintFactory::<Plan, HardSoftScore>::new()
        .for_each(Plan::crate_items())
        .filter(unary_condition)
        .penalize(unary_weight)
        .named("dispatch_minutes")
}

/// Selects each CrateItem this constraint penalizes.
fn unary_condition(entity: &CrateItem) -> bool {
    entity.van_idx == Some(0)
}

/// Penalty for one CrateItem selected by `unary_condition`.
fn unary_weight(entity: &CrateItem) -> HardSoftScore {
    HardSoftScore::of_soft(entity.minutes)
}
