//! Process adapter for a CLI-generated CVRP project, using one-based customer IDs.
use cvrp::domain::{Customer, Plan, Vehicle};
use serde::Deserialize;
use serde_json::json;
use solverforge::{SolverEvent, SolverManager};
use std::time::Instant;

static MANAGER: SolverManager<Plan> = SolverManager::new();

#[derive(Deserialize)]
struct Input {
    nodes: Vec<(i64, i64, i64)>,
    capacity: i64,
    routes: Vec<Vec<usize>>,
}

fn report(plan: &Plan) -> serde_json::Value {
    let score = solverforge::analyze(plan).score;
    let routes: Vec<Vec<_>> = plan
        .vehicles
        .iter()
        .filter(|v| !v.visits.is_empty())
        .map(|v| v.visits.iter().map(|&i| plan.customers[i].id).collect())
        .collect();
    json!({"cost":-score.soft_scaled(),"hard":score.hard_scaled(),"routes":routes})
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let start = Instant::now();
    let input: Input = serde_json::from_reader(std::io::stdin().lock())?;
    let &(x, y, _) = input.nodes.first().ok_or("missing depot")?;
    let customers: Vec<_> = input
        .nodes
        .iter()
        .enumerate()
        .skip(1)
        .map(|(i, &(x, y, q))| Customer::new(i, x as f64, y as f64, q))
        .collect();
    let mut fleet: Vec<_> = (0..customers.len()).map(Vehicle::new).collect();
    let mut seen = vec![false; customers.len()];
    for (i, route) in input.routes.iter().enumerate() {
        let vehicle = fleet.get_mut(i).ok_or("fleet exceeded")?;
        for &id in route {
            let index = id.checked_sub(1).ok_or("depot inside route")?;
            if std::mem::replace(seen.get_mut(index).ok_or("unknown customer")?, true) {
                return Err("repeated customer".into());
            }
            vehicle.visits.push(index);
        }
    }
    let plan = Plan::new(x as f64, y as f64, input.capacity, customers, fleet);
    let initial = if input.routes.is_empty() {
        None
    } else {
        if seen.contains(&false) {
            return Err("incomplete start".into());
        }
        Some(report(&plan))
    };
    let (_, mut receiver) = MANAGER.solve(plan)?;
    let mut trace = Vec::new();
    while let Some(event) = receiver.recv().await {
        match event {
            SolverEvent::BestSolution { solution, .. } => {
                if let Some(score) = solution.score {
                    trace.push((
                        start.elapsed().as_millis(),
                        score.hard_scaled(),
                        -score.soft_scaled(),
                    ));
                }
            }
            SolverEvent::Completed { solution, .. } => {
                let mut out = report(&solution);
                out["initial"] = json!(initial);
                out["trace"] = json!(trace);
                println!("{out}");
                return Ok(());
            }
            SolverEvent::Failed { error, .. } => return Err(error.into()),
            _ => {}
        }
    }
    Err("no terminal solution".into())
}
