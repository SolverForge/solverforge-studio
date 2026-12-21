use serde::{Deserialize, Serialize};
use solverforge::prelude::*;

/// A batch of parts one press runs.
#[problem_fact]
#[derive(Serialize, Deserialize)]
pub struct Batch {
    #[planning_id]
    pub id: String,
    pub name: String,
    /// Planned start, in minutes from the start of the day.
    pub begin: i64,
    /// Run time in minutes.
    pub length: i64,
}

impl Batch {
    pub fn new(id: impl Into<String>, name: impl Into<String>, begin: i64, length: i64) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            begin,
            length,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_batch_construction() {
        let fact = Batch::new("test-id", "test", Default::default(), Default::default());
        assert_eq!(fact.id, "test-id");
        assert_eq!(fact.name, "test");
        let _ = &fact.begin;
        let _ = &fact.length;
    }
}
