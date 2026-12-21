//! A custom model's plan view from its declared semantics:
//! `[semantics.<collection>]` in `solverforge.app.toml` (written by
//! `solverforge generate semantics`) says where records are and when they
//! happen. The generated engine reads those fields from the plan into the
//! host's `view::declared` records, which draw routes on a map or a
//! timeline, the views the stock models have. Without semantics the plan
//! stays an assignment board.
//!
//! The project's Rust is never changed; everything here is generated into
//! the engine crate Studio builds over it.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::{CustomError, Project, Record, Variable, refuse, rust_str};

/// What one collection's records are. Mirrors solverforge-cli's
/// `[semantics]` section; an unknown role is refused, not ignored.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::workbench) struct Semantics {
    #[serde(default)]
    pub late: Option<String>,
    #[serde(default)]
    pub place: Option<Place>,
    #[serde(default)]
    pub start_place: Option<Place>,
    #[serde(default)]
    pub end_place: Option<Place>,
    #[serde(default)]
    pub time: Option<Time>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub(in crate::workbench) enum Place {
    Coordinates(Coordinates),
    Reference(Reference),
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::workbench) struct Coordinates {
    pub lat: String,
    pub lon: String,
    pub unit: CoordinateUnit,
}

/// Facts and entities derive `Eq`, so coordinates are integers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::workbench) enum CoordinateUnit {
    /// Degrees × 1,000,000.
    Microdegrees,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::workbench) struct Reference {
    pub via: String,
    pub collection: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::workbench) struct Time {
    #[serde(default)]
    pub arrival: Option<String>,
    #[serde(default)]
    pub start: Option<String>,
    #[serde(default)]
    pub end: Option<String>,
    #[serde(default)]
    pub duration: Option<String>,
    pub unit: Unit,
    #[serde(default)]
    pub epoch: Option<Epoch>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::workbench) enum Unit {
    Seconds,
    Minutes,
    Datetime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::workbench) enum Epoch {
    Relative,
    Unix,
}

/// Reads `[semantics]`; an absent section is no semantics.
pub(super) fn parse(app: &toml::Table) -> Result<BTreeMap<String, Semantics>, CustomError> {
    let Some(section) = app.get("semantics") else {
        return Ok(BTreeMap::new());
    };
    section.clone().try_into().map_err(|e: toml::de::Error| {
        refuse(
            "invalid_semantics",
            format!(
                "solverforge.app.toml [semantics]: {}. Studio reads the roles place, start_place, end_place, time and late (solverforge generate semantics)",
                e.message()
            ),
        )
    })
}

fn invalid(at: &str, message: impl std::fmt::Display) -> CustomError {
    refuse(
        "invalid_semantics",
        format!(
            "semantics.{at}: {message}; fix it with `solverforge generate semantics` and run `solverforge check`"
        ),
    )
}

/// A field of a record, as the project declares it.
struct Field<'a> {
    ty: &'a str,
    optional: bool,
}

fn field<'a>(record: &'a Record, at: &str, name: &str) -> Result<Field<'a>, CustomError> {
    record
        .fields
        .iter()
        .find(|f| f.name == name)
        .map(|f| Field {
            ty: &f.ty,
            optional: f.optional,
        })
        .ok_or_else(|| invalid(at, format!("{} has no field `{name}`", record.type_name)))
}

/// Generated Rust: the record's `name`, in microdegrees, as `Option<f64>`
/// degrees.
fn degrees(record: &Record, at: &str, var: &str, name: &str) -> Result<String, CustomError> {
    let f = field(record, at, name)?;
    if !matches!(f.ty, "i64" | "i32") {
        return Err(invalid(
            at,
            format!(
                "{}.{name} is {}, not i64 or i32 microdegrees",
                record.type_name, f.ty
            ),
        ));
    }
    Ok(if f.optional {
        format!("{var}.{name}.map(|v| v as f64 / 1e6)")
    } else {
        format!("Some({var}.{name} as f64 / 1e6)")
    })
}

const NUMBERS: [&str; 8] = ["i64", "i32", "i16", "u64", "u32", "u16", "usize", "isize"];

