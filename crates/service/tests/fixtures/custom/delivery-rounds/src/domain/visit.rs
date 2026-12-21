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
    /// The latest promised arrival, in minutes after midnight.
    pub promised: i64,
    /// Minutes spent at the stop.
    pub service: i64,
    /// The route holding this visit and its neighbours on it (shadows).
    pub route: Option<usize>,
    pub route_previous: Option<usize>,
    pub route_next: Option<usize>,
    /// When its van gets there, in minutes after midnight (cascading shadow).
    pub arrival: Option<i64>,
}

impl Visit {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        lat: i64,
        lon: i64,
        promised: i64,
        service: i64,
        route: Option<usize>,
        route_previous: Option<usize>,
        route_next: Option<usize>,
        arrival: Option<i64>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            lat,
            lon,
            promised,
            service,
            route,
            route_previous,
            route_next,
            arrival,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_visit_construction() {
        let fact = Visit::new(
            "test-id",
            "test",
            Default::default(),
            Default::default(),
            Default::default(),
            Default::default(),
            None,
            None,
            None,
            None,
        );
        assert_eq!(fact.id, "test-id");
        assert_eq!(fact.name, "test");
        let _ = &fact.lat;
        let _ = &fact.lon;
        let _ = &fact.promised;
        let _ = &fact.service;
        let _ = &fact.route;
        let _ = &fact.route_previous;
        let _ = &fact.route_next;
        let _ = &fact.arrival;
    }
}
