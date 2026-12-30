//! Workbench datasets: created from a demo, an inline plan or
//! a file; checked without storing anything; listed and searched; renamed
//! and retagged; patched into children by id-addressed operations, the
//! model's own edits or a run's plan; deleted with their runs. A dataset
//! changes in place only before any run used it.

use super::*;

/// Largest dataset file read.
pub(super) const MAX_DATASET_BYTES: u64 = 200 * 1024 * 1024;

/// One stored dataset row, JSON columns parsed.
pub(super) struct Dataset {
    pub id: String,
    pub model: String,
    pub name: String,
    pub tags: Value,
    pub held_out: bool,
    pub held_out_runs: u64,
    pub config: Value,
    pub plan_digest: Option<String>,
    pub parent: Option<String>,
    pub demo: Option<String>,
    pub origin: String,
    pub size: Option<Value>,
    pub patch: Value,
    pub created_at: String,
}

const DATASET_COLUMNS: &str = "id, model, name, tags, settings, plan_digest, parent, demo, origin, size, patch, created_at, held_out, held_out_runs";

pub(super) fn parse(text: Option<String>, fallback: Value) -> Value {
    text.and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(fallback)
}

fn dataset_row(r: &rusqlite::Row) -> rusqlite::Result<Dataset> {
    Ok(Dataset {
        id: r.get(0)?,
        model: r.get(1)?,
        name: r.get(2)?,
        tags: parse(r.get(3)?, json!([])),
        config: parse(r.get(4)?, json!({})),
        plan_digest: r.get(5)?,
        parent: r.get(6)?,
        demo: r.get(7)?,
        origin: r.get(8)?,
        size: r
            .get::<_, Option<String>>(9)?
            .and_then(|s| serde_json::from_str(&s).ok()),
        patch: parse(r.get(10)?, Value::Null),
        created_at: r.get(11)?,
        held_out: r.get(12)?,
        held_out_runs: r.get(13)?,
    })
}

/// Tags are short strings, kept sorted and once each.
pub(super) fn tags(value: &Value) -> Result<Vec<String>, ServiceError> {
    let invalid = || ServiceError::new("invalid_tags", "tags are short strings");
    match value {
        Value::Null => Ok(Vec::new()),
        Value::Array(items) => {
            let mut out: Vec<String> = items
                .iter()
                .map(|t| {
                    t.as_str()
                        .filter(|t| !t.is_empty() && t.chars().count() <= 64)
                        .map(str::to_string)
                        .ok_or_else(invalid)
                })
                .collect::<Result<_, _>>()?;
            out.sort();
            out.dedup();
            Ok(out)
        }
        _ => Err(invalid()),
    }
}

/// A wire key read as words: `visitGroups` → `visit groups`.
fn words(key: &str) -> String {
    let mut out = String::new();
    let mut previous: Option<char> = None;
    for c in key.chars() {
        if c.is_ascii_uppercase()
            && previous.is_some_and(|p| p.is_ascii_lowercase() || p.is_ascii_digit())
        {
            out.push(' ');
        }
        out.push(c);
        previous = Some(c);
    }
    out.replace('_', " ").to_lowercase()
}

/// The word for one of a plain English plural: activities → activity.
fn singular(label: &str) -> String {
    let (head, last) = match label.rsplit_once(' ') {
        Some((head, last)) => (Some(head), last),
        None => (None, label),
    };
    let one = if last.ends_with("ies") && last.len() > 3 {
        format!("{}y", &last[..last.len() - 3])
    } else if ["ches", "shes", "sses", "xes"]
        .iter()
        .any(|s| last.ends_with(s))
    {
        last[..last.len() - 2].to_string()
    } else if last.ends_with('s') && !last.ends_with("ss") {
        last[..last.len() - 1].to_string()
    } else {
        last.to_string()
    };
    match head {
        Some(head) => format!("{head} {one}"),
        None => one,
    }
}

/// Items at `list` or `list.nested` (summed over the outer list).
fn count(plan: &Value, path: &str) -> usize {
    let (outer, inner) = path.split_once('.').unwrap_or((path, ""));
    let Some(items) = plan[outer].as_array() else {
        return 0;
    };
    if inner.is_empty() {
        return items.len();
    }
    items
        .iter()
        .filter_map(|item| item[inner].as_array())
        .map(Vec::len)
        .sum()
}

/// How big a plan is, in the model's words: `[{label, one, count}]`.
pub(super) fn size_of(described: &Value, plan: &Value) -> Value {
    let Some(fields) = plan.as_object() else {
        return json!([]);
    };
    let declared = described["size"].as_array().filter(|s| !s.is_empty());
    let size: Vec<Value> = match declared {
        Some(declared) => declared
            .iter()
            .map(|f| {
                let label = f["label"].as_str().unwrap_or_default();
                json!({
                    "label": label,
                    "one": f["one"].as_str().map_or_else(|| singular(label), str::to_string),
                    "count": count(plan, f["path"].as_str().unwrap_or_default()),
                })
            })
            .collect(),
        None => fields
            .iter()
            .filter_map(|(key, value)| {
                let items = value.as_array().filter(|a| !a.is_empty())?;
                let label = words(key);
                Some(json!({"label": label, "one": singular(&label), "count": items.len()}))
            })
            .collect(),
    };
    Value::Array(size)
}

