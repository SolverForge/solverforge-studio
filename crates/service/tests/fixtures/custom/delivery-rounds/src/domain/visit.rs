use serde::{Deserialize, Serialize};
use solverforge::prelude::*;

/// A customer stop a van serves.
#[problem_fact]
#[derive(Serialize, Deserialize)]
pub struct Visit {
    #[planning_id]
    pub id: String,
    pub name: String,
    /// Where the stop is, in microdegrees (degrees × 1,000,000).
    pub lat: i64,
    pub lon: i64,
}

impl Visit {
    pub fn new(id: impl Into<String>, name: impl Into<String>, lat: i64, lon: i64) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            lat,
            lon,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_visit_construction() {
        let fact = Visit::new("test-id", "test", Default::default(), Default::default());
        assert_eq!(fact.id, "test-id");
        assert_eq!(fact.name, "test");
        let _ = &fact.lat;
        let _ = &fact.lon;
    }
}
