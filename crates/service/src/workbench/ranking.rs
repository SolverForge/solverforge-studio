//! Order host-reported results; no plan evaluation occurs here.
use serde_json::{Map, Value, json};
use std::cmp::Ordering;
use std::collections::BTreeMap;

use studio_project::paired::{difference_spread, reported_change};

pub(super) fn score_deltas(scores: &[Value]) -> Vec<Option<String>> {
    scores
        .iter()
        .enumerate()
        .map(|(i, value)| {
            if i == 0 {
                return None;
            }
            reported_change(scores[0].as_str()?, value.as_str()?)
        })
        .collect()
}

#[test]
fn report_differences_preserve_levels_and_missing_data() {
    assert_eq!(
        reported_change("-2hard/9007199254740993soft", "0hard/9007199254740992soft").as_deref(),
        Some("2hard/-1soft")
    );
    assert_eq!(reported_change("0hard/1soft", "0hard/1medium"), None);
    assert_eq!(reported_change("0hard/1soft", "0hard"), None);
    assert_eq!(
        score_deltas(&[Value::Null, json!("1soft")]),
        vec![None, None]
    );
}

fn levels(score: &Value) -> Vec<f64> {
    score
        .as_str()
        .unwrap_or_default()
        .split('/')
        .filter_map(|s| s.trim_end_matches(char::is_alphabetic).parse().ok())
        .collect()
}

// Host scores are normally integral. Preserve the order of adjacent i64s
// beyond the precision of f64, including when a time tie decides dominance.
fn compare_scores(a: &Value, b: &Value) -> Ordering {
    let integers = |score: &Value| {
        score
            .as_str()?
            .split('/')
            .map(|s| s.trim_end_matches(char::is_alphabetic).parse::<i128>().ok())
            .collect::<Option<Vec<_>>>()
    };
    match (integers(a), integers(b)) {
        (Some(a), Some(b)) => a.cmp(&b),
        _ => levels(a).partial_cmp(&levels(b)).unwrap_or(Ordering::Equal),
    }
}
fn order(a: &Value, b: &Value) -> Ordering {
    (b["feasible"] == true)
        .cmp(&(a["feasible"] == true))
        .then_with(|| {
            let cmp = compare_scores(&b["score"], &a["score"]);
            if a["sense"] == "minimize" {
                cmp.reverse()
            } else {
                cmp
            }
        })
}

/// A report without a saved plan is still evidence for time to target.
/// Keep the running maxima so a later regression cannot reset the clock.
pub(super) fn target_times(points: &mut [Value]) {
    let mut highs: Vec<(Value, Value)> = Vec::new();
    for point in points {
        let score = &point["score"];
        let i = highs.partition_point(|(value, _)| compare_scores(value, score).is_lt());
        if i == highs.len() {
            highs.push((score.clone(), point["elapsed_ms"].clone()));
        }
        point["target_ms"] = highs[i].1.clone();
    }
}