/// Each demo with a name and summary; an older engine lists bare ids.
pub(super) fn demo_info(described: &Value) -> Value {
    if described["demo_info"]
        .as_array()
        .is_some_and(|i| !i.is_empty())
    {
        return described["demo_info"].clone();
    }
    Value::Array(
        described["demos"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|d| json!({"id": d, "name": demo_name(d), "summary": ""}))
            .collect(),
    )
}

/// "large_month" → "Large month demo".
fn demo_name(id: &str) -> String {
    let text = id.replace('_', " ").to_lowercase();
    let mut chars = text.chars();
    let first = chars
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_default();
    format!("{first}{} demo", chars.as_str())
}

/// Engine refusals that mean the model cannot read the plan.
const UNREADABLE: [&str; 3] = ["invalid_plan", "invalid_dataset", "missing_plan"];

impl Dataset {
    fn edit_token(&self) -> String {
        hex_digest(
            json!([
                self.id,
                self.plan_digest,
                self.name,
                self.tags,
                self.held_out
            ])
            .to_string()
            .as_bytes(),
        )
    }
}

impl Service {
    fn deletion_token(&self, dataset: &Dataset) -> Result<String, ServiceError> {
        // A count cannot distinguish two different sets of affected records.
        let mut stmt = self.conn.prepare(
            "SELECT json_array('run',id,status,judged_score,judge_error,plan_digest) FROM wb_runs WHERE dataset=?1
             UNION ALL SELECT json_array('child',id,plan_digest) FROM wb_datasets WHERE parent=?1
             UNION ALL SELECT json_array('selection',experiment,held,revision) FROM experiment_input WHERE dataset=?1 ORDER BY 1",
        )?;
        let affected = stmt
            .query_map([&dataset.id], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(hex_digest(
            json!([
                "delete",
                dataset.edit_token(),
                affected,
                self.dependent_records("dataset", &dataset.id)?
            ])
            .to_string()
            .as_bytes(),
        ))
    }

    pub(super) fn dataset_record(&self, id: &str) -> Result<Dataset, ServiceError> {
        self.conn
            .query_row(
                &format!("SELECT {DATASET_COLUMNS} FROM wb_datasets WHERE id=?1"),
                params![id],
                dataset_row,
            )
            .optional()?
            .ok_or_else(|| {
                ServiceError::new("unknown_dataset", format!("no dataset has id {id:?}"))
            })
    }

    /// A plan as an artifact: stored by digest, referenced by rows.
    pub(super) fn put_plan(&self, plan: &Value) -> Result<String, ServiceError> {
        let bytes =
            serde_json::to_vec(plan).map_err(|e| ServiceError::new("storage", e.to_string()))?;
        self.put_input_bytes(&bytes)
    }

    fn put_input_bytes(&self, bytes: &[u8]) -> Result<String, ServiceError> {
        let digest = self
            .artifacts
            .put(bytes)
            .map_err(|e| ServiceError::new("storage", e.to_string()))?;
        self.conn.execute(
            "INSERT OR IGNORE INTO artifacts VALUES (?1, ?2, ?3)",
            params![digest, bytes.len(), now()],
        )?;
        Ok(digest)
    }

    /// Stores a new dataset and answers with its id.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn add_dataset(
        &self,
        model: &str,
        name: &str,
        plan: &Value,
        origin: &str,
        tags: &[String],
        parent: Option<&str>,
        config: &Value,
        patch: Option<&Value>,
        size: &Value,
        demo: Option<&str>,
    ) -> Result<String, ServiceError> {
        let id = studio_project::DatasetId::generate().0;
        let digest = self.put_plan(plan)?;
        self.conn.execute(
            "INSERT INTO wb_datasets (id, model, name, tags, settings, plan_digest, parent, demo,
                                      origin, size, patch, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                id,
                model,
                name,
                json!(tags).to_string(),
                config.to_string(),
                digest,
                parent,
                demo,
                origin,
                size.to_string(),
                patch.map(Value::to_string),
                now()
            ],
        )?;
        if origin == "demo"
            && let Some(demo) = demo
        {
            self.conn.execute(
                "INSERT OR IGNORE INTO wb_demos_made (model, demo) VALUES (?1, ?2)",
                params![model, demo],
            )?;
        }
        Ok(id)
    }

    /// What a dataset shows of itself; its plan only when asked for.
    pub(super) fn dataset_view(
        &mut self,
        dataset: &Dataset,
        with_plan: bool,
    ) -> Result<Value, ServiceError> {
        let parent_name: Option<String> = match &dataset.parent {
            Some(parent) => self
                .conn
                .query_row(
                    "SELECT name FROM wb_datasets WHERE id=?1",
                    params![parent],
                    |r| r.get(0),
                )
                .optional()?,
            None => None,
        };
        let plan = match (&dataset.size, with_plan) {
            (Some(_), false) => Value::Null,
            _ => self.dataset_plan(dataset.plan_digest.as_deref())?,
        };
        let size = match &dataset.size {
            Some(size) => size.clone(),
            None => {
                // Datasets stored before sizes were kept: count once, keep it.
                let size = size_of(&described(self, &dataset.model)?, &plan);
                self.conn.execute(
                    "UPDATE wb_datasets SET size=?1 WHERE id=?2",
                    params![size.to_string(), dataset.id],
                )?;
                size
            }
        };
        let mut view = json!({
            "id": dataset.id,
            "revision": dataset.plan_digest,
            "edit_token": dataset.edit_token(),
            "model_id": dataset.model,
            "name": dataset.name,
            "tags": dataset.tags,
            "held_out": dataset.held_out,
            "held_out_runs": dataset.held_out_runs,
            "origin": dataset.origin,
            "parent_id": dataset.parent,
            "parent_name": parent_name,
            "config": dataset.config,
            "created_at": dataset.created_at,
            "demo": dataset.demo,
            "size": size,
        });
        if with_plan {
            if let Some(matrix) = plan["travelMatrix"].as_object() {
                // Which travel the plan runs on: measured along the roads, or
                // the dataset's own.
                view["travel"] = json!(if matrix.get("source").and_then(Value::as_str)
                    == Some("roads")
                {
                    "roads"
                } else {
                    "dataset"
                });
            }
            view["plan"] = plan;
        }
        if !dataset.patch.is_null() {
            view["patch"] = dataset.patch.clone();
        }
        Ok(view)
    }

    /// Where a dataset comes from, root first, and what was made from it.
    pub(super) fn lineage(&self, id: &str) -> Result<Value, ServiceError> {
        let entry = |d: &Dataset| json!({"id": d.id, "name": d.name, "origin": d.origin, "created_at": d.created_at});
        let mut chain = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut current = self.dataset_record(id).ok();
        while let Some(dataset) = current {
            if !seen.insert(dataset.id.clone()) {
                break;
            }
            chain.push(entry(&dataset));
            current = dataset
                .parent
                .as_deref()
                .and_then(|p| self.dataset_record(p).ok());
        }
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {DATASET_COLUMNS} FROM wb_datasets WHERE parent=?1 ORDER BY created_at, rowid"
        ))?;
        let children: Vec<Value> = stmt
            .query_map(params![id], dataset_row)?
            .map(|d| d.map(|d| entry(&d)))
            .collect::<Result<_, _>>()?;
        let ancestors: Vec<Value> = chain.into_iter().skip(1).rev().collect();
        Ok(json!({"ancestors": ancestors, "children": children}))
    }

    pub(super) fn service_dir(&self) -> Option<PathBuf> {
        Some(Path::new(self.conn.path()?).parent()?.to_path_buf())
    }

    /// A JSON file the user pointed at, guarded and size-limited.
    pub(super) fn read_json(&self, path: &str) -> Result<Value, ServiceError> {
        Ok(self.read_import(path)?.0)
    }

    fn read_import(&self, path: &str) -> Result<(Value, Vec<u8>), ServiceError> {
        let real = guards::read(path, self.service_dir().as_deref())?;
        let bytes = std::fs::metadata(&real).map(|m| m.len()).unwrap_or(0);
        if bytes > MAX_DATASET_BYTES {
            return Err(ServiceError::new(
                "too_large",
                format!(
                    "{} is larger than {} MB",
                    real.display(),
                    MAX_DATASET_BYTES / (1024 * 1024)
                ),
            ));
        }
        let text =
            std::fs::read(&real).map_err(|e| ServiceError::new("not_found", e.to_string()))?;
        serde_json::from_slice(&text)
            .map(|value| (value, text))
            .map_err(|e| {
                ServiceError::new(
                    "invalid_json",
                    format!("{} is not valid JSON: {e}", real.display()),
                )
            })
    }

    /// Writes `value` as indented JSON to a guarded path.
    pub(super) fn write_json(&self, path: &str, value: &Value) -> Result<String, ServiceError> {
        let real = guards::write(path, self.service_dir().as_deref())?;
        let text = serde_json::to_vec_pretty(value)
            .map_err(|e| ServiceError::new("storage", e.to_string()))?;
        std::fs::write(&real, text)
            .map_err(|e| ServiceError::new("invalid_path", e.to_string()))?;
        Ok(real.display().to_string())
    }

    /// The model's demo `demo` (its first when empty) as a new dataset.
    pub(super) fn dataset_from_demo(
        &self,
        described: &Value,
        demo: Option<&str>,
        name: &str,
        tags: &[String],
        config: &Value,
    ) -> Result<String, ServiceError> {
        let model = described["model"]
            .as_str()
            .ok_or_else(|| invalid_argument("model id"))?;
        let exe = engine_for(&self.conn, model)?;
        let answer = engine_answer(
            &exe,
            &json!({"command": "demo", "model": model, "demo": demo.filter(|d| !d.is_empty())}),
            DESCRIBE_TIMEOUT,
        )?;
        let id = answer["id"].as_str().unwrap_or_default().to_string();
        let named = demo_info(described)
            .as_array()
            .into_iter()
            .flatten()
            .find(|d| d["id"].as_str() == Some(id.as_str()))
            .and_then(|d| d["name"].as_str().map(str::to_string));
        let name = if name.is_empty() {
            named.unwrap_or_else(|| demo_name(&id))
        } else {
            name.to_string()
        };
        let plan = &answer["plan"];
        let size = size_of(described, plan);
        self.add_dataset(
            model,
            &name,
            plan,
            "demo",
            tags,
            None,
            config,
            None,
            &size,
            Some(&id),
        )
    }

    // Bind the reviewed data and the model's verdict. The file may change
    // while the user is reading the report, even without a score change.
    fn preview_plan(
        &mut self,
        model: &str,
        plan: &Value,
        source: Option<&[u8]>,
    ) -> Result<Value, ServiceError> {
        let mut report = self.check_plan(model, plan)?;
        if report["valid"] == true {
            let bytes = serde_json::to_vec(&(model, plan, &report, source.map(hex_digest)))
                .map_err(|e| ServiceError::new("invalid_plan", e.to_string()))?;
            report["check_digest"] = json!(hex_digest(&bytes));
        }
        Ok(report)
    }

    /// What tells one input from another in a list: its contents, where it
    /// came from and what uses it. Nothing here reads the plan, so listing a
    /// held-out dataset never counts as opening it.
    pub(super) fn dataset_facts(&self, id: &str) -> Result<Value, ServiceError> {
        let mut linked = self.conn.prepare_cached(
            "SELECT l.problem,(SELECT name FROM problem_revisions WHERE problem=l.problem ORDER BY revision DESC LIMIT 1)
             FROM problem_dataset l JOIN problems p ON p.id=l.problem WHERE l.target=?1 AND NOT p.archived ORDER BY 2",
        )?;
        let problems = linked
            .query_map([id], |r| {
                Ok(json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,Option<String>>(1)?}))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut facts = self.conn.prepare_cached(
            "SELECT d.size,d.held_out,h.ordinal,
                    (SELECT name FROM wb_datasets WHERE id=d.parent),
                    (SELECT i.filename FROM revision_import i JOIN dataset_revision v ON v.id=i.revision
                     WHERE v.dataset=d.id ORDER BY v.ordinal LIMIT 1),
                    (SELECT count(*) FROM wb_runs WHERE dataset=d.id),d.parent,d.origin='demo'
             FROM wb_datasets d LEFT JOIN dataset_head h ON h.dataset=d.id WHERE d.id=?1",
        )?;
        let edit = self.dataset_record(id)?.edit_token();
        Ok(facts.query_row([id], |r| {
            Ok(json!({
                "edit_token":edit,"size":parse(r.get(0)?,Value::Null),"held_out":r.get::<_,bool>(1)?,
                "revision":r.get::<_,Option<i64>>(2)?,"parent_name":r.get::<_,Option<String>>(3)?,
                "filename":r.get::<_,Option<String>>(4)?,"runs":r.get::<_,i64>(5)?,
                "parent":r.get::<_,Option<String>>(6)?,"example":r.get::<_,bool>(7)?,"problems":problems,
            }))
        })?)
    }

    /// Which models read a file nobody has named a model for. Each engine
    /// answers for itself: a matching field name is not a match.
    fn plan_readers(&mut self, plan: &Value, source: Option<&[u8]>) -> Result<Value, ServiceError> {
        let (mut readers, mut refused) = (Vec::new(), Vec::new());
        for described in catalog(self)? {
            let model = described["model"].as_str().unwrap_or_default();
            let mut report = match self.preview_plan(model, plan, source) {
                Ok(report) => report,
                Err(error) => json!({"valid":false,"issues":[
                    {"severity":"error","code":error.code,"message":error.message}]}),
            };
            report["model"] = json!(model);
            report["model_name"] = described["name"].clone();
            if report["valid"] == true {
                readers.push(report);
            } else {
                refused.push(report);
            }
        }
        Ok(json!({"ok":true,"readers":readers,"refused":refused}))
    }

    /// Whether the model reads `plan` and how it scores as it stands,
    /// without storing anything.
    pub(super) fn check_plan(&mut self, model: &str, plan: &Value) -> Result<Value, ServiceError> {
        let described = described(self, model)?;
        if !plan.is_object() {
            return Ok(json!({"valid": false, "size": [], "issues": [
                {"severity": "error", "code": "invalid_plan", "message": "a dataset is a JSON object"}]}));
        }
        let size = size_of(&described, plan);
        let (profile_id, profile_name, profile) = self.profile_settings(model, None)?;
        let _ = profile_id;
        let config = settings::merge(&[Some(&settings::standard()), Some(&profile)]);
        let mut body = plan.clone();
        settings::with_params(&mut body, &config["params"]);
        let exe = engine_for(&self.conn, model)?;
        let reply = engine_reply(
            &exe,
            &json!({"command": "evaluate", "model": model, "plan": body,
                    "weights": config["weights"], "max_matches": 3}),
            EVALUATE_TIMEOUT,
        )?;
        let answer = match reply {
            Ok(answer) => answer,
            Err(error) => {
                let code = error["code"].as_str().unwrap_or("engine_error");
                // The plan read; its travel waits for road access the user
                // has not given yet, so it is scored after that.
                if code == "roads_unavailable" {
                    return Ok(json!({"valid": true, "size": size, "issues": [{
                        "severity": "warning", "code": "roads_pending",
                        "message": "travel is measured once road access is allowed"}]}));
                }
                if !UNREADABLE.contains(&code) {
                    return Err(ServiceError::new(
                        code,
                        error["message"].as_str().unwrap_or("engine refused"),
                    ));
                }
                let issues = match error["issues"].as_array() {
                    Some(issues) if !issues.is_empty() => Value::Array(issues.clone()),
                    _ => json!([{"severity": "error", "code": code, "message": error["message"]}]),
                };
                return Ok(json!({"valid": false, "size": size, "issues": issues}));
            }
        };
        let costing: Vec<Value> = answer["analysis"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| c["score"].as_str().is_some_and(|s| !zero_score(s)))
            .map(|c| json!({"name": c["name"], "level": c["level"], "score": c["score"], "match_count": c["match_count"]}))
            .collect();
        Ok(json!({
            "valid": true,
            "size": size,
            "issues": if answer["issues"].is_array() { answer["issues"].clone() } else { json!([]) },
            "score": answer["score"],
            "feasible": answer["feasible"] == true,
            "kpis": if answer["kpis"].is_array() { answer["kpis"].clone() } else { json!([]) },
            "costing": costing,
            "profile": profile_name,
        }))
    }

    /// `(operations, records)` for the model's `edits` applied in turn, each
    /// compiled by the engine against the plan so far.
    fn compile_edits(
        &self,
        model: &str,
        mut plan: Value,
        edits: &Value,
    ) -> Result<(Vec<Value>, Vec<Value>), ServiceError> {
        let mut operations = Vec::new();
        let mut records = Vec::new();
        let exe = engine_for(&self.conn, model)?;
        for change in edits.as_array().into_iter().flatten() {
            let (Some(edit), args) = (change["edit"].as_str(), &change["args"]) else {
                return Err(ServiceError::new(
                    "invalid_edit",
                    "each change is {edit: <id>, args: {...}}",
                ));
            };
            let args = match args {
                Value::Null => json!({}),
                Value::Object(_) => args.clone(),
                _ => {
                    return Err(ServiceError::new(
                        "invalid_edit",
                        "each change is {edit: <id>, args: {...}}",
                    ));
                }
            };
            let compiled = engine_answer(
                &exe,
                &json!({"command": "edit", "model": model, "plan": plan,
                        "edit": {"id": edit, "args": args}}),
                EVALUATE_TIMEOUT,
            )?;
            plan = patching::apply(&plan, &compiled["operations"])
                .map_err(|e| ServiceError::new("invalid_edit", format!("{edit}: {e}")))?;
            operations.extend(
                compiled["operations"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default(),
            );
            records.push(
                json!({"op": "edit", "edit": edit, "args": args, "summary": compiled["summary"]}),
            );
        }
        Ok((operations, records))
    }

    /// A new dataset made from `dataset`: its plan (or a run's) with the
    /// model's edits and then `operations` applied; `in_place` changes the
    /// dataset itself, which only one no run has used may do.
    pub(super) fn patch_dataset(&mut self, args: &Value) -> Result<Value, ServiceError> {
        let id = args["dataset"]
            .as_str()
            .ok_or_else(|| invalid_argument("a dataset id"))?;
        let operations = args["operations"].as_array().cloned().unwrap_or_default();
        let from_run = args["from_run"].as_str().filter(|r| !r.is_empty());
        let edits = &args["edits"];
        let in_place = args["in_place"].as_bool().unwrap_or(false);
        let name = args["name"].as_str().unwrap_or_default();
        // No change at all is a duplicate: a copy of the parent.
        let parent = self.dataset_record(id)?;
        if in_place {
            if from_run.is_some() {
                return Err(ServiceError::new(
                    "in_place",
                    "a replan from a run is always a new dataset",
                ));
            }
            let used: bool = self.conn.query_row(
                "SELECT count(*) > 0 FROM wb_runs WHERE dataset=?1",
                params![id],
                |r| r.get(0),
            )?;
            if used {
                return Err(ServiceError::new(
                    "has_runs",
                    format!("dataset {id} has runs; save the change as a new dataset"),
                ));
            }
        }
        if in_place
            && self.conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM experiment_input WHERE dataset=?1)",
                [id],
                |r| r.get::<_, bool>(0),
            )?
        {
            return Err(ServiceError::new(
                "in_use",
                "An experiment selected this input. Save changes as a new dataset.",
            ));
        }
        let check_source = |digest: Option<&str>| {
            if (in_place || args.get("expected_revision").is_some())
                && !matches!((args["expected_revision"].as_str(),digest),
                    (Some(expected), Some(current)) if expected == current)
            {
                return Err(ServiceError::new(
                    "stale",
                    "Plan changed. Reload the source before editing again.",
                ));
            }
            Ok(())
        };
        let base = match from_run {
            Some(run) => {
                let record = run_record(self, run)?;
                let digest = record["plan_digest"]
                    .as_str()
                    .filter(|_| record["dataset"] == id);
                let digest = digest.ok_or_else(|| {
                    ServiceError::new(
                        "no_plan",
                        format!("run {run} of this dataset has no plan to start from"),
                    )
                })?;
                check_source(Some(digest))?;
                self.artifact_json(digest)?
            }
            None => {
                check_source(parent.plan_digest.as_deref())?;
                self.dataset_plan(parent.plan_digest.as_deref())?
            }
        };
        let (compiled, mut records) = self.compile_edits(&parent.model, base.clone(), edits)?;
        if let Some(run) = from_run {
            records.insert(0, json!({"op": "replan", "from_run": run}));
        }
        let all: Vec<Value> = compiled.iter().chain(operations.iter()).cloned().collect();
        let plan = if all.is_empty() {
            base
        } else {
            patching::apply(&base, &Value::Array(all.clone()))
                .map_err(|e| ServiceError::new("invalid_patch", e.0))?
        };
        let described = described(self, &parent.model)?;
        // A copy changes nothing to measure; a run measures what it still needs.
        let measured = if all.is_empty() {
            None
        } else {
            self.measured_change(&described, &plan)?
        };
        let prepared = measured.as_ref().unwrap_or(&plan);
        let retain = |service: &Service, key: &str| -> Result<(), ServiceError> {
            if let Some(value) = measured.as_ref() {
                service.save_measurement(
                    key,
                    value,
                    &json!({"kind":"roads","operation":"edit"}),
                    None,
                )?;
            }
            Ok(())
        };
        if !operations.is_empty() {
            // Hand-written operations are checked by the engine before
            // anything is saved.
            let check = self.check_plan(&parent.model, prepared)?;
            if check["valid"] != true {
                let first = check["issues"][0]["message"]
                    .as_str()
                    .unwrap_or("the model cannot read it");
                return Err(ServiceError::new(
                    "invalid_plan",
                    format!("the changed dataset does not read: {first}"),
                ));
            }
        }
        let size = size_of(&described, &plan);
        let changed = !all.is_empty();
        let history: Vec<Value> = records.into_iter().chain(operations).collect();
        if in_place {
            let mut kept = parent.patch.as_array().cloned().unwrap_or_default();
            kept.extend(history);
            let digest = self.put_plan(&plan)?;
            self.conn.execute(
                "UPDATE wb_datasets SET name=?1, plan_digest=?2, size=?3, patch=?4 WHERE id=?5",
                params![
                    if name.is_empty() {
                        parent.name.as_str()
                    } else {
                        name
                    },
                    digest,
                    size.to_string(),
                    (!kept.is_empty()).then(|| Value::Array(kept).to_string()),
                    id
                ],
            )?;
            retain(self, id)?;
            let record = self.dataset_record(id)?;
            return self.dataset_view(&record, false);
        }
        let origin = if from_run.is_some() {
            "run"
        } else if changed {
            "patch"
        } else {
            "copy"
        };
        let default_name = match origin {
            "run" => format!("{} (replan)", parent.name),
            "patch" => format!("{} (revised)", parent.name),
            _ => format!("{} (copy)", parent.name),
        };
        let tags: Vec<String> = serde_json::from_value(parent.tags.clone()).unwrap_or_default();
        let patch = (!history.is_empty()).then_some(Value::Array(history));
        let child = self.add_dataset(
            &parent.model,
            if name.is_empty() { &default_name } else { name },
            &plan,
            origin,
            &tags,
            Some(id),
            &parent.config,
            patch.as_ref(),
            &size,
            None,
        )?;
        retain(self, &child)?;
        let record = self.dataset_record(&child)?;
        self.dataset_view(&record, false)
    }

    pub(super) fn datasets_op(&mut self, op: &str, args: &Value) -> Result<Value, ServiceError> {
        match op {
            "workbench.dataset_create" => {
                let model = args["model"]
                    .as_str()
                    .ok_or_else(|| invalid_argument("a model id"))?;
                let reader = described(self, model)?;
                let given = |key: &str| args.get(key).is_some_and(|v| !v.is_null());
                let sources = [given("demo"), given("plan"), given("path")];
                if sources.iter().filter(|s| **s).count() != 1 {
                    return Err(ServiceError::new(
                        "one_source",
                        "give exactly one of demo, plan or path",
                    ));
                }
                let name = args["name"].as_str().unwrap_or_default();
                let tags = tags(&args["tags"])?;
                let config = settings::check(Some(&args["settings"]).filter(|s| !s.is_null()))?;
                let id = if given("demo") {
                    if args.get("check_digest").is_some() {
                        return Err(invalid_argument("a checked file or inline plan"));
                    }
                    self.dataset_from_demo(&reader, args["demo"].as_str(), name, &tags, &config)?
                } else {
                    let (plan, original) = match args["path"].as_str() {
                        Some(path) => {
                            let (plan, bytes) = self.read_import(path)?;
                            (plan, Some(bytes))
                        }
                        None => (args["plan"].clone(), None),
                    };
                    if !plan.is_object() {
                        return Err(ServiceError::new(
                            "invalid_plan",
                            "a dataset is a JSON object",
                        ));
                    }
                    if let Some(expected) = args.get("check_digest") {
                        let report = self.preview_plan(model, &plan, original.as_deref())?;
                        if !expected.is_string() || report["check_digest"] != *expected {
                            return Err(ServiceError::new(
                                "stale_preview",
                                "The dataset or check result changed. Check the file again before saving.",
                            ));
                        }
                    }
                    let size = size_of(&reader, &plan);
                    let name = if name.is_empty() { "Dataset" } else { name };
                    let id = self.add_dataset(
                        model, name, &plan, "upload", &tags, None, &config, None, &size, None,
                    )?;
                    let digest = original
                        .as_deref()
                        .map(|bytes| self.put_input_bytes(bytes))
                        .transpose()?;
                    let filename = args["path"]
                        .as_str()
                        .and_then(|path| path.rsplit(['/', '\\']).next())
                        .map(|name| name.replace(char::is_control, " "));
                    self.conn.execute("INSERT INTO revision_import SELECT id,?2,coalesce(?3,digest) FROM dataset_head WHERE dataset=?1",params![id,filename,digest])?;
                    id
                };
                let record = self.dataset_record(&id)?;
                Ok(json!({"ok": true, "dataset": self.dataset_view(&record, false)?}))
            }
            "workbench.dataset_check" => {
                let has_plan = args.get("plan").is_some();
                let has_path = args.get("path").is_some_and(|p| !p.is_null());
                if has_plan == has_path {
                    return Err(ServiceError::new(
                        "one_source",
                        "give exactly one of plan or path",
                    ));
                }
                let (plan, original) = match args["path"].as_str() {
                    Some(path) => {
                        let (plan, bytes) = self.read_import(path)?;
                        (plan, Some(bytes))
                    }
                    None => (args["plan"].clone(), None),
                };
                let Some(model) = args["model"].as_str() else {
                    return self.plan_readers(&plan, original.as_deref());
                };
                let mut checked = self.preview_plan(model, &plan, original.as_deref())?;
                checked["ok"] = json!(true);
                Ok(checked)
            }
            "workbench.datasets" => {
                let model = args["model"].as_str().unwrap_or_default();
                if !model.is_empty() {
                    described(self, model)?;
                }
                let query = args["query"].as_str().unwrap_or_default();
                let tag = args["tag"].as_str().unwrap_or_default();
                let mut stmt = self.conn.prepare(&format!(
                    "SELECT {DATASET_COLUMNS} FROM wb_datasets d
                     WHERE (?1 = '' OR model = ?1)
                       AND (?2 = '' OR name LIKE '%' || ?2 || '%' OR id LIKE ?2 || '%')
                       AND (?3 = '' OR EXISTS (SELECT 1 FROM json_each(d.tags) WHERE value = ?3))
                     ORDER BY created_at DESC, rowid DESC LIMIT 100"
                ))?;
                let rows: Vec<Dataset> = stmt
                    .query_map(params![model, query, tag], dataset_row)?
                    .collect::<Result<_, _>>()?;
                drop(stmt);
                let mut out = Vec::new();
                for dataset in rows {
                    let latest: Option<String> = self
                        .conn
                        .query_row(
                            "SELECT id FROM wb_runs WHERE dataset=?1 ORDER BY created_at DESC, rowid DESC LIMIT 1",
                            params![dataset.id],
                            |r| r.get(0),
                        )
                        .optional()?;
                    let mut view = self.dataset_view(&dataset, false)?;
                    view["latest_run"] = match latest {
                        Some(run) => brief(self, &run)?,
                        None => Value::Null,
                    };
                    out.push(view);
                }
                Ok(json!({"ok": true, "datasets": out}))
            }
            "workbench.dataset" => {
                let id = args["dataset"]
                    .as_str()
                    .ok_or_else(|| invalid_argument("a dataset id"))?;
                let dataset = self.dataset_record(id)?;
                if dataset.held_out {
                    self.conn.execute(
                        "UPDATE wb_datasets SET held_out_opened_at=?1 WHERE id=?2",
                        params![now(), id],
                    )?;
                }
                let mut view =
                    self.dataset_view(&dataset, args["include_plan"].as_bool().unwrap_or(false))?;
                let mut stmt = self.conn.prepare(
                    "SELECT id FROM wb_runs WHERE dataset=?1 ORDER BY created_at DESC, rowid DESC",
                )?;
                let runs: Vec<String> = stmt
                    .query_map(params![id], |r| r.get(0))?
                    .collect::<Result<_, _>>()?;
                drop(stmt);
                view["runs"] = Value::Array(
                    runs.iter()
                        .map(|r| brief(self, r))
                        .collect::<Result<_, _>>()?,
                );
                let lineage = self.lineage(id)?;
                view["children"] = Value::Array(
                    lineage["children"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|c| c["id"].clone())
                        .collect(),
                );
                view["lineage"] = lineage;
                view["held_out_opened_at"] = self
                    .conn
                    .query_row(
                        "SELECT held_out_opened_at FROM wb_datasets WHERE id=?1",
                        [id],
                        |r| r.get::<_, Option<String>>(0),
                    )?
                    .into();

                view["deletion_token"] = json!(self.deletion_token(&dataset)?);
                view["protected_by"] = json!(self.dependent_records("dataset", id)?);
                let mut history = self.conn.prepare("SELECT v.id,v.ordinal,v.digest,v.origin,v.parent,v.source_dataset,v.source_run,c.binding,i.filename,i.original,q.request,q.operation,q.created,q.problem,q.problem_revision,p.digest,m.plan,m.network,p.label
                    FROM dataset_revision v LEFT JOIN sole_check c ON c.revision=v.id
                    LEFT JOIN revision_import i ON i.revision=v.id LEFT JOIN revision_request q ON q.revision=v.id
                    LEFT JOIN measured_input m ON m.revision=v.id LEFT JOIN dataset_revision p ON p.id=v.parent WHERE v.dataset=?1 ORDER BY v.ordinal DESC LIMIT 100")?;
                let revisions = history.query_map([id], |r| Ok(json!({
                    "id":r.get::<_,String>(0)?,"number":r.get::<_,i64>(1)?,"digest":r.get::<_,Option<String>>(2)?,
                    "origin":r.get::<_,String>(3)?,"parent_revision":r.get::<_,Option<String>>(4)?,
                    "source_dataset":r.get::<_,Option<String>>(5)?,"source_run":r.get::<_,Option<String>>(6)?,
                    "check":parse(r.get(7)?, Value::Null),"filename":r.get::<_,Option<String>>(8)?,"original":r.get::<_,Option<String>>(9)?,
                    "request":r.get::<_,Option<String>>(10)?,"operation":r.get::<_,Option<String>>(11)?,"created":r.get::<_,Option<String>>(12)?,
                    "problem":r.get::<_,Option<String>>(13)?,"problem_revision":r.get::<_,Option<i64>>(14)?,"parent_digest":r.get::<_,Option<String>>(15)?,"measured":r.get::<_,Option<String>>(16)?,"travel":parse(r.get(17)?,Value::Null),"parent_label":r.get::<_,Option<String>>(18)?
                })))?.collect::<rusqlite::Result<Vec<_>>>()?;
                view["revisions"] = json!(revisions);
                Ok(json!({"ok": true, "dataset": view}))
            }
            "workbench.dataset_update" => {
                let id = args["dataset"]
                    .as_str()
                    .ok_or_else(|| invalid_argument("a dataset id"))?;
                let dataset = self.dataset_record(id)?;
                if let Some(expected) = args.get("expected_edit")
                    && *expected != dataset.edit_token()
                {
                    return Err(ServiceError::new(
                        "stale",
                        "The dataset changed. Review its current name and tags before saving.",
                    ));
                }
                if let Some(value) = args.get("held_out") {
                    let held = value
                        .as_bool()
                        .ok_or_else(|| invalid_argument("held_out"))?;
                    self.conn.execute(
                        "UPDATE wb_datasets SET held_out=?1 WHERE id=?2",
                        params![held, id],
                    )?;
                }
                if let Some(name) = args["name"].as_str() {
                    let name = name.trim();
                    if name.is_empty() || name.chars().count() > 120 {
                        return Err(ServiceError::new(
                            "invalid_name",
                            "a dataset's name is 1 to 120 characters",
                        ));
                    }
                    self.conn.execute(
                        "UPDATE wb_datasets SET name=?1 WHERE id=?2",
                        params![name, id],
                    )?;
                }
                if !args["tags"].is_null() {
                    let tags = tags(&args["tags"])?;
                    self.conn.execute(
                        "UPDATE wb_datasets SET tags=?1 WHERE id=?2",
                        params![json!(tags).to_string(), id],
                    )?;
                }
                let record = self.dataset_record(id)?;
                Ok(json!({"ok": true, "dataset": self.dataset_view(&record, false)?}))
            }
            "workbench.dataset_patch" => {
                Ok(json!({"ok": true, "dataset": self.patch_dataset(args)?}))
            }
            "workbench.dataset_delete" => {
                let id = args["dataset"]
                    .as_str()
                    .ok_or_else(|| invalid_argument("a dataset id"))?;
                let dataset = self.dataset_record(id)?;
                if let Some(expected) = args.get("expected_deletion")
                    && *expected != self.deletion_token(&dataset)?
                {
                    return Err(ServiceError::new(
                        "stale",
                        "The dataset, its runs or its children changed. Review them before deleting.",
                    ));
                }
                let busy: bool = self.conn.query_row(
                    "SELECT count(*) > 0 FROM wb_runs WHERE dataset=?1 AND status IN ('queued','solving')",
                    params![id],
                    |r| r.get(0),
                )?;
                if busy {
                    return Err(ServiceError::new(
                        "busy",
                        "cancel the dataset's queued or running solve before deleting it",
                    ));
                }
                self.verify_impact(args, "dataset", id)?;
                self.require_disposable("dataset", id)?;
                // Its runs go with it; its children keep their plans and
                // lose only the link to it.
                self.conn.execute(
                    "DELETE FROM wb_run_points WHERE run IN (SELECT id FROM wb_runs WHERE dataset=?1)",
                    params![id],
                )?;
                self.conn
                    .execute("DELETE FROM wb_runs WHERE dataset=?1", params![id])?;
                self.conn.execute(
                    "UPDATE wb_datasets SET parent=NULL WHERE parent=?1",
                    params![id],
                )?;
                self.conn
                    .execute("DELETE FROM wb_datasets WHERE id=?1", params![id])?;
                Ok(json!({"ok": true, "deleted": id}))
            }
            _ => Err(ServiceError::new("unknown_op", format!("unknown op {op}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_as_words_with_a_singular_for_one() {
        assert_eq!(words("visitGroups"), "visit groups");
        assert_eq!(singular("activities"), "activity");
        assert_eq!(singular("nurses"), "nurse");
        assert_eq!(singular("boxes"), "box");
        assert_eq!(singular("classes"), "class");
        assert_eq!(singular("staff"), "staff");
        assert_eq!(singular("crew members"), "crew member");
        assert_eq!(singular("glass"), "glass");
        assert_eq!(singular("visit groups"), "visit group");
        let plan = json!({"nurses": [1, 2, 3], "shifts": [{"tasks": [1, 2]}, {"tasks": [3]}], "empty": []});
        assert_eq!(
            size_of(&json!({}), &plan),
            json!([{"label": "nurses", "one": "nurse", "count": 3}, {"label": "shifts", "one": "shift", "count": 2}])
        );
        let declared = json!({"size": [{"label": "tasks", "path": "shifts.tasks"}]});
        assert_eq!(
            size_of(&declared, &plan),
            json!([{"label": "tasks", "one": "task", "count": 3}])
        );
    }

    #[test]
    fn tags_are_short_strings_sorted_once_each() {
        assert_eq!(
            tags(&json!(["week", "demo", "week"])).unwrap(),
            ["demo", "week"]
        );
        assert_eq!(tags(&json!([""])).unwrap_err().code, "invalid_tags");
        assert_eq!(
            tags(&json!(["x".repeat(65)])).unwrap_err().code,
            "invalid_tags"
        );
        assert_eq!(tags(&json!("week")).unwrap_err().code, "invalid_tags");
    }

    #[test]
    fn a_bare_demo_id_reads_as_a_name() {
        assert_eq!(demo_name("LARGE_MONTH"), "Large month demo");
    }
}
