//! Matched comparisons. Missing trials are rows, never zero costs.
use rand::{Rng, SeedableRng, rngs::StdRng};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Display differences between host reports, never between plans. Keep the
/// level labels and reject mismatched shapes instead of dropping a level.
pub fn reported_change(first: &str, current: &str) -> Option<String> {
    let mut before = first.split('/');
    let mut changes = Vec::new();
    for part in current.split('/') {
        let base = before.next()?;
        let a = base.trim_end_matches(char::is_alphabetic);
        let b = part.trim_end_matches(char::is_alphabetic);
        let level = &part[b.len()..];
        if &base[a.len()..] != level {
            return None;
        }
        let difference = match (a.parse::<i64>(), b.parse::<i64>()) {
            (Ok(a), Ok(b)) => (i128::from(b) - i128::from(a)).to_string(),
            _ if a.contains(['.', 'e', 'E']) || b.contains(['.', 'e', 'E']) => {
                let delta = b.parse::<f64>().ok()? - a.parse::<f64>().ok()?;
                if !delta.is_finite() {
                    return None;
                }
                delta.to_string()
            }
            _ => return None,
        };
        changes.push(format!("{difference}{level}"));
    }
    before.next().is_none().then(|| changes.join("/"))
}

/// Summarize one dataset against one baseline. Preserve both central
/// observations for even samples: averaging score levels could invent a
/// fractional hard violation. A missing pair contributes only to the total.
pub fn difference_spread<'a>(
    pairs: impl Iterator<Item = Option<&'a Value>>,
    compare: impl Fn(&Value, &Value) -> std::cmp::Ordering,
) -> Value {
    let mut planned = 0;
    let mut differences = Vec::new();
    for pair in pairs {
        planned += 1;
        if let Some(delta) = pair.filter(|v| v.is_string()) {
            differences.push(delta);
        }
    }
    differences.sort_by(|a, b| compare(a, b));
    let n = differences.len();
    json!({"planned":planned,"matched":n,"minimum":differences.first(),"maximum":differences.last(),
        "lower_middle":differences.get(n.saturating_sub(1)/2),"upper_middle":differences.get(n/2)})
}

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
