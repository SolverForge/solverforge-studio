use serde::{Deserialize, Serialize};
use solverforge::prelude::*;

/// One van's round from its depot: the visits it makes, in order.
#[planning_entity]
#[derive(Serialize, Deserialize)]
pub struct Route {
    #[planning_id]
    pub id: String,
    pub name: String,
    /// Most visits the van makes in a round.
    pub capacity: usize,
    /// The depot the round starts and ends at, in microdegrees.
    pub depot_lat: i64,
    pub depot_lon: i64,
    // @solverforge:begin entity-variables
    #[planning_list_variable(element_collection = "visits")]
    pub visits: Vec<usize>,
    // @solverforge:end entity-variables
}

impl Route {
    pub fn new(
        id: impl Into<String>,
        name: String,
        capacity: usize,
        depot_lat: i64,
        depot_lon: i64,
    ) -> Self {
        Self {
            id: id.into(),
            name,
            capacity,
            depot_lat,
            depot_lon,
            // @solverforge:begin entity-variable-init
            visits: Vec::new(),
            // @solverforge:end entity-variable-init
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_route_construction() {
        let entity = Route::new(
            "test-id",
            "test".to_string(),
            Default::default(),
            Default::default(),
            Default::default(),
        );
        assert_eq!(entity.id, "test-id");
        let _ = &entity.name;
        let _ = &entity.capacity;
        let _ = &entity.depot_lat;
        let _ = &entity.depot_lon;
    }
}
