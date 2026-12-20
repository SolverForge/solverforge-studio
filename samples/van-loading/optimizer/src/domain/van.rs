use serde::{Deserialize, Serialize};
use solverforge::prelude::*;

/// Fixed starting load and capacity in crates. Slot indexes the value range.
#[problem_fact]
#[derive(Serialize, Deserialize)]
pub struct Van {
    #[planning_id]
    pub id: String,
    pub name: String,
    pub start_load: i64,
    pub capacity: i64,
    pub slot: usize,
}

impl Van {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        start_load: i64,
        capacity: i64,
        slot: usize,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            start_load,
            capacity,
            slot,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_van_construction() {
        let fact = Van::new(
            "test-id",
            "test",
            Default::default(),
            Default::default(),
            Default::default(),
        );
        assert_eq!(fact.id, "test-id");
        assert_eq!(fact.name, "test");
        let _ = &fact.start_load;
        let _ = &fact.capacity;
        let _ = &fact.slot;
    }
}