#[test]
fn target_time_keeps_unsaved_improvements_and_does_not_interpolate() {
    let mut points = [
        "-1hard/4soft",
        "0hard/-7soft",
        "0hard/-7soft",
        "0hard/-4soft",
        "0hard/-6soft",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, score)| json!({"elapsed_ms":i*50,"score":score,"saved":i!=1}))
    .collect::<Vec<_>>();
    target_times(&mut points);
    assert_eq!(
        points
            .iter()
            .map(|p| p["target_ms"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [0, 50, 50, 150, 150]
    );
}

fn evaluated(run: &Value) -> bool {
    matches!(run["status"].as_str(), Some("completed" | "incomplete"))
        && run["judged_score"].is_string()
        && run["judged_feasible"].is_boolean()
}

/// Keep the matrix payload independent of plan and trace size. Full score
/// histories are fetched by run id when inspecting an individual search.
fn search_summary(stats: &Value) -> Value {
    let selectors = stats["selectors"].as_array().map(|rows| {
        rows.iter().map(|r| json!({
        "label":r["label"],"accepted":r["moves_accepted"],"rejected":r["moves_acceptor_rejected"],
        "not_doable":r["moves_not_doable"],"ignored":r["moves_forager_ignored"]
    })).collect::<Vec<_>>()
    });
    let phases = stats["phases"].as_array().map(|rows| {
        rows.iter()
            .map(|r| {
                json!({
                    "phase":r["phase_type"], "elapsed_ms":r["elapsed_ms"]
                })
            })
            .collect::<Vec<_>>()
    });
    json!({"first_feasible_ms":stats["first_feasible_ms"],"moves_per_second":stats["moves_per_second"],
        "improvements_per_second":stats["improvements_per_second"],"selectors":selectors,"phases":phases})
}

#[test]
fn search_summary_does_not_invent_zeroes_for_older_runs() {
    let stats = search_summary(&json!({"selectors":[{"moves_accepted":0}]}));
    assert_eq!(stats["selectors"][0]["accepted"], 0);
    assert!(stats["selectors"][0]["rejected"].is_null());
    assert!(stats["phases"].is_null());
    assert!(stats["moves_per_second"].is_null());
    assert!(stats["first_feasible_ms"].is_null());
}

/// Rows arrive newest first. Pair by admission order within a dataset and
/// version, never by finish order or by an assumed random seed.
fn observations(group: &mut [Value], runs: &[Value], repeats: u64) {
    let mut samples = Vec::new();
    for cell in group.iter() {
        let rows = runs
            .iter()
            .rev()
            .filter(|r| cell["run_ids"].as_array().unwrap().contains(&r["id"]));
        samples.push(rows.enumerate().map(|(i, r)| {
            let judged = evaluated(r);
            json!({"run_id":r["id"],"status":r["status"],"repeat":(cell["runs"] == repeats).then_some(i+1),
                "elapsed_ms":r["telemetry"]["elapsed_ms"].as_u64(),
                "seconds":r["config"]["solve"]["seconds"],"cores":r["config"]["solve"]["cores"].as_u64().unwrap_or(1),
                "search":search_summary(&r["telemetry"]),
                "sense":r["config"]["formulation_check"]["sense"],"formulation_check":r["config"]["formulation_check"],
                "score":judged.then_some(&r["judged_score"]), "feasible":judged.then_some(&r["judged_feasible"])})
        }).collect::<Vec<_>>());
    }
    for (profile, cell) in group.iter_mut().enumerate() {
        let mut rows = samples[profile].clone();
        for (i, row) in rows.iter_mut().enumerate() {
            if profile != 0
                && row["repeat"].is_number()
                && let Some(base) = samples[0].get(i)
                && base["repeat"] == row["repeat"]
            {
                row["baseline_run"] = base["run_id"].clone();
                row["matched_budget"] = json!(
                    base["seconds"].is_u64()
                        && base["seconds"] == row["seconds"]
                        && base["cores"] == row["cores"]
                );
                if row["matched_budget"] == true
                    && base["status"] == "completed"
                    && row["status"] == "completed"
                    && let (Some(a), Some(b)) = (base["score"].as_str(), row["score"].as_str())
                {
                    row["delta"] = json!(reported_change(a, b));
                }
            }
            if row["feasible"] != true || row["status"] != "completed" {
                continue;
            }
            let Some(ms) = row["elapsed_ms"].as_u64() else {
                continue;
            };
            let dominated = samples.iter().flatten().any(|other| {
                if other["feasible"] != true || other["status"] != "completed" {
                    return false;
                }
                let Some(time) = other["elapsed_ms"].as_u64() else {
                    return false;
                };
                if time > ms {
                    return false;
                }
                let quality = order(other, row);
                quality.is_lt() || (quality.is_eq() && time < ms)
            });
            row["frontier"] = json!(!dominated);
        }
        if profile != 0 {
            cell["paired"] = difference_spread(
                (0..repeats as usize).map(|i| rows.get(i)?.get("delta")),
                compare_scores,
            );
        }
        cell["samples"] = Value::Array(rows);
    }
}
fn cell(dataset: &Value, profile: &Value, column: usize, runs: &[Value]) -> Value {
    let mut ranked = Vec::new();
    let mut ids = Vec::new();
    let mut elapsed = Vec::new();
    let mut metrics: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    for r in runs.iter().filter(|r| {
        r["dataset"] == *dataset
            && r["profile"] == *profile
            && r["config"]["column"]
                .as_u64()
                .is_none_or(|i| i == column as u64)
    }) {
        ids.push(&r["id"]);
        if !evaluated(r) || r["status"] != "completed" {
            continue;
        }
        ranked.push(
            json!({"run_id":r["id"],"score":r["judged_score"],"feasible":r["judged_feasible"],"sense":r["config"]["formulation_check"]["sense"]}),
        );
        if let Some(ms) = r["telemetry"]["elapsed_ms"].as_f64() {
            elapsed.push(ms);
        }
        for k in r["kpis"].as_array().into_iter().flatten() {
            if let (Some(key), Some(n)) = (k["id"].as_str(), k["value"].as_f64()) {
                metrics.entry(key).or_default().push(n);
            }
        }
    }
    ranked.sort_by(order);
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let kpis = metrics
        .into_iter()
        .map(|(key, v)| (key, (mean(&v) * 1000.).round_ties_even() / 1000.))
        .collect::<BTreeMap<_, _>>();
    let median = (!ranked.is_empty()).then(|| &ranked[(ranked.len() - 1) / 2]["score"]);
    json!({"dataset_id":dataset,"profile_id":profile,"runs":ids.len(),"run_ids":ids,"finished":ranked.len(),"feasible":ranked.iter().filter(|r|r["feasible"]==true).count(),"best":ranked.first(),"median":median,"worst":ranked.last().map(|r|&r["score"]),"mean_elapsed_ms":(!elapsed.is_empty()).then(||mean(&elapsed).round_ties_even() as i64),"kpis":kpis})
}

pub(super) fn summarize(report: &mut Value, runs: &[Value]) {
    let mut statuses = BTreeMap::new();
    let mut waiting = 0;
    let mut errors = Vec::new();
    let mut names = Map::new();
    let mut profiles = Map::new();
    let mut kpis: Vec<Value> = Vec::new();
    for run in runs {
        *statuses
            .entry(run["status"].as_str().unwrap_or("unknown"))
            .or_insert(0usize) += 1;
        if matches!(run["status"].as_str(), Some("completed" | "incomplete"))
            && run["score"].is_string()
            && (!run["judged_score"].is_string() || !run["judged_feasible"].is_boolean())
        {
            if run["judge_error"].is_null() {
                waiting += 1;
            } else {
                errors.push(json!({"run":run["id"],"error":run["judge_error"]}));
            }
        }
        for (map, id, name) in [
            (&mut names, "dataset", "dataset_name"),
            (&mut profiles, "profile", "profile_name"),
        ] {
            if let Some(key) = run[id].as_str() {
                map.insert(key.to_owned(), run[name].as_str().unwrap_or(key).into());
            }
        }
        for k in run["kpis"].as_array().into_iter().flatten() {
            if !kpis.iter().any(|m| m["id"] == k["id"]) {
                kpis.push(json!({"id":k["id"],"label":k["label"],"unit":k["unit"].as_str().unwrap_or_default()}));
            }
        }
    }
    let mut cells = Vec::new();
    let mut places: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
    for d in report["datasets"].as_array().into_iter().flatten() {
        let start = cells.len();
        for (column, p) in report["profiles"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let mut item = cell(d, p, column, runs);
            if let Some(run) = runs.iter().find(|r| r["dataset"] == *d) {
                item["formulation_file"] = run["formulation_file"].clone();
            }
            item["column"] = json!(column);
            item["version"] = report["versions"][column].clone();
            cells.push(item);
        }
        observations(
            &mut cells[start..],
            runs,
            report["repeats"].as_u64().unwrap_or_default(),
        );
        let mut group = cells[start..]
            .iter()
            .filter(|c| !c["best"].is_null())
            .collect::<Vec<_>>();
        group.sort_by(|a, b| order(&a["best"], &b["best"]));
        for (i, c) in group.iter().enumerate() {
            places
                .entry(c["column"].as_u64().unwrap())
                .or_default()
                .push(i + 1);
        }
    }
    let mut ranking = Vec::new();
    for (column, p) in report["profiles"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .enumerate()
    {
        let mine = cells
            .iter()
            .filter(|c| c["column"] == column)
            .collect::<Vec<_>>();
        let total = |key: &str| mine.iter().filter_map(|c| c[key].as_u64()).sum::<u64>();
        let finished = total("finished");
        let feasible = total("feasible");
        let attempts = total("runs");
        let share = if attempts == 0 {
            -1.
        } else {
            feasible as f64 / attempts as f64
        };
        let avg = places.get(&(column as u64)).map(|v| {
            (100. * v.iter().sum::<usize>() as f64 / v.len() as f64).round_ties_even() / 100.
        });
        ranking.push((share,avg.unwrap_or(f64::INFINITY),json!({"column":column,"version":report["versions"][column],"profile_id":p,"profile":profiles.get(p).and_then(Value::as_str).unwrap_or(p),"finished":finished,"feasible":feasible,"runs":attempts,"average_place":avg})));
    }
    ranking.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.total_cmp(&b.1)));
    let ranking = ranking
        .into_iter()
        .enumerate()
        .map(|(i, (_, _, mut r))| {
            r["place"] = json!(i + 1);
            r
        })
        .collect::<Vec<_>>();
    let done = waiting == 0
        && errors.is_empty()
        && !statuses.contains_key("queued")
        && !statuses.contains_key("solving")
        && !runs.is_empty();
    report["done"] = json!(done);
    report["statuses"] = json!(statuses);
    report["awaiting_judge"] = json!(waiting);
    report["judge_errors"] = json!(errors);
    report["cells"] = json!(cells);
    report["ranking"] = json!(ranking);
    report["dataset_names"] = Value::Object(names);
    report["profile_names"] = Value::Object(profiles);
    report["kpis"] = json!(kpis);
}