/// Generated Rust: the record's `name` as `Option<i64>` seconds.
fn seconds(
    record: &Record,
    at: &str,
    var: &str,
    name: &str,
    unit: Unit,
    duration: bool,
) -> Result<String, CustomError> {
    let f = field(record, at, name)?;
    let scale = match (unit, duration) {
        (Unit::Minutes, _) => Some(60.0),
        (Unit::Seconds, _) | (Unit::Datetime, true) => Some(1.0),
        (Unit::Datetime, false) => None,
    };
    let value = match scale {
        Some(scale) => {
            if !NUMBERS.contains(&f.ty) {
                return Err(invalid(
                    at,
                    format!("{}.{name} is {}, not a number", record.type_name, f.ty),
                ));
            }
            format!("(v as f64 * {scale:?}).round() as i64")
        }
        None => {
            if !matches!(f.ty, "NaiveDateTime" | "chrono::NaiveDateTime" | "String") {
                return Err(invalid(
                    at,
                    format!("{}.{name} is {}, not a date-time", record.type_name, f.ty),
                ));
            }
            return Ok(if f.optional {
                format!("{var}.{name}.as_ref().and_then(|v| declared::seconds(&v.to_string()))")
            } else {
                format!("declared::seconds(&{var}.{name}.to_string())")
            });
        }
    };
    Ok(if f.optional {
        format!("{var}.{name}.map(|v| {value})")
    } else {
        format!("{{ let v = {var}.{name}; Some({value}) }}")
    })
}

struct Gen<'a> {
    project: &'a Project,
    semantics: &'a BTreeMap<String, Semantics>,
    /// Helper functions the view calls, by name.
    helpers: BTreeMap<String, String>,
}

