//! A plan drawn for people, and what a replan changed.
//!
//! The engine draws the view because the model knows its domain: a
//! timeline, routes on a map (with road geometry when the travel was
//! measured), or boards of assignments. `workbench.view` answers that
//! drawing for a run under the settings it was solved with, or for a
//! dataset under its effective settings. `workbench.changes` compares the
//! holders of two views: what stayed, moved, was added, opened or removed.
//! `workbench.fill` ranks the best places for open items and
//! `workbench.fill_apply` writes one placement as a child dataset.

use super::datasets::{Dataset, tags};
use super::*;

mod moves;

/// How long a view or fill may take; a big plan is analyzed with every
/// match read, and fill scores each candidate through the director.
const VIEW_TIMEOUT: Duration = Duration::from_secs(120);

type Holders = std::collections::BTreeMap<String, (String, Option<String>, Option<String>)>;

/// Locate intervals intersecting a reported concurrency peak. Local timestamps
/// in the roster wire format sort chronologically; ends are exclusive.
fn peak_shifts(plan: &Value) -> std::collections::BTreeSet<&str> {
    let mut ids = std::collections::BTreeSet::new();
    for rule in plan["scheduleRules"]["concurrency"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let Some(limit) = rule["max"].as_u64() else {
            continue;
        };
        let mut spans = Vec::new();
        for shift in plan["shifts"].as_array().into_iter().flatten() {
            let matches = |key: &str| {
                let filter = rule[key].as_array().filter(|v| !v.is_empty())?;
                let has = |tag: &Value| {
                    shift["tags"]
                        .as_array()
                        .is_some_and(|tags| tags.contains(tag))
                };
                Some(if rule["matchAll"] == true {
                    filter.iter().all(has)
                } else {
                    filter.iter().any(has)
                })
            };
            if shift["employee"].is_null()
                || matches("withTags") == Some(false)
                || matches("withoutTags") == Some(true)
            {
                continue;
            }
            if let (Some(start), Some(end), Some(id)) = (
                shift["start"].as_str(),
                shift["end"].as_str(),
                shift["id"].as_str(),
            ) {
                spans.push((start, end, id));
            }
        }
        spans.sort_unstable();
        let mut ends: Vec<_> = spans.iter().map(|s| s.1).collect();
        ends.sort_unstable();
        let mut peaks = Vec::new();
        for (i, &(start, _, _)) in spans.iter().enumerate() {
            if rule["from"].as_str().is_some_and(|t| start < t)
                || rule["to"].as_str().is_some_and(|t| start >= t)
            {
                continue;
            }
            let ended = ends.partition_point(|&end| end <= start);
            if (i + 1).saturating_sub(ended) as u64 > limit {
                peaks.push(start);
            }
        }
        for (start, end, id) in spans {
            if peaks
                .get(peaks.partition_point(|&t| t < start))
                .is_some_and(|&t| t < end)
            {
                ids.insert(id);
            }
        }
    }
    ids
}

