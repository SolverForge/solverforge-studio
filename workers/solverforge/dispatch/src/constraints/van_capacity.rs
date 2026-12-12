use crate::domain::{CrateItem, Plan, Van};
use solverforge::IncrementalConstraint;
use solverforge::prelude::*;
use solverforge::stream::joiner::equal_bi;

/// HARD: Reject vans whose assigned crate count exceeds the remaining capacity.
pub fn constraint() -> impl IncrementalConstraint<Plan, HardSoftScore> {
    ConstraintFactory::<Plan, HardSoftScore>::new()
        .for_each(Plan::crate_items())
        .join((Plan::vans(), equal_bi(entity_join_key, fact_join_key)))
        .project(projected_group_entry)
        .group_by(projected_group_key, count())
        .penalize(hard_weight(projected_group_weight))
        .named("van_capacity")
}

struct ProjectedGroupEntry {
    group_key: (usize, i64),
}

fn entity_join_key(entity: &CrateItem) -> Option<usize> {
    entity.van_idx
}

fn fact_join_key(fact: &Van) -> Option<usize> {
    Some(fact.slot)
}

fn projected_group_entry(_entity: &CrateItem, fact: &Van) -> ProjectedGroupEntry {
    // Only the candidate build may contain the one-crate error.
    let extra = i64::from(cfg!(feature = "seed-capacity-fault") && fact.id == "van-3");
    ProjectedGroupEntry {
        group_key: (fact.slot, fact.capacity - fact.start_load + extra),
    }
}

fn projected_group_key(entry: &ProjectedGroupEntry) -> (usize, i64) {
    entry.group_key
}

fn projected_group_condition(key: &(usize, i64), count: &usize) -> bool {
    *count as i64 > key.1
}

fn projected_group_weight(key: &(usize, i64), count: &usize) -> HardSoftScore {
    if projected_group_condition(key, count) {
        <HardSoftScore as Score>::one_hard()
    } else {
        <HardSoftScore as Score>::zero()
    }
}
