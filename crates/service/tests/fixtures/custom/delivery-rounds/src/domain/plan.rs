use serde::{Deserialize, Serialize};
use solverforge::prelude::*;

// @solverforge:neutral-solution
// @solverforge:begin solution-imports
use super::Route;
use super::Visit;
// @solverforge:end solution-imports

/// The root planning solution.
///
/// Fresh projects start as a neutral shell. Add fact collections, planning
/// entity collections, and variable fields through the CLI as your domain
/// takes shape.
#[planning_solution(
    constraints = "crate::constraints::create_constraints",
    solver_toml = "../../solver.toml"
)]
#[shadow_variable_updates(
    list_owner = "routes",
    inverse_field = "route",
    previous_field = "route_previous",
    next_field = "route_next",
    cascading_field = "arrival",
    cascading_compute = "compute_arrival"
)]
#[derive(Serialize, Deserialize)]
pub struct Plan {
    // @solverforge:begin solution-collections
    #[problem_fact_collection]
    pub visits: Vec<Visit>,
    #[planning_entity_collection]
    pub routes: Vec<Route>,
    // @solverforge:end solution-collections
    #[planning_score]
    pub score: Option<HardSoftScore>,
}

/// Vans leave the depot at 08:00.
const DEPARTURE: i64 = 8 * 60;
/// Average speed through town, in km/h.
const SPEED: f64 = 20.0;

/// Driving minutes between two points given in microdegrees.
fn drive(from: (i64, i64), to: (i64, i64)) -> i64 {
    let rad = |micro: i64| (micro as f64 / 1e6).to_radians();
    let (lat1, lon1, lat2, lon2) = (rad(from.0), rad(from.1), rad(to.0), rad(to.1));
    let h = ((lat2 - lat1) / 2.0).sin().powi(2)
        + lat1.cos() * lat2.cos() * ((lon2 - lon1) / 2.0).sin().powi(2);
    let km = 2.0 * 6371.0 * h.sqrt().asin();
    (km / SPEED * 60.0).round() as i64
}

impl Plan {
    /// When the van holding visit `v` reaches it: after the stop before it
    /// on the route, or after leaving the depot.
    pub fn compute_arrival(&self, v: usize) -> Option<i64> {
        let visit = &self.visits[v];
        let route = &self.routes[visit.route?];
        let (ready, from) = match visit.route_previous {
            Some(p) => {
                let before = &self.visits[p];
                (before.arrival? + before.service, (before.lat, before.lon))
            }
            None => (DEPARTURE, (route.depot_lat, route.depot_lon)),
        };
        Some(ready + drive(from, (visit.lat, visit.lon)))
    }

    #[rustfmt::skip]
    pub fn new(
        // @solverforge:begin solution-constructor-params
        visits: Vec<Visit>,
        routes: Vec<Route>,
        // @solverforge:end solution-constructor-params
    ) -> Self {
        Self {
            // @solverforge:begin solution-constructor-init
            visits,
            routes,
            // @solverforge:end solution-constructor-init
            score: None,
        }
    }
}