/// The pinned roster reports employee rules as badges, but puts schedule-wide
/// matches on individual shifts. Keep those distinct from employee violations.
fn roster_rows(view: &mut Value, plan: &Value) {
    let concurrent = std::cell::OnceCell::new();
    let Some(lanes) = view["model"]["lanes"].as_array_mut() else {
        return;
    };
    for lane in lanes {
        let mut groups = std::collections::BTreeMap::new();
        for item in lane["items"].as_array_mut().into_iter().flatten() {
            let level = match item["tone"].as_str() {
                Some("red") => "hard",
                Some("rose") => "medium",
                _ => continue,
            };
            // Only the pinned host's final note describes the match. Tags and
            // other metadata are user data. Preserve the full note for inspection.
            let Some((note, rules)) = item["meta"]
                .as_str()
                .and_then(|s| s.rsplit_once(" · breaks: "))
            else {
                continue;
            };
            if rules.is_empty() {
                continue;
            }
            // A day-bucket justification also includes shifts outside the peak.
            // Keep the host note available without accusing an unrelated row.
            const CONCURRENT: &str = "Concurrent shifts over limit";
            let rules = if rules.split("; ").any(|rule| rule == CONCURRENT)
                && !concurrent
                    .get_or_init(|| peak_shifts(plan))
                    .contains(&item["id"].as_str().unwrap_or_default())
            {
                let remaining = rules
                    .split("; ")
                    .filter(|s| *s != CONCURRENT)
                    .collect::<Vec<_>>()
                    .join("; ");
                if remaining.is_empty() {
                    item["meta"] = json!(format!("{note} · Schedule rule: {CONCURRENT}"));
                    item["tone"] = json!("context");
                    continue;
                }
                item["meta"] = json!(format!(
                    "{note} · Schedule rule: {CONCURRENT} · breaks: {remaining}"
                ));
                remaining
            } else {
                rules.to_owned()
            };
            // The tone is the strongest level for the whole set, not each rule.
            groups
                .entry((level, rules))
                .or_insert_with(Vec::new)
                .push(item["id"].to_owned());
            item["tone"] = json!("conflict");
            item["level"] = json!(level);
        }
        if !groups.is_empty() {
            lane["broken"] = Value::Array(groups.into_iter().map(|((level, constraint), shifts)| {
                json!({"constraint":constraint,"level":level,"shifts":shifts})
            }).collect());
        }
    }
    if let Some((counts, _)) = view["subtitle"]
        .as_str()
        .and_then(|s| s.split_once(" · red: "))
    {
        view["subtitle"] = json!(format!("{counts} · Select a shift to inspect its rules"));
    }
    view["pressure"] = roster_pressure(&view["model"]);
}

/// Three-hour windows count open shifts and employee lanes with an overlap.
/// Overlap describes the drawing, not whether the model permits concurrency.
fn roster_pressure(model: &Value) -> Value {
    let start = model["axis"]["startMinute"].as_i64().unwrap_or_default();
    let days = model["axis"]["days"].as_array().map_or(1, Vec::len);
    let mut windows = vec![[0usize; 2]; days * 8];
    let bucket = |minute: i64| (minute.saturating_sub(start).max(0) / 180) as usize;
    for lane in model["lanes"].as_array().into_iter().flatten() {
        let open = lane["id"] == "open";
        let mut spans = lane["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|item| {
                let a = item["startMinute"].as_i64()?;
                let b = item["endMinute"].as_i64()?;
                (b > a && b > start).then_some((a, b))
            })
            .collect::<Vec<_>>();
        spans.sort_unstable();
        let mut until = start;
        let mut next = 0;
        for (a, b) in spans {
            let end = if open { b } else { b.min(until) };
            until = until.max(b);
            if end <= a.max(start) {
                continue;
            }
            let first = bucket(a).max(next);
            let last = (bucket(end - 1) + 1).min(windows.len());
            if first >= last {
                continue;
            }
            for counts in &mut windows[first..last] {
                counts[usize::from(!open)] += 1;
            }
            if !open {
                next = last;
            }
        }
    }
    Value::Array(
        windows
            .into_iter()
            .map(|[open, overlapping]| json!({"open":open,"overlapping":overlapping}))
            .collect(),
    )
}

#[test]
fn pressure_counts_each_employee_once_per_window_and_keeps_adjacent_shifts_separate() {
    let span = |a, b| json!({"startMinute":a,"endMinute":b});
    let model = json!({"axis":{"days":[{},{}]},"lanes":[
        {"id":"open","items":[span(1430,1450),span(1440,1460)]},
        {"id":"a","items":[span(175,190),span(0,200),span(30,40),span(200,201)]},
        {"id":"b","items":[span(0,180),span(180,360)]}
    ]});
    let result = roster_pressure(&model);
    assert_eq!(result[0]["overlapping"], 1);
    assert_eq!(result[1]["overlapping"], 1);
    assert_eq!(result[2]["overlapping"], 0);
    assert_eq!(result[7]["open"], 1);
    assert_eq!(result[8]["open"], 2);
}

struct Source {
    dataset: Dataset,
    plan: Value,
    run_config: Option<Value>,
    what: String,
    digest: String,
}

