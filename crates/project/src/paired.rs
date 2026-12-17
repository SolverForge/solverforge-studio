//! Lower-is-better comparisons. Missing trials are rows, never zero costs.
use rand::{Rng, SeedableRng, rngs::StdRng};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
pub struct Observation {
    pub split: String,
    pub case: String,
    pub seed: u32,
    pub arm: String,
    pub state: String,
    pub elapsed_s: Option<f64>,
    pub cpu_s: Option<f64>,
    pub cost: Option<i64>,
    pub credit: bool,
}
impl Observation {
    fn eligible(&self) -> Option<i64> {
        self.cost.filter(|_| self.credit && self.state == "valid")
    }
}
fn median(mut v: Vec<f64>) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_unstable_by(f64::total_cmp);
    Some((v[v.len() / 2] + v[(v.len() - 1) / 2]) / 2.)
}
fn bootstrap(effects: &[f64]) -> Option<[f64; 2]> {
    if effects.len() < 2 {
        return None;
    }
    let mut rng = StdRng::seed_from_u64(0x53545544494f);
    let mut draws: Vec<_> = (0..10000)
        .map(|_| {
            median(
                (0..effects.len())
                    .map(|_| effects[rng.random_range(0..effects.len())])
                    .collect(),
            )
            .unwrap()
        })
        .collect();
    draws.sort_unstable_by(f64::total_cmp);
    Some([draws[249], draws[9749]])
}

/// The caller checks the full matrix against its frozen receipt first. The
/// resampling unit is a case with all its paired seeds, never a trace point.
pub fn contrast(
    rows: &[Observation],
    split: &str,
    baseline: &str,
    candidate: &str,
) -> Result<Value, String> {
    summarize(rows, split, baseline, candidate, 5, true)
}

/// Require every scheduled pair, including explicit failed attempts.
pub fn summarize(
    rows: &[Observation],
    split: &str,
    baseline: &str,
    candidate: &str,
    seed_count: usize,
    interval: bool,
) -> Result<Value, String> {
    let mut cases = BTreeMap::new();
    let mut seeds = BTreeSet::new();
    let mut faults = Vec::new();
    let mut lost = 0;
    if baseline == candidate {
        return Err("identical arms".into());
    }
    for r in rows
        .iter()
        .filter(|r| r.split == split && (r.arm == baseline || r.arm == candidate))
    {
        if [r.elapsed_s, r.cpu_s].into_iter().any(|time| match time {
            Some(seconds) => !seconds.is_finite() || seconds < 0.,
            None => r.credit,
        }) || r.cost.is_some_and(|c| c < 0)
            || (r.credit && r.eligible().is_none())
        {
            return Err("invalid observation".into());
        }
        let arm = usize::from(r.arm == candidate);
        let map = cases.entry(&r.case).or_insert_with(BTreeMap::new);
        let pair = map.entry(r.seed).or_insert([None, None]);
        if pair[arm].replace(r).is_some() {
            return Err("duplicate trial".into());
        }
        seeds.insert(r.seed);
        if r.eligible().is_none() {
            faults.push(json!({"case":r.case,"seed":r.seed,"arm":r.arm,"state":r.state,"elapsed_s":r.elapsed_s}));
        }
    }
    if seed_count == 0 || seeds.len() != seed_count {
        return Err(format!("expected {seed_count} distinct seeds"));
    }
    let mut effects = Vec::new();
    let mut instances = Vec::new();
    let mut worse = Vec::new();
    let mut counts = [0usize; 3];
    for (name, pairs) in cases {
        if pairs.len() != seed_count {
            return Err(format!("missing seeds for {name}"));
        }
        let mut deltas = Vec::new();
        let mut a = Vec::new();
        let mut b = Vec::new();
        let mut values = Vec::new();
        for (seed, pair) in pairs {
            let [Some(left), Some(right)] = pair else {
                return Err(format!("unpaired {name}:{seed}"));
            };
            let x = left.eligible();
            let y = right.eligible();
            if x.is_some() && y.is_none() {
                lost += 1;
            }
            if let Some(c) = x {
                a.push(c as f64);
            }
            if let Some(c) = y {
                b.push(c as f64);
            }
            let difference = x.zip(y).map(|(x, y)| y - x);
            if let Some((x, y)) = x.zip(y) {
                counts[match y.cmp(&x) {
                    std::cmp::Ordering::Less => 0,
                    std::cmp::Ordering::Equal => 1,
                    std::cmp::Ordering::Greater => 2,
                }] += 1;
                if x > 0 {
                    deltas.push(100. * (y - x) as f64 / x as f64);
                }
            }
            values.push(json!({"seed":seed,"baseline":x,"candidate":y,"difference":difference,"seconds":[left.elapsed_s,right.elapsed_s]}));
        }
        let complete = deltas.len() == seed_count;
        let spread = deltas
            .iter()
            .copied()
            .reduce(f64::min)
            .zip(deltas.iter().copied().reduce(f64::max));
        let delta = median(deltas);
        let original = median(a);
        let changed = median(b);
        if complete {
            effects.push(delta.unwrap());
            if changed > original {
                worse.push(name);
            }
        }
        instances.push(json!({"case":name,"pairs":values,"baseline_median":original,"candidate_median":changed,"paired_percent":delta,"range_percent":spread,"complete":complete}));
    }
    let interval = if interval { bootstrap(&effects) } else { None };
    Ok(
        json!({"split":split,"baseline":baseline,"candidate":candidate,"planned_pairs":instances.len()*seed_count,"wins":counts[0],"ties":counts[1],"losses":counts[2],"lost_eligible":lost,"exceptions":faults,"worse_medians":worse,"complete_instances":effects.len(),"instances":instances,"median_percent":median(effects),"instance_bootstrap_95":interval}),
    )
}