impl<'a> Gen<'a> {
    fn record(&self, plural: &str) -> Result<&'a Record, CustomError> {
        self.project
            .records
            .iter()
            .find(|r| r.plural == plural)
            .ok_or_else(|| invalid(plural, "no fact or entity collection by that name"))
    }

    /// `fn coordinates_<plural>(plan, index) -> Option<[f64; 2]>` for a
    /// collection whose place is coordinates.
    fn coordinates_fn(&mut self, plural: &str, at: &str) -> Result<String, CustomError> {
        let name = format!("coordinates_{plural}");
        if self.helpers.contains_key(&name) {
            return Ok(name);
        }
        let record = self.record(plural)?;
        let Some(Place::Coordinates(c)) = self.semantics.get(plural).and_then(|s| s.place.as_ref())
        else {
            return Err(invalid(
                at,
                format!("semantics.{plural}.place must be coordinates for a reference to reach it"),
            ));
        };
        let lat = degrees(record, &format!("{plural}.place"), "record", &c.lat)?;
        let lon = degrees(record, &format!("{plural}.place"), "record", &c.lon)?;
        self.helpers.insert(
            name.clone(),
            format!(
                "fn {name}(plan: &Plan, index: usize) -> Option<[f64; 2]> {{\n    let record = plan.{plural}.get(index)?;\n    ({lat}).zip({lon}).map(|(lat, lon)| [lat, lon])\n}}\n"
            ),
        );
        Ok(name)
    }

    /// Generated Rust for a place of `var`, a record of `record`.
    fn place(
        &mut self,
        record: &Record,
        at: &str,
        var: &str,
        place: &Place,
    ) -> Result<String, CustomError> {
        match place {
            Place::Coordinates(c) => {
                let lat = degrees(record, at, var, &c.lat)?;
                let lon = degrees(record, at, var, &c.lon)?;
                Ok(format!("({lat}).zip({lon}).map(|(lat, lon)| [lat, lon])"))
            }
            Place::Reference(r) => {
                let target = self.record(&r.collection)?;
                let lookup = self.coordinates_fn(&r.collection, at)?;
                let f = field(record, at, &r.via)?;
                let index = if f.ty == "usize" {
                    if f.optional {
                        format!("{var}.{}", r.via)
                    } else {
                        format!("Some({var}.{})", r.via)
                    }
                } else {
                    let id = target.id_field.as_ref().ok_or_else(|| {
                        invalid(
                            at,
                            format!(
                                "{}.{} is not an index and {} has no #[planning_id] to match",
                                record.type_name, r.via, target.type_name
                            ),
                        )
                    })?;
                    if f.optional {
                        format!(
                            "{var}.{via}.as_ref().and_then(|key| plan.{tp}.iter().position(|t| &t.{id} == key))",
                            via = r.via,
                            tp = target.plural
                        )
                    } else {
                        format!(
                            "plan.{tp}.iter().position(|t| t.{id} == {var}.{via})",
                            via = r.via,
                            tp = target.plural
                        )
                    }
                };
                Ok(format!("({index}).and_then(|j| {lookup}(plan, j))"))
            }
        }
    }

    /// `fn record_<plural>(plan, index) -> declared::Record`.
    fn record_fn(&mut self, plural: &str) -> Result<String, CustomError> {
        let name = format!("record_{plural}");
        if self.helpers.contains_key(&name) {
            return Ok(name);
        }
        let record = self.record(plural)?;
        let declared = self.semantics.get(plural).cloned().unwrap_or_default();
        let place = match &declared.place {
            Some(p) => self.place(record, &format!("{plural}.place"), "record", p)?,
            None => "None".into(),
        };
        let (start, end) = match &declared.time {
            None => ("None".to_string(), "None".to_string()),
            Some(time) => {
                let at = format!("{plural}.time");
                let first = time
                    .start
                    .as_ref()
                    .or(time.arrival.as_ref())
                    .ok_or_else(|| invalid(&at, "declare `arrival` or `start`"))?;
                let start = seconds(record, &at, "record", first, time.unit, false)?;
                let end = match (&time.end, &time.duration) {
                    (Some(end), None) => seconds(record, &at, "record", end, time.unit, false)?,
                    (None, Some(duration)) => format!(
                        "start.zip({}).map(|(s, d)| s + d)",
                        seconds(record, &at, "record", duration, time.unit, true)?
                    ),
                    (None, None) => "None".into(),
                    (Some(_), Some(_)) => {
                        return Err(invalid(&at, "declare `end` or `duration`, not both"));
                    }
                };
                (start, end)
            }
        };
        self.helpers.insert(
            name.clone(),
            format!(
                "fn {name}(plan: &Plan, index: usize) -> declared::Record {{\n    let record = &plan.{plural}[index];\n    let name = fill::name_of::<Custom>(plan, {ty}, index);\n    let start: Option<i64> = {start};\n    let end: Option<i64> = {end};\n    let _ = record;\n    declared::Record {{\n        type_name: {ty}.into(),\n        id: name.id.unwrap_or_else(|| name.label.clone()),\n        label: name.label,\n        place: {place},\n        start,\n        end,\n    }}\n}}\n",
                ty = rust_str(&record.type_name),
            ),
        );
        Ok(name)
    }

    fn clock(&self, plural: &str) -> &'static str {
        match self.semantics.get(plural).and_then(|s| s.time.as_ref()) {
            Some(t) if t.unit == Unit::Datetime || t.epoch == Some(Epoch::Unix) => {
                "declared::Clock::Absolute"
            }
            _ => "declared::Clock::Relative",
        }
    }

    fn late(&self, plural: &str) -> Result<String, CustomError> {
        let Some(late) = self.semantics.get(plural).and_then(|s| s.late.as_ref()) else {
            return Ok("None".into());
        };
        let constraint = self
            .project
            .constraints
            .iter()
            .find(|c| &c.module == late || &c.name == late)
            .ok_or_else(|| invalid(&format!("{plural}.late"), format!("no constraint `{late}`")))?;
        Ok(format!("Some({}.into())", rust_str(&constraint.name)))
    }

    fn has(&self, plural: &str, what: fn(&Semantics) -> bool) -> bool {
        self.semantics.get(plural).is_some_and(what)
    }

    /// A list variable drawn as routes (`places`) or a timeline.
    fn list(&mut self, var: &Variable, kind: &str) -> Result<String, CustomError> {
        let owner = &var.entity;
        let target = var.target.as_ref().expect("lists name their elements");
        let item = self.record_fn(&target.plural)?;
        let owner_semantics = self
            .semantics
            .get(&owner.plural)
            .cloned()
            .unwrap_or_default();
        let at = |role: &str| format!("{}.{role}", owner.plural);
        let start = match &owner_semantics.start_place {
            Some(p) => self.place(owner, &at("start_place"), "owner", p)?,
            None => "None".into(),
        };
        let end = match &owner_semantics.end_place {
            Some(p) => self.place(owner, &at("end_place"), "owner", p)?,
            None => "None".into(),
        };
        Ok(format!(
            "        let mut placed = vec![false; plan.{tp}.len()];\n        let mut lanes = Vec::new();\n        for (o, owner) in plan.{op}.iter().enumerate() {{\n            let name = fill::name_of::<Self>(plan, {ot}, o);\n            let mut items = Vec::new();\n            for &i in &owner.{field} {{\n                if let Some(seen) = placed.get_mut(i) {{\n                    *seen = true;\n                }}\n                if i < plan.{tp}.len() {{\n                    items.push({item}(plan, i));\n                }}\n            }}\n            lanes.push(declared::Lane {{\n                type_name: {ot}.into(),\n                id: name.id.unwrap_or_else(|| name.label.clone()),\n                label: name.label,\n                start: {start},\n                end: {end},\n                items,\n            }});\n        }}\n        let open = (0..plan.{tp}.len()).filter(|&i| !placed[i]).map(|i| {item}(plan, i)).collect();\n        let drawn = declared::Plan {{\n            title: Self::name().into(),\n            lane: {ot}.into(),\n            item: {items}.into(),\n            lanes,\n            open,\n            clock: {clock},\n            late: {late},\n        }};\n        declared::{kind}(&drawn, analysis).or_else(|| view::assignments::<Self>(plan, analysis, &lists()))",
            tp = target.plural,
            op = owner.plural,
            ot = rust_str(&owner.type_name),
            field = var.field,
            items = rust_str(&target.plural),
            clock = self.clock(&target.plural),
            late = self.late(&target.plural)?,
        ))
    }

    /// A scalar variable over a fact collection drawn as a timeline, one
    /// lane per value.
    fn scalar(&mut self, var: &Variable) -> Result<String, CustomError> {
        let entity = &var.entity;
        let values = var.target.as_ref().expect("checked by the caller");
        let item = self.record_fn(&entity.plural)?;
        let f = field(entity, &format!("{}.time", entity.plural), &var.field)?;
        let value = if f.optional {
            format!("record.{}", var.field)
        } else {
            format!("Some(record.{})", var.field)
        };
        Ok(format!(
            "        let mut lanes: Vec<declared::Lane> = (0..plan.{vp}.len())\n            .map(|j| {{\n                let name = fill::name_of::<Self>(plan, {vt}, j);\n                declared::Lane {{\n                    type_name: {vt}.into(),\n                    id: name.id.unwrap_or_else(|| name.label.clone()),\n                    label: name.label,\n                    start: None,\n                    end: None,\n                    items: Vec::new(),\n                }}\n            }})\n            .collect();\n        let mut open = Vec::new();\n        for (i, record) in plan.{ep}.iter().enumerate() {{\n            match {value} {{\n                Some(j) if j < lanes.len() => lanes[j].items.push({item}(plan, i)),\n                _ => open.push({item}(plan, i)),\n            }}\n        }}\n        let drawn = declared::Plan {{\n            title: Self::name().into(),\n            lane: {vt}.into(),\n            item: {items}.into(),\n            lanes,\n            open,\n            clock: {clock},\n            late: {late},\n        }};\n        declared::timeline(&drawn, analysis).or_else(|| view::assignments::<Self>(plan, analysis, &lists()))",
            vp = values.plural,
            vt = rust_str(&values.type_name),
            ep = entity.plural,
            items = rust_str(&entity.plural),
            clock = self.clock(&entity.plural),
            late = self.late(&entity.plural)?,
        ))
    }
}