/// Every point a routes view draws: starts, stops, ends and open stops.
fn view_places(view: &Value) -> Vec<[f64; 2]> {
    let point = |p: &Value| Some([p["lat"].as_f64()?, p["lon"].as_f64()?]);
    let mut places = Vec::new();
    for vehicle in view["vehicles"].as_array().into_iter().flatten() {
        places.extend(point(&vehicle["start"]));
        for stop in vehicle["stops"].as_array().into_iter().flatten() {
            places.extend(point(stop));
        }
        places.extend(point(&vehicle["end"]));
    }
    for stop in view["unassigned"].as_array().into_iter().flatten() {
        places.extend(point(stop));
    }
    places
}

impl Service {
    fn source_plan(&self, args: &Value) -> Result<Source, ServiceError> {
        let run = args["run"].as_str().filter(|v| !v.is_empty());
        let input = args["dataset"].as_str().filter(|v| !v.is_empty());
        match (run, input) {
            (Some(id), None) => {
                let mut record = run_record(self, id)?;
                let dataset =
                    self.dataset_record(record["dataset"].as_str().unwrap_or_default())?;
                if let Some(time) = args.get("snapshot_ms") {
                    let digest: Option<String> = self.conn.query_row(
                        "SELECT plan_digest FROM wb_run_points WHERE run=?1 AND elapsed_ms=?2 AND plan_digest IS NOT NULL",
                        params![id, time.as_i64()], |r| r.get(0),
                    ).optional()?;
                    record["plan_digest"] = json!(digest.ok_or_else(|| ServiceError::new(
                        "no_snapshot",
                        "No saved plan at that time."
                    ))?);
                }
                let digest = record["plan_digest"].as_str().ok_or_else(|| {
                    ServiceError::new("no_plan", format!("run {id} has no plan yet"))
                })?;
                Ok(Source {
                    dataset,
                    plan: self.artifact_json(digest)?,
                    digest: digest.into(),
                    run_config: Some(record["config"].take()),
                    what: format!("run {id}"),
                })
            }
            (None, Some(id)) => {
                let dataset = self.dataset_record(id)?;
                let plan = self.dataset_plan(self.wb_dataset(id)?.3.as_deref())?;
                let digest = dataset.plan_digest.as_deref().unwrap_or_default().into();
                Ok(Source {
                    dataset,
                    plan,
                    run_config: None,
                    what: format!("dataset {id}"),
                    digest,
                })
            }
            _ => Err(ServiceError::new(
                "one_source",
                "give exactly one of run or dataset",
            )),
        }
    }

