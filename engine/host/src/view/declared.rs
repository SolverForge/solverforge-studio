//! Plan views from declared semantics: a model whose project declares where
//! its records are and when they happen (`[semantics]` in
//! `solverforge.app.toml`) is drawn as routes on a map or as a timeline. The
//! generated adapter reads the declared fields from the plan into the plain
//! records below; these functions draw them. Nothing here reads a field by
//! name or computes a time: every value comes from the plan.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::{Broken, Point, Route, Routes, Stop, Timeline, View, blame, break_tone};
use crate::analysis::Analysis;

/// Seconds in a day.
const DAY: i64 = 86_400;
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
/// The timeline tone of a record its late constraint names.
pub const LATE_TONE: &str = "amber";

/// What the plan's times count from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clock {
    /// Seconds from the plan's own zero: days are numbered, not dated.
    Relative,
    /// Seconds since 1970-01-01T00:00, read as local wall-clock time.
    Absolute,
}

/// One record drawn as a stop or a timeline item.
#[derive(Debug, Clone)]
pub struct Record {
    /// Its type as analysis names it (`Visit`).
    pub type_name: String,
    pub id: String,
    pub label: String,
    /// `[lat, lon]` in degrees.
    pub place: Option<[f64; 2]>,
    /// Seconds on the plan's clock.
    pub start: Option<i64>,
    pub end: Option<i64>,
}

/// What records are grouped by: a list owner, or a value of a variable.
#[derive(Debug, Clone)]
pub struct Lane {
    pub type_name: String,
    pub id: String,
    pub label: String,
    /// Where the owner's sequence starts and ends, when it has places.
    pub start: Option<[f64; 2]>,
    pub end: Option<[f64; 2]>,
    /// In list order for a list variable.
    pub items: Vec<Record>,
}

/// A plan read through its declared semantics.
#[derive(Debug, Clone)]
pub struct Plan {
    /// The model's name.
    pub title: String,
    /// What a lane is (`Vehicle`) and what the items are (`visits`).
    pub lane: String,
    pub item: String,
    pub lanes: Vec<Lane>,
    /// Records nothing holds.
    pub open: Vec<Record>,
    pub clock: Clock,
    /// The constraint whose matches mean a record is late.
    pub late: Option<String>,
}

/// Every `(type, id)` a match of `constraint` names, at any level.
fn late_records(analysis: &Analysis, constraint: Option<&str>) -> BTreeSet<(String, String)> {
    let Some(constraint) = constraint else {
        return BTreeSet::new();
    };
    analysis
        .constraints
        .iter()
        .filter(|c| c.name == constraint)
        .flat_map(|c| c.matches.iter())
        .flat_map(|m| m.entities.iter())
        .filter_map(|e| Some((e.type_name.clone(), e.name.id.clone()?)))
        .collect()
}

/// Days since 1970-01-01 of a proleptic Gregorian date.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

