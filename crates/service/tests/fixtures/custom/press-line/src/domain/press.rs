use serde::{Deserialize, Serialize};
use solverforge::prelude::*;

/// One press and the batches it runs, in order.
#[planning_entity]
#[derive(Serialize, Deserialize)]
pub struct Press {
    #[planning_id]
    pub id: String,
    pub name: String,
    /// Most batches the press runs in a day.
    pub capacity: usize,
    // @solverforge:begin entity-variables
    #[planning_list_variable(element_collection = "batches")]
    pub batches: Vec<usize>,
    // @solverforge:end entity-variables
}

impl Press {
    pub fn new(id: impl Into<String>, name: String, capacity: usize) -> Self {
        Self {
            id: id.into(),
            name,
            capacity,
            // @solverforge:begin entity-variable-init
            batches: Vec::new(),
            // @solverforge:end entity-variable-init
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_press_construction() {
        let entity = Press::new("test-id", "test".to_string(), Default::default());
        assert_eq!(entity.id, "test-id");
        let _ = &entity.name;
        let _ = &entity.capacity;
    }
}