    fn inspect_plan(
        &mut self,
        command: &str,
        args: &Value,
        fill: Value,
    ) -> Result<(Dataset, String, String, Value), ServiceError> {
        if args.get("snapshot_ms").is_some()
            && (command != "view" || args["run"].as_str().is_none_or(str::is_empty))
        {
            return Err(ServiceError::new(
                "no_snapshot",
                "Only a run view can select a saved plan.",
            ));
        }
        // Moving through a list draws what is already here and fetches nothing.
        let local = args["local_only"] == true;
        let Source {
            dataset,
            mut plan,
            run_config,
            what,
            digest,
        } = self.source_plan(args)?;
        let move_action = match command {
            "workbench.move_preview" => Some(false),
            "workbench.move_apply" => Some(true),
            _ => None,
        };
        let command = if move_action.is_some() {
            if dataset.model != "employee-scheduling" {
                return Err(invalid_argument("an employee schedule"));
            }
            "view"
        } else {
            command
        };
        // A live run can publish another score before its drawing reaches the client.
        // Match the exact input artifact before route geometry changes its digest.
        let displayed_point = if command == "view"
            && let Some(run) = args["run"].as_str()
        {
            self.conn.query_row(
                "SELECT elapsed_ms, score FROM wb_run_points WHERE run=?1 AND plan_digest=?2
                 AND (?3 IS NULL OR elapsed_ms=?3) ORDER BY elapsed_ms DESC LIMIT 1",
                params![run, digest, args["snapshot_ms"].as_i64()],
                |r| Ok(json!({"elapsed_ms": r.get::<_, i64>(0)?, "score": r.get::<_, String>(1)?})),
            ).optional()?
        } else {
            None
        };
        let model = &dataset.model;
        let desc = described(self, model)?;
        if command == "view" && desc["view"].is_null() {
            return Err(ServiceError::new(
                "no_view",
                format!("model {model} has no plan view"),
            ));
        }
        let exe = engine_for(&self.conn, model)?;
        let mut request = json!({"command":command,"model":model});
        if desc["roads"] == true {
            let mut status = self.roads_status(&dataset.id)?;
            let cache = self
                .roads_cache()
                .ok_or_else(|| ServiceError::new("storage", "no road cache"))?;
            if local {
                if status["cached"] != true || !status["source"]["modes"].is_null() {
                    return Err(ServiceError::new(
                        "roads_required",
                        "Drawing this plan needs roads that are not on this computer",
                    ));
                }
                status["allowed"] = json!(false);
            }
            if command == "view" || roads_due(&plan) {
                Self::require_roads(status["blocked"].as_str())?;
            }
            if status["allowed"] == true {
                self.install_pinned(&cache, &desc, &plan)?;
            }
            request["roads"] = json!({"cache_dir":cache, "offline": status["allowed"] != true});
            if run_config.is_none() && roads_due(&plan) {
                let mut measure = json!({"command":"roads","model":model,"roads":request["roads"]});
                measure["plan"] = plan;
                plan = engine_answer(&exe, &measure, ROADS_TIMEOUT)?["plan"].take();
                if !plan.is_object() {
                    return Err(ServiceError::new("invalid_plan", "Missing measured plan"));
                }
                self.save_measurement(&dataset.id, &plan, &status["source"], Some(&digest))?;
            }
        }
        if command != "edits" {
            let mut config = match (command, run_config) {
                ("view", Some(config)) => config,
                _ => {
                    let (_, _, profile) = self.profile_settings(
                        model,
                        args["profile"].as_str().filter(|p| !p.is_empty()),
                    )?;
                    self.layered(&dataset.id, &profile, &Value::Null, &dataset.config)?
                        .0
                }
            };
            settings::check_weight_names(&desc, &config["weights"])?;
            settings::check_params(&desc, &config["params"])?;
            settings::with_params(&mut plan, &config["params"]);
            request["weights"] = config["weights"].take();
            if command == "fill" {
                settings::apply_solve(&mut request, &config["solve"], false);
            }
        }
        request["plan"] = plan;
        // The engine is part of what draws: a rebuilt model redraws the
        // same plan under a new revision.
        let revision = if command == "edits" {
            digest
        } else {
            hex_digest(format!("{}\0{request}", exe.display()).as_bytes())
        };
        if command == "fill" {
            if let Some(expected) = args.get("expected_revision")
                && expected != revision.as_str()
            {
                return Err(ServiceError::new(
                    "stale",
                    "The plan or settings changed. Rank placements again.",
                ));
            }
            request["fill"] = fill;
        }
        if let Some(apply) = move_action {
            let result = self.review_move(&dataset, args, &revision, request, apply)?;
            return Ok((dataset, what, revision, result));
        }
        if command == "view"
            && desc["roads"] != true
            && desc["view"] == "routes"
            && let Some(cache) = self.roads_cache()
        {
            // A model that measures no travel still draws its routes along
            // roads, under the same download setting as the stock models;
            // without a network its legs are reported, never drawn straight.
            let offline = local || crate::preferences::road_network_block(&self.conn)?.is_some();
            request["roads"] = json!({"cache_dir": cache, "offline": offline});
        }
        let mut answer = engine_answer(&exe, &request, VIEW_TIMEOUT)?;
        if command == "view" && answer["view"]["kind"] == "routes" {
            let mut places = tables::plan_places(&desc, &request["plan"]);
            if places.is_empty() {
                places = view_places(&answer["view"]);
            }
            let cache = self.roads_cache();
            if let Some(cache) = cache {
                answer["view"]["streets"] = streets::layer(&cache, &places).unwrap_or(Value::Null);
            }
        }
        if command == "view"
            && model == "employee-scheduling"
            && answer["view"]["kind"] == "timeline"
        {
            roster_rows(&mut answer["view"], &request["plan"]);
        }
        if command == "view" {
            answer["displayed_point"] = json!(displayed_point);
        }
        Ok((dataset, what, revision, answer))
    }