#[test]
fn paired_differences_count_failed_runs() {
    let mut report = json!({"datasets":["a"],"profiles":["base","trial"],"repeats":5});
    let mut runs = Vec::new();
    for (i, (status, score, seconds)) in [
        ("completed", "3soft", 5),
        ("failed", "", 5),
        ("incomplete", "100soft", 5),
        ("completed", "70soft", 10),
        ("completed", "17soft", 5),
    ]
    .into_iter()
    .enumerate()
    {
        for (profile, state, value, limit) in [
            ("base", "completed", "5soft", 5),
            ("trial", status, score, seconds),
        ] {
            runs.push(
                json!({"id":format!("{profile}{i}"),"dataset":"a","profile":profile,"status":state,
                "config":{"solve":{"seconds":limit}},"judged_score":value,"judged_feasible":true}),
            );
        }
    }
    runs.reverse();
    summarize(&mut report, &runs);
    let trial = &report["cells"][1];
    assert_eq!(
        trial["paired"],
        json!({"planned":5,"matched":2,"minimum":"-2soft","maximum":"12soft","lower_middle":"-2soft","upper_middle":"12soft"})
    );
    assert_eq!(trial["samples"][3]["matched_budget"], false);
    assert_eq!(trial["runs"], 5);
    assert_eq!(trial["feasible"], 3);
    assert_eq!(trial["finished"], 3);
    assert_eq!(trial["samples"][2]["score"], "100soft");
    assert_eq!(trial["samples"][4]["baseline_run"], "base4");
    assert_eq!(trial["samples"][4]["delta"], "12soft");
}