fn digits(text: &str) -> Option<i64> {
    (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// Seconds since 1970-01-01T00:00 of a local date-time written
/// `YYYY-MM-DD[T| ]HH:MM[:SS[.fraction]]`, as chrono's `NaiveDateTime`
/// prints it and ISO 8601 writes it.
pub fn seconds(text: &str) -> Option<i64> {
    let text = text.trim();
    let (date, time) = text.split_once(['T', ' '])?;
    let mut d = date.split('-');
    let (year, month, day) = (digits(d.next()?)?, digits(d.next()?)?, digits(d.next()?)?);
    if d.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let days = days_from_civil(year, month, day);
    if civil_from_days(days) != (year, month, day) {
        return None;
    }
    let mut t = time.split(':');
    let hour = digits(t.next()?)?;
    let minute = digits(t.next()?)?;
    let second = match t.next() {
        Some(s) => digits(s.split('.').next()?)?,
        None => 0,
    };
    if t.next().is_some() || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    Some(days * DAY + hour * 3600 + minute * 60 + second)
}

fn clock_label(seconds: i64) -> String {
    let rest = seconds.rem_euclid(DAY);
    format!("{:02}:{:02}", rest / 3600, rest % 3600 / 60)
}

fn day_labels(clock: Clock, day: i64, first_day: i64) -> (String, String) {
    match clock {
        Clock::Relative => (format!("Day {}", day - first_day + 1), String::new()),
        Clock::Absolute => {
            let (_, month, d) = civil_from_days(day);
            (
                WEEKDAYS[(day + 3).rem_euclid(7) as usize].to_string(),
                format!("{d} {}", MONTHS[(month - 1) as usize]),
            )
        }
    }
}

fn time_label(clock: Clock, seconds: i64, first_day: i64) -> String {
    let day = seconds.div_euclid(DAY);
    match clock {
        Clock::Relative => format!("Day {} {}", day - first_day + 1, clock_label(seconds)),
        Clock::Absolute => {
            let (y, m, d) = civil_from_days(day);
            format!("{y:04}-{m:02}-{d:02}T{}", clock_label(seconds))
        }
    }
}

struct Marks {
    broken: BTreeMap<(String, String), Vec<Broken>>,
    late: BTreeSet<(String, String)>,
    late_name: Option<String>,
}

impl Marks {
    fn new(plan: &Plan, analysis: &Analysis) -> Self {
        Self {
            broken: blame(analysis),
            late: late_records(analysis, plan.late.as_deref()),
            late_name: plan.late.clone(),
        }
    }
    fn broken(&self, type_name: &str, id: &str) -> Vec<Broken> {
        self.broken
            .get(&(type_name.to_string(), id.to_string()))
            .cloned()
            .unwrap_or_default()
    }
    fn late(&self, record: &Record) -> bool {
        self.late
            .contains(&(record.type_name.clone(), record.id.clone()))
    }
}

/// The plan as a timeline, one lane per owner, the open records on top.
/// `None` when no record has a time.
fn timeline_of(plan: &Plan, marks: &Marks) -> Option<Timeline> {
    let timed = || {
        plan.lanes
            .iter()
            .flat_map(|l| l.items.iter())
            .chain(plan.open.iter())
            .filter_map(|r| r.start.map(|s| (s, r.end.unwrap_or(s).max(s + 60))))
    };
    let first = timed().map(|(s, _)| s).min()?;
    let last = timed().map(|(_, e)| e).max()?;
    let first_day = first.div_euclid(DAY);
    let origin = first_day * DAY;
    let span_days = ((last - origin + DAY - 1) / DAY).max(1);
    let minute = |t: i64| (t - origin).div_euclid(60);
    let item = |r: &Record| -> Option<Value> {
        let start = r.start?;
        let end = r.end.unwrap_or(start).max(start + 60);
        let broken = marks.broken(&r.type_name, &r.id);
        let late = marks.late(r);
        let mut meta = vec![format!(
            "{}–{}",
            time_label(plan.clock, start, first_day),
            clock_label(end)
        )];
        if late {
            meta.push(format!(
                "late: {}",
                marks.late_name.as_deref().unwrap_or("")
            ));
        }
        if !broken.is_empty() {
            let names: Vec<&str> = broken.iter().map(|b| b.constraint.as_str()).collect();
            meta.push(format!("breaks: {}", names.join("; ")));
        }
        let mut value = json!({
            "id": r.id,
            "startMinute": minute(start),
            "endMinute": minute(end).max(minute(start) + 1),
            "label": r.label,
            "meta": meta.join(" · "),
        });
        if let Some(tone) = break_tone(&broken).or(late.then_some(LATE_TONE)) {
            value["tone"] = json!(tone);
        }
        Some(value)
    };
    let mut lanes = Vec::new();
    let open: Vec<Value> = plan.open.iter().filter_map(item).collect();
    if !open.is_empty() {
        lanes.push(json!({
            "id": "unplanned", "label": "Unplanned", "mode": "detailed",
            "badges": [{"label": format!("{} {}", open.len(), plan.item)}],
            "overlays": [], "items": open,
        }));
    }
    for lane in &plan.lanes {
        let items: Vec<Value> = lane.items.iter().filter_map(item).collect();
        let broken = marks.broken(&lane.type_name, &lane.id);
        lanes.push(json!({
            "id": format!("{}:{}", lane.type_name, lane.id),
            "label": lane.label,
            "mode": "detailed",
            "badges": broken.iter().filter(|b| !b.shared)
                .map(|b| json!({"label": b.constraint, "style": {}})).collect::<Vec<_>>(),
            "broken": broken,
            "overlays": [],
            "items": items,
        }));
    }
    let days: Vec<Value> = (0..span_days)
        .map(|n| {
            let (label, sub) = day_labels(plan.clock, first_day + n, first_day);
            json!({"label": label, "subLabel": sub})
        })
        .collect();
    let day_minutes = DAY / 60;
    let ticks: Vec<Value> = (0..=span_days * day_minutes)
        .step_by(120)
        .map(|m| json!({"minute": m, "label": format!("{:02}:00", (m % day_minutes) / 60)}))
        .collect();
    let start_view = minute(first).max(0);
    Some(Timeline {
        title: format!(
            "{} by {}",
            capitalized(&plan.item),
            plan.lane.to_lowercase()
        ),
        subtitle: subtitle(plan, marks),
        label: plan.lane.clone(),
        model: json!({
            "axis": {"startMinute": 0, "endMinute": span_days * day_minutes, "days": days,
                     "ticks": ticks,
                     "initialViewport": {"startMinute": start_view,
                                         "endMinute": (start_view + 14 * 60).min(span_days * day_minutes)}},
            "lanes": lanes,
        }),
    })
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

fn subtitle(plan: &Plan, marks: &Marks) -> String {
    let held: usize = plan.lanes.iter().map(|l| l.items.len()).sum();
    let mut parts = vec![format!(
        "{held} {} held · {} open",
        plan.item,
        plan.open.len()
    )];
    if let Some(late) = &marks.late_name {
        let count = plan
            .lanes
            .iter()
            .flat_map(|l| l.items.iter())
            .chain(plan.open.iter())
            .filter(|r| marks.late(r))
            .count();
        parts.push(format!("{count} late ({late}), amber"));
    }
    parts.push("red: breaks a hard rule · rose: a medium one".into());
    parts.join(" · ")
}

/// The plan as routes on a map: each lane with records that have places is a
/// route from its start (or first stop) through its stops in order to its
/// end (or last stop). With times, the same plan is a timeline too.
pub fn routes(plan: &Plan, analysis: &Analysis) -> Option<View> {
    let marks = Marks::new(plan, analysis);
    let first_day = plan
        .lanes
        .iter()
        .flat_map(|l| l.items.iter())
        .chain(plan.open.iter())
        .filter_map(|r| r.start)
        .min()
        .map_or(0, |s| s.div_euclid(DAY));
    let stop = |r: &Record| -> Option<Stop> {
        let [lat, lon] = r.place?;
        Some(Stop {
            id: r.id.clone(),
            label: r.label.clone(),
            lat,
            lon,
            arrival: r.start.map(|t| time_label(plan.clock, t, first_day)),
            departure: r.end.map(|t| time_label(plan.clock, t, first_day)),
            broken: marks.broken(&r.type_name, &r.id),
            late: marks.late(r),
        })
    };
    let mut vehicles = Vec::new();
    for lane in &plan.lanes {
        let stops: Vec<Stop> = lane.items.iter().filter_map(stop).collect();
        let first = stops.first().map(|s| [s.lat, s.lon]);
        let last = stops.last().map(|s| [s.lat, s.lon]);
        let (Some(start), Some(end)) = (lane.start.or(first), lane.end.or(last)) else {
            continue;
        };
        let point = |label: &str, [lat, lon]: [f64; 2]| Point {
            label: label.to_string(),
            lat,
            lon,
        };
        let count = stops.len();
        vehicles.push(Route {
            id: lane.id.clone(),
            label: lane.label.clone(),
            color: String::new(),
            start: point(
                if lane.start.is_some() {
                    "Start"
                } else {
                    "First stop"
                },
                start,
            ),
            end: point(
                if lane.end.is_some() {
                    "End"
                } else {
                    "Last stop"
                },
                end,
            ),
            stops,
            path: String::new(),
            spans: Vec::new(),
            gaps: Vec::new(),
            access: Vec::new(),
            stats: vec![format!("{count} {}", plan.item)],
        });
    }
    if vehicles.is_empty() {
        return None;
    }
    let unassigned = plan.open.iter().filter_map(stop).collect();
    Some(View::Routes(Routes {
        title: plan.title.clone(),
        subtitle: subtitle(plan, &marks),
        vehicles,
        unassigned,
        timeline: timeline_of(plan, &marks),
    }))
}

/// The plan as a timeline, one lane per owner or value.
pub fn timeline(plan: &Plan, analysis: &Analysis) -> Option<View> {
    let marks = Marks::new(plan, analysis);
    let mut drawn = timeline_of(plan, &marks)?;
    drawn.title = plan.title.clone();
    Some(View::Timeline(drawn))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{ConstraintReport, EntityReport, MatchReport};
    use crate::model::{EntityName, Level};

    fn record(id: &str, place: Option<[f64; 2]>, start: Option<i64>) -> Record {
        Record {
            type_name: "Visit".into(),
            id: id.into(),
            label: format!("Visit {id}"),
            place,
            start,
            end: start.map(|s| s + 600),
        }
    }

    fn plan(clock: Clock) -> Plan {
        Plan {
            title: "Rounds".into(),
            lane: "Vehicle".into(),
            item: "visits".into(),
            lanes: vec![Lane {
                type_name: "Vehicle".into(),
                id: "v1".into(),
                label: "Van 1".into(),
                start: Some([45.69, 9.67]),
                end: None,
                items: vec![
                    record("a", Some([45.70, 9.65]), Some(8 * 3600)),
                    record("b", Some([45.71, 9.68]), Some(9 * 3600)),
                ],
            }],
            open: vec![record("c", Some([45.72, 9.70]), None)],
            clock,
            late: Some("Late visit".into()),
        }
    }

    fn analysis(late: &[&str]) -> Analysis {
        Analysis {
            score: "0hard/-5soft".into(),
            feasible: true,
            constraints: vec![ConstraintReport {
                name: "Late visit".into(),
                level: Level::Soft,
                weight: 1,
                score: "0hard/-5soft".into(),
                match_count: late.len(),
                matches: late
                    .iter()
                    .map(|id| MatchReport {
                        score: "0hard/-5soft".into(),
                        entities: vec![EntityReport {
                            type_name: "Visit".into(),
                            name: EntityName {
                                id: Some((*id).into()),
                                label: String::new(),
                            },
                        }],
                    })
                    .collect(),
            }],
        }
    }

    #[test]
    fn routes_keep_list_order_and_mark_late_stops() {
        let Some(View::Routes(routes)) = routes(&plan(Clock::Relative), &analysis(&["b"])) else {
            panic!("a plan with places is drawn as routes");
        };
        let van = &routes.vehicles[0];
        assert_eq!(
            van.stops.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            ["a", "b"]
        );
        assert_eq!((van.start.lat, van.start.label.as_str()), (45.69, "Start"));
        assert_eq!((van.end.lat, van.end.label.as_str()), (45.71, "Last stop"));
        assert!(!van.stops[0].late && van.stops[1].late);
        assert_eq!(van.stops[0].arrival.as_deref(), Some("Day 1 08:00"));
        assert_eq!(routes.unassigned[0].id, "c");
        let timeline = routes.timeline.expect("timed records give a timeline");
        let lanes = timeline.model["lanes"].as_array().unwrap();
        assert_eq!(
            lanes[0]["label"], "Van 1",
            "untimed open records draw no lane"
        );
        assert_eq!(lanes[0]["items"][0]["startMinute"], 480);
        assert_eq!(lanes[0]["items"][1]["tone"], LATE_TONE);
        assert!(timeline.model["lanes"][0]["items"][0].get("tone").is_none());
    }

    #[test]
    fn untimed_routes_have_no_timeline() {
        let mut untimed = plan(Clock::Relative);
        for record in untimed.lanes[0].items.iter_mut() {
            record.start = None;
            record.end = None;
        }
        let Some(View::Routes(routes)) = routes(&untimed, &analysis(&[])) else {
            panic!("places alone draw routes");
        };
        assert!(routes.timeline.is_none());
    }

    #[test]
    fn dated_plans_label_days_by_the_calendar() {
        let mut dated = plan(Clock::Absolute);
        let day = seconds("2027-03-01T07:00").unwrap();
        dated.lanes[0].items[0].start = Some(day);
        dated.lanes[0].items[0].end = Some(day + 3600);
        dated.lanes[0].items[1].start = Some(day + 86_400);
        dated.lanes[0].items[1].end = Some(day + 86_400 + 600);
        let Some(View::Timeline(drawn)) = timeline(&dated, &analysis(&[])) else {
            panic!("times draw a timeline");
        };
        let days = drawn.model["axis"]["days"].as_array().unwrap();
        assert_eq!(days.len(), 2);
        assert_eq!(
            (days[0]["label"].as_str(), days[0]["subLabel"].as_str()),
            (Some("Mon"), Some("1 Mar"))
        );
        assert_eq!(drawn.model["lanes"][0]["items"][0]["startMinute"], 420);
    }

    #[test]
    fn local_date_times_parse_as_chrono_and_iso_write_them() {
        let t = seconds("2027-03-01T07:30").unwrap();
        assert_eq!(seconds("2027-03-01 07:30:00"), Some(t));
        assert_eq!(seconds("2027-03-01T07:30:15.250"), Some(t + 15));
        assert_eq!(seconds("2027-02-29T07:30"), None);
        assert_eq!(seconds("07:30"), None);
    }

    #[test]
    fn a_plan_without_places_or_times_draws_nothing_here() {
        let mut bare = plan(Clock::Relative);
        bare.lanes[0].start = None;
        for record in bare.lanes[0].items.iter_mut().chain(bare.open.iter_mut()) {
            record.place = None;
            record.start = None;
        }
        assert!(routes(&bare, &analysis(&[])).is_none());
        assert!(timeline(&bare, &analysis(&[])).is_none());
    }
}