    fn plan_view(&mut self, args: &Value) -> Result<Value, ServiceError> {
        let (dataset, what, revision, mut answer) = self.inspect_plan("view", args, Value::Null)?;
        let view = answer["view"].take();
        if !matches!(
            view["kind"].as_str(),
            Some("routes" | "assignments" | "timeline")
        ) {
            return Err(ServiceError::new(
                "no_view",
                "No supported drawing returned",
            ));
        }
        Ok(
            json!({"ok":true,"view":view,"source":what,"revision":revision,"model":dataset.model,
            "displayed_point":answer["displayed_point"]}),
        )
    }
    pub(super) fn insight_op(&mut self, op: &str, args: &Value) -> Result<Value, ServiceError> {
        match op {
            "workbench.view" => self.plan_view(args),
            "workbench.move_preview" | "workbench.move_apply" => {
                Ok(self.inspect_plan(op, args, Value::Null)?.3)
            }
            "workbench.changes" => self.changes(args),
            "workbench.fill" => self.fill(args),
            "workbench.edits" => {
                let (_, _, revision, answer) = self.inspect_plan("edits", args, Value::Null)?;
                Ok(json!({"ok":true,"revision":revision,"edits":answer["edits"]}))
            }
            "workbench.fill_apply" => self.fill_apply(args),
            _ => Err(ServiceError::new("unknown_op", op)),
        }
    }
    /// What a solve changed against the plan it replans, or the previous
    /// solve of its dataset: items that stayed, moved, were added, opened
    /// or removed.
    fn changes(&mut self, args: &Value) -> Result<Value, ServiceError> {
        let run = args["run"]
            .as_str()
            .ok_or_else(|| invalid_argument("a run id"))?;
        if args.get("from_ms").is_some() || args.get("to_ms").is_some() {
            let (Some(from), Some(to)) = (args["from_ms"].as_u64(), args["to_ms"].as_u64()) else {
                return Err(invalid_argument("both from_ms and to_ms from saved plans"));
            };
            let before = self.plan_view(&json!({"run":run,"snapshot_ms":from}))?;
            let after = self.plan_view(&json!({"run":run,"snapshot_ms":to}))?;
            let against = json!({"id":run,"from_ms":from,"to_ms":to,
                "from_revision":before["revision"],"to_revision":after["revision"]});
            return Ok(Self::holder_changes(
                against,
                holders(&before["view"]),
                holders(&after["view"]),
            ));
        }
        let record = run_record(self, run)?;
        let dataset = self.dataset_record(record["dataset"].as_str().unwrap_or_default())?;
        let replan = record["source_run"].as_str().map(str::to_owned);
        let against = match replan {
            Some(source) => match run_record(self, &source) {
                Ok(prior) => Some(run_brief(&prior)),
                Err(e) if e.code == "unknown_run" => {
                    return Ok(json!({"ok":true,"against":null,"unavailable_source":source}));
                }
                Err(e) => return Err(e),
            },
            None => match previous_run(self, &record)? {
                Value::Null => None,
                previous => Some(previous),
            },
        };
        let Some(against) = against else {
            return Ok(json!({"ok": true, "against": Value::Null}));
        };
        if record["plan_digest"].is_null() {
            return Ok(json!({"ok": true, "against": null}));
        }
        let described = described(self, &dataset.model)?;
        if described["view"].is_null() {
            return Ok(json!({"ok": true, "against": null}));
        }
        let before = self.view_holders(against["id"].as_str().unwrap_or_default())?;
        let after = self.view_holders(run)?;
        Ok(Self::holder_changes(against, before, after))
    }

