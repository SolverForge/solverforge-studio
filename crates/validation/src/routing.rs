//! Independent CVRPLIB EUC_2D checks. Node zero is the depot on the wire.
use serde::{Deserialize, Serialize};
use std::{error::Error, path::Path};
pub mod full;
pub mod pool;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[derive(Serialize)]
pub struct Instance {
    pub nodes: Vec<(i64, i64, i64)>,
    pub capacity: i64,
}
#[derive(Deserialize, Serialize, Debug)]
pub struct Tours {
    pub routes: Vec<Vec<usize>>,
    pub cost: i64,
    #[serde(default)]
    pub hard: i64,
}

impl Instance {
    /// Validate a bounded prefix of feasible reports. The worker's clock is
    /// checked for ordering only; elapsed times remain worker observations.
    pub fn verify_snapshots(&self, text: &str) -> Result<()> {
        #[derive(Deserialize)]
        struct Replay {
            trace: Vec<(u64, i64, i64)>,
            snapshots: Vec<(usize, Vec<Vec<usize>>)>,
        }
        let replay: Replay = serde_json::from_str(text)?;
        if replay.trace.windows(2).any(|p| p[0].0 > p[1].0) {
            return Err("trajectory time moved backwards".into());
        }
        let mut feasible = replay.trace.iter().enumerate().filter(|(_, s)| s.1 == 0);
        for (index, routes) in replay.snapshots {
            let Some((expected, &(_, hard, cost))) = feasible.next() else {
                return Err("snapshot has no feasible report".into());
            };
            if expected != index {
                return Err("snapshot does not match the next feasible report".into());
            }
            self.verify(&Tours { routes, cost, hard })?;
        }
        Ok(())
    }

    pub fn read(path: &Path) -> Result<Self> {
        let input = std::fs::read_to_string(path)?;
        let mut lines = input.lines().map(str::trim).filter(|s| !s.is_empty());
        let mut headers = std::collections::BTreeMap::new();
        for line in lines.by_ref() {
            if line == "NODE_COORD_SECTION" {
                break;
            }
            let (k, v) = line.split_once(':').ok_or("invalid CVRPLIB header")?;
            if headers.insert(k.trim(), v.trim()).is_some() {
                return Err("repeated header".into());
            }
        }
        if headers.get("TYPE") != Some(&"CVRP")
            || headers.get("EDGE_WEIGHT_TYPE") != Some(&"EUC_2D")
        {
            return Err("expected EUC_2D CVRP".into());
        }
        let n: usize = headers
            .get("DIMENSION")
            .ok_or("missing dimension")?
            .parse()?;
        let capacity: i64 = headers.get("CAPACITY").ok_or("missing capacity")?.parse()?;
        if !(2..=100_000).contains(&n) || !(1..=i32::MAX as i64).contains(&capacity) {
            return Err("unsupported dimension or capacity".into());
        }
        let mut nodes = Vec::with_capacity(n);
        for i in 1..=n {
            let mut fields = lines
                .next()
                .ok_or("missing coordinates")?
                .split_whitespace();
            let mut field = || {
                fields
                    .next()
                    .ok_or("missing field")?
                    .parse::<i64>()
                    .map_err(|_| "invalid integer")
            };
            let (id, x, y) = (field()?, field()?, field()?);
            if id != i as i64
                || fields.next().is_some()
                || x.unsigned_abs() > 1_000_000_000
                || y.unsigned_abs() > 1_000_000_000
            {
                return Err("invalid coordinate record".into());
            }
            nodes.push((x, y, 0));
        }
        if lines.next() != Some("DEMAND_SECTION") {
            return Err("missing demands".into());
        }
        for (i, node) in nodes.iter_mut().enumerate() {
            let mut fields = lines.next().ok_or("missing demand")?.split_whitespace();
            let id: usize = fields.next().ok_or("missing id")?.parse()?;
            let q: i64 = fields.next().ok_or("missing quantity")?.parse()?;
            if id != i + 1
                || fields.next().is_some()
                || (i == 0 && q != 0)
                || (i > 0 && !(1..=capacity).contains(&q))
            {
                return Err("invalid demand".into());
            }
            node.2 = q;
        }
        if lines.next() != Some("DEPOT_SECTION")
            || lines.next() != Some("1")
            || lines.next() != Some("-1")
            || !matches!(lines.next(), None | Some("EOF"))
            || lines.next().is_some()
        {
            return Err("expected a single depot at node 1".into());
        }
        Ok(Self { nodes, capacity })
    }
    pub fn distance(&self, from: usize, to: usize) -> i64 {
        let (x, y, _) = self.nodes[from];
        let (a, b, _) = self.nodes[to];
        ((x - a) as f64).hypot((y - b) as f64).round() as i64
    }
    pub fn verify(&self, plan: &Tours) -> Result<Vec<i64>> {
        let mut seen = vec![false; self.nodes.len()];
        seen[0] = true;
        let mut costs = Vec::new();
        for route in &plan.routes {
            if route.is_empty() {
                return Err("empty route".into());
            }
            let (mut previous, mut load, mut cost) = (0, 0, 0);
            for &id in route {
                if std::mem::replace(seen.get_mut(id).ok_or("unknown customer")?, true) {
                    return Err("duplicate customer or interior depot".into());
                }
                load += self.nodes[id].2;
                if load > self.capacity {
                    return Err("capacity exceeded".into());
                }
                cost += self.distance(previous, id);
                previous = id;
            }
            costs.push(cost + self.distance(previous, 0));
        }
        if let Some(id) = seen.iter().position(|v| !v) {
            return Err(format!("unserved customer {id}").into());
        }
        if costs.iter().sum::<i64>() != plan.cost || plan.hard != 0 {
            return Err("claimed result disagrees with checked routes".into());
        }
        Ok(costs)
    }
}
impl Tours {
    pub fn from_solution(text: &str) -> Result<Self> {
        let mut routes = Vec::new();
        let mut cost = None;
        for line in text.lines().map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(value) = line.strip_prefix("Cost ") {
                if cost.replace(value.trim().parse()?).is_some() {
                    return Err("duplicate cost".into());
                }
            } else if line.starts_with("Route #") && cost.is_none() {
                let (_, items) = line.split_once(':').ok_or("invalid route")?;
                routes.push(
                    items
                        .split_whitespace()
                        .map(str::parse)
                        .collect::<std::result::Result<Vec<_>, _>>()?,
                );
            } else if !line.starts_with("Time ") {
                return Err("unexpected solution line".into());
            }
        }
        Ok(Self {
            routes,
            cost: cost.ok_or("missing cost")?,
            hard: 0,
        })
    }
}