#[test]
fn formulation_direction_controls_place_and_frontier_without_negating_costs() {
    let mut report = json!({"datasets":["a"],"profiles":["base","trial"],"repeats":1});
    let run = |id: &str, score: &str| {
        json!({"id":id,"dataset":"a","profile":id,"status":"completed",
        "judged_score":score,"judged_feasible":true,"telemetry":{"elapsed_ms":10},"config":{"formulation_check":{"sense":"minimize"}}})
    };
    summarize(&mut report, &[run("base", "9.0"), run("trial", "6.0")]);
    assert_eq!(report["ranking"][0]["profile_id"], "trial");
    assert_eq!(report["cells"][0]["samples"][0]["frontier"], false);
    assert_eq!(report["cells"][1]["best"]["score"], "6.0");
}

#[test]
fn frontier_compares_only_timed_feasible_observations_on_the_same_dataset() {
    let run = |id: &str, profile: &str, score: &str, time: Option<u64>, feasible: bool| {
        json!({"id":id,"dataset":"a","profile":profile,"status":"completed",
            "config":{"solve":{"seconds":5}},
            "judged_score":score,"judged_feasible":feasible,"telemetry":{"elapsed_ms":time}})
    };
    let mut report = json!({"datasets":["a","b"],"profiles":["base","trial"],"repeats":3});
    let mut different = run("other", "base", "9999999999999999", Some(1), true);
    different["dataset"] = json!("b");
    let runs = [
        different,
        run("t3", "trial", "9999999999999999", None, true),
        run("b3", "base", "9999999999999999", Some(1), false),
        run("t2", "trial", "9007199254740993", Some(20), true),
        run("b2", "base", "9007199254740992", Some(20), true),
        run("t1", "trial", "10", Some(5), true),
        run("b1", "base", "10", Some(5), true),
    ];
    summarize(&mut report, &runs);
    let base = &report["cells"][0]["samples"];
    let trial = &report["cells"][1]["samples"];
    assert_eq!(base[0]["frontier"], true);
    assert_eq!(trial[0]["frontier"], true);
    assert_eq!(base[1]["frontier"], false);
    assert_eq!(trial[1]["frontier"], true);
    assert_eq!(trial[1]["baseline_run"], "b2");
    assert_eq!(trial[1]["delta"], "1");
    assert!(base[2]["frontier"].is_null());
    assert!(trial[2]["frontier"].is_null());
    assert!(report["cells"][2]["samples"][0]["repeat"].is_null());
}
