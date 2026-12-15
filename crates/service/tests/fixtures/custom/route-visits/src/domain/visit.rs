use serde::{Deserialize, Serialize};
use solverforge::prelude::*;

/// A customer stop a route serves.
#[problem_fact]
#[derive(Serialize, Deserialize)]
pub struct Visit {
    #[planning_id]
    pub id: String,
    pub name: String,
}

impl Visit {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_visit_construction() {
        let fact = Visit::new("test-id", "test");
        assert_eq!(fact.id, "test-id");
        assert_eq!(fact.name, "test");
    }
}