    fn holder_changes(against: Value, before: Holders, after: Holders) -> Value {
        let mut result =
            json!({"ok":true,"against":against,"moved":[],"added":[],"opened":[],"removed":[]});
        let mut stayed = 0;
        for (id, (label, to, to_id)) in &after {
            let (kind, entry) = match before.get(id) {
                None => ("added", json!({"id":id,"label":label,"to":to})),
                Some((_, _, from_id)) if from_id == to_id => {
                    stayed += 1;
                    continue;
                }
                Some((_, from, _)) if to_id.is_none() => {
                    ("opened", json!({"id":id,"label":label,"from":from}))
                }
                Some((_, from, from_id)) => (
                    "moved",
                    json!({"id":id,"label":label,"from":from,"to":to,"from_id":from_id,"to_id":to_id}),
                ),
            };
            result[kind].as_array_mut().unwrap().push(entry);
        }
        result["stayed"] = json!(stayed);
        result["removed"] = Value::Array(
            before
                .iter()
                .filter(|(id, _)| !after.contains_key(*id))
                .map(|(id, (label, from, _))| json!({"id":id,"label":label,"from":from}))
                .collect(),
        );
        result
    }
    /// The best places for the open items of a plan, ranked by the score
    /// each reaches, with the constraints each placement changes.
    fn fill(&mut self, args: &Value) -> Result<Value, ServiceError> {
        let top = args
            .get("top")
            .unwrap_or(&json!(5))
            .as_u64()
            .filter(|t| (1..=50).contains(t))
            .ok_or_else(|| {
                ServiceError::new("invalid_top", "top is a whole number from 1 to 50")
            })?;
        let items: Option<Vec<&str>> = match &args["items"] {
            Value::Null => None,
            listed => Some(
                listed
                    .as_array()
                    .ok_or_else(|| {
                        ServiceError::new("invalid_items", "items is a list of item ids")
                    })?
                    .iter()
                    .map(|i| {
                        i.as_str().ok_or_else(|| {
                            ServiceError::new("invalid_items", "items is a list of item ids")
                        })
                    })
                    .collect::<Result<Vec<_>, _>>()?,
            ),
        };

        let (dataset, what, revision, answer) = self.inspect_plan(
            "fill",
            args,
            json!({"items":items.unwrap_or_default(),"top":top}),
        )?;
        Ok(
            json!({"ok":true,"source":what,"dataset_id":dataset.id,"run_id":args["run"],"revision":revision,"items":answer["items"],"issues":answer["issues"]}),
        )
    }
    /// One fill option applied: a child dataset with the plan as placed.
    fn fill_apply(&mut self, args: &Value) -> Result<Value, ServiceError> {
        let item = args["item"]
            .as_str()
            .filter(|i| !i.is_empty())
            .ok_or_else(|| {
                ServiceError::new(
                    "invalid_choice",
                    "give the item id and the value id of a fill option",
                )
            })?;
        let value = args["value"]
            .as_str()
            .filter(|v| !v.is_empty())
            .ok_or_else(|| {
                ServiceError::new(
                    "invalid_choice",
                    "give the item id and the value id of a fill option",
                )
            })?;

        if args["expected_revision"].as_str().is_none_or(str::is_empty) {
            return Err(invalid_argument("the revision from Fill"));
        }
        let (dataset, _, _, answer) =
            self.inspect_plan("fill", args, json!({"apply":{"item":item,"value":value}}))?;
        let child = &answer["plan"];
        if !child.is_object() {
            return Err(ServiceError::new("invalid_choice", "No placement returned"));
        }
        let mut patch = json!([{"op": "fill", "item": item, "value": value}]);
        // Keep the names the ranking showed; ids alone do not say what changed.
        if let Ok((_, _, _, ranked)) =
            self.inspect_plan("fill", args, json!({"items":[item],"top":50}))
        {
            let named = |list: &Value, id: &str| {
                list.as_array()
                    .into_iter()
                    .flatten()
                    .find(|entry| entry["id"] == id)
                    .cloned()
                    .unwrap_or_default()
            };
            let ranked = named(&ranked["items"], item);
            patch[0]["item_label"] = ranked["label"].clone();
            patch[0]["value_label"] = named(&ranked["options"], value)["label"].clone();
        }
        if let Some(run) = args["run"].as_str() {
            patch[0]["from_run"] = json!(run);
        }
        let name = args["name"]
            .as_str()
            .map(str::trim)
            .filter(|n| !n.is_empty());
        let name = name.map_or_else(|| format!("{} (filled)", dataset.name), str::to_string);

        let size = datasets::size_of(&described(self, &dataset.model)?, child);
        let id = self.add_dataset(
            &dataset.model,
            &name,
            child,
            "fill",
            &tags(&dataset.tags)?,
            Some(&dataset.id),
            &dataset.config,
            Some(&patch),
            &size,
            None,
        )?;
        let record = self.dataset_record(&id)?;
        let mut view = self.dataset_view(&record, false)?;
        view["applied"] = json!({"item": item, "value": value});
        Ok(json!({"ok": true, "dataset": view}))
    }
    fn view_holders(&mut self, id: &str) -> Result<Holders, ServiceError> {
        Ok(holders(&self.plan_view(&json!({"run":id}))?["view"]))
    }
}
fn holders(view: &Value) -> Holders {
    let mut result = Holders::new();
    let mut insert = |item: &Value, prefix: &str, owner: Option<&Value>| {
        let id = &item["id"];
        if id.is_null() {
            return;
        }
        let id = id.as_str().map_or_else(|| id.to_string(), str::to_owned);
        let label = item["label"]
            .as_str()
            .filter(|l| !l.is_empty())
            .unwrap_or(&id);
        let name = owner
            .and_then(|lane| lane["label"].as_str())
            .map(str::to_owned);
        let key = owner
            .map(|lane| &lane["id"])
            .filter(|id| !id.is_null())
            .map(|id| id.as_str().map_or_else(|| id.to_string(), str::to_owned))
            .or_else(|| name.clone());
        result.insert(
            format!("{prefix}{id}"),
            (label.to_owned(), name.or_else(|| key.clone()), key),
        );
    };
    let groups = match view["kind"].as_str() {
        Some("assignments") => view["boards"].as_array().map_or(&[][..], Vec::as_slice),
        Some("timeline") => std::slice::from_ref(&view["model"]),
        _ => std::slice::from_ref(view),
    };
    for group in groups {
        let prefix = if view["kind"] == "assignments" {
            format!("{}:", group["title"].as_str().unwrap_or_default())
        } else {
            String::new()
        };
        let (lanes, items) = if view["kind"] == "routes" {
            ("vehicles", "stops")
        } else {
            ("lanes", "items")
        };
        for lane in group[lanes].as_array().into_iter().flatten() {
            let open = view["kind"] == "timeline"
                && matches!(
                    lane["id"].as_str(),
                    Some("open" | "unplanned" | "unscheduled" | "unassigned")
                );
            for item in lane[items].as_array().into_iter().flatten() {
                insert(item, &prefix, (!open).then_some(lane));
            }
        }
        for item in group["unassigned"].as_array().into_iter().flatten() {
            insert(item, &prefix, None);
        }
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_display_names_do_not_hide_an_assignment_change() {
        let roster = |id| {
            holders(
                &json!({"kind":"timeline","model":{"lanes":[{"id":id,"label":"Sam","items":[{"id":"early"}]}]}}),
            )
        };
        let diff = Service::holder_changes(Value::Null, roster("a"), roster("b"));
        assert_eq!(diff["stayed"], 0);
        assert_eq!(diff["moved"][0]["from_id"], "a");
        assert_eq!(diff["moved"][0]["to_id"], "b");
    }

    #[test]
    fn holders_read_the_three_kinds_of_view() {
        let timeline = json!({"kind":"timeline","model":{"lanes":[{"id":"open","label":"Open shifts","items":[{"id":"a"}]}]}});
        assert_eq!(holders(&timeline)["a"].1, None);
        let routes = json!({"kind": "routes", "vehicles": [
            {"label": "van 1", "stops": [{"id": 1, "label": "a"}, {"id": 2, "label": "b"}]},
            {"label": "van 2", "stops": []}],
            "unassigned": [{"id": 3, "label": "c"}]});
        assert_eq!(
            holders(&routes),
            std::collections::BTreeMap::from([
                (
                    "1".into(),
                    ("a".into(), Some("van 1".into()), Some("van 1".into()))
                ),
                (
                    "2".into(),
                    ("b".into(), Some("van 1".into()), Some("van 1".into()))
                ),
                ("3".into(), ("c".into(), None, None)),
            ])
        );
        let boards = json!({"kind": "assignments", "boards": [
            {"title": "Task", "lanes": [{"label": "ada", "items": [{"id": 9, "label": "t9"}]}],
             "unassigned": [{"id": 10, "label": "t10"}]}]});
        assert_eq!(
            holders(&boards),
            std::collections::BTreeMap::from([
                (
                    "Task:9".into(),
                    ("t9".into(), Some("ada".into()), Some("ada".into()))
                ),
                ("Task:10".into(), ("t10".into(), None, None)),
            ])
        );
    }
}