/// The engine's plan view: `(view_kind, view body, helper functions)`.
/// Routes when a list's elements have places, else a timeline when a list's
/// elements or a scalar variable's entities have times, else the board.
pub(super) fn render(project: &Project) -> Result<(String, String, String), CustomError> {
    let mut emit = Gen {
        project,
        semantics: &project.semantics,
        helpers: BTreeMap::new(),
    };
    for (plural, declared) in &project.semantics {
        emit.record(plural)?;
        // Every declaration is read, so a wrong one fails the build
        // instead of drawing a board in silence.
        emit.record_fn(plural)?;
        if declared.start_place.is_some() || declared.end_place.is_some() {
            let owns_list = project
                .variables
                .iter()
                .any(|v| v.list && &v.entity.plural == plural);
            if !owns_list {
                return Err(invalid(
                    plural,
                    "start_place and end_place belong to an entity that owns a list variable",
                ));
            }
        }
        if let Some(late) = &declared.late {
            emit.late(plural).map_err(|_| {
                invalid(&format!("{plural}.late"), format!("no constraint `{late}`"))
            })?;
        }
    }
    let lists: Vec<&Variable> = project.variables.iter().filter(|v| v.list).collect();
    let chosen =
        if let Some(var) = lists.iter().find(|v| {
            emit.has(
                &v.target.as_ref().expect("lists name their elements").plural,
                |s| s.place.is_some(),
            )
        }) {
            Some(("routes", emit.list(var, "routes")?))
        } else if let Some(var) = lists.iter().find(|v| {
            emit.has(
                &v.target.as_ref().expect("lists name their elements").plural,
                |s| s.time.is_some(),
            )
        }) {
            Some(("timeline", emit.list(var, "timeline")?))
        } else if let Some(var) = project.variables.iter().find(|v| {
            !v.list && v.target.is_some() && emit.has(&v.entity.plural, |s| s.time.is_some())
        }) {
            Some(("timeline", emit.scalar(var)?))
        } else {
            None
        };
    let helpers = emit.helpers.into_values().collect::<Vec<_>>().join("\n");
    Ok(match chosen {
        Some((kind, body)) => (kind.to_string(), body, helpers),
        None => (
            "assignments".into(),
            "        view::assignments::<Self>(plan, analysis, &lists())".into(),
            helpers,
        ),
    })
}
