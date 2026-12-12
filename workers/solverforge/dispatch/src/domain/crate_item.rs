use serde::{Deserialize, Serialize};
use solverforge::prelude::*;

/// Mandatory shipment with the additional minutes incurred on Van 2.
#[planning_entity]
#[derive(Serialize, Deserialize)]
pub struct CrateItem {
    #[planning_id]
    pub id: String,
    pub minutes: i64,
    #[planning_pin]
    #[serde(default)]
    pub pinned: bool,
    // @solverforge:begin entity-variables
    #[planning_variable(value_range_provider = "vans", allows_unassigned = false)]
    pub van_idx: Option<usize>,
    // @solverforge:end entity-variables
}

impl CrateItem {
    pub fn new(id: impl Into<String>, minutes: i64) -> Self {
        Self {
            id: id.into(),
            minutes,
            pinned: false,
            // @solverforge:begin entity-variable-init
            van_idx: None,
            // @solverforge:end entity-variable-init
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_crate_item_construction() {
        let entity = CrateItem::new("test-id", Default::default());
        assert_eq!(entity.id, "test-id");
        let _ = &entity.minutes;
    }
}
