//! A run being put together. The service keeps the choices, resolves what
//! would execute and says what differs from the run they came from, so no
//! page has to hold them and looking at a record never changes them.
use super::*;

/// Everything a draft can choose; the rest of a run follows from these.
const CHOICES: [&str; 9] = [
    "dataset",
    "model",
    "build",
    "profile",
    "profile_revision",
    "overrides",
    "priority",
    "problem",
    "evaluate",
];

struct Draft {
    id: String,
    source_run: Option<String>,
    choices: Value,
}

impl Draft {
    fn edit_token(&self) -> String {
        hex_digest(
            json!([self.id, self.source_run, self.choices])
                .to_string()
                .as_bytes(),
        )
    }

    /// Apply the given choices. A choice that only made sense beside the one
    /// it replaces goes with it; every other choice stays by identity.
    fn choose(&mut self, args: &Value) -> Result<(), ServiceError> {
        let before = self.choices.clone();
        for key in CHOICES {
            let Some(value) = args.get(key) else {
                continue;
            };
            let valid = value.is_null()
                || match key {
                    "overrides" => value.is_object(),
                    "evaluate" => value.is_boolean(),
                    "profile_revision" => value.as_i64().is_some_and(|n| n > 0),
                    "priority" => value.as_i64().is_some_and(|n| (0..=10).contains(&n)),
                    _ => value.as_str().is_some_and(|s| !s.is_empty()),
                };
            if !valid {
                return Err(invalid_argument(key));
            }
            self.choices[key] = if key == "overrides" {
                settings::check(Some(value).filter(|v| !v.is_null()))?
            } else {
                value.clone()
            };
        }
        let changed = |key: &str, now: &Value| before[key] != now[key];
        let given = |key: &str| args.get(key).is_some();
        if changed("model", &self.choices) {
            for key in ["build", "profile", "profile_revision"] {
                if !given(key) {
                    self.choices[key] = Value::Null;
                }
            }
            if !given("overrides") {
                self.choices["overrides"]["weights"] = json!({});
                self.choices["overrides"]["params"] = json!({});
            }
        }
        if changed("profile", &self.choices) && !given("profile_revision") {
            self.choices["profile_revision"] = Value::Null;
        }
        // A frozen date names a moment in one input's own calendar.
        if changed("dataset", &self.choices)
            && !given("overrides")
            && let Some(solve) = self.choices["overrides"]["solve"].as_object_mut()
        {
            solve.remove("freeze_before");
        }
        Ok(())
    }
}

impl Service {
    fn draft(&self, id: &Value) -> Result<Draft, ServiceError> {
        let id = id.as_str().ok_or_else(|| invalid_argument("draft"))?;
        self.conn
            .query_row(
                "SELECT id,source_run,choices FROM run_draft WHERE id=?1",
                [id],
                draft_row,
            )
            .optional()?
            .ok_or_else(|| ServiceError::new("unknown_draft", "This run is no longer a draft"))
    }

    /// The submission these choices make, as `solve` and `evaluate` take it.
    fn draft_submission(&self, draft: &Draft) -> Result<Value, ServiceError> {
        let choices = &draft.choices;
        if choices["dataset"].is_null() {
            return Err(ServiceError::new("input_required", "Choose an input"));
        }
        let mut args = json!({});
        for key in ["dataset", "profile", "profile_revision", "overrides"] {
            if !choices[key].is_null() {
                args[key] = choices[key].clone();
            }
        }
        if let Some(model) = choices["model"].as_str() {
            args["model"] = json!(model);
            args["build"] = match &choices["build"] {
                Value::Null => json!(engine_digest(&engine_for(&self.conn, model)?)?),
                build => build.clone(),
            };
        }
        if let Some(problem) = choices["problem"].as_str() {
            args["problem"] = json!(problem);
            args["problem_revision"] = json!(self.current_problem(problem)?);
        }
        Ok(args)
    }

    fn draft_preview(&self, draft: &Draft) -> Result<Value, ServiceError> {
        let args = self.draft_submission(draft)?;
        let (preview, _) = self.resolve_run(&args)?;
        if draft.choices["evaluate"] != true {
            self.require_current_build(preview["model"].as_str().unwrap_or_default())?;
        }
        Ok(preview)
    }

    fn dataset_label(&self, id: &Value) -> Result<Value, ServiceError> {
        Ok(self
            .conn
            .query_row(
                "SELECT d.name,h.ordinal,d.held_out FROM wb_datasets d JOIN dataset_head h ON h.dataset=d.id WHERE d.id=?1",
                [id.as_str()],
                |r| Ok(json!({"name":r.get::<_,String>(0)?,"revision":r.get::<_,i64>(1)?,"held_out":r.get::<_,bool>(2)?})),
            )
            .optional()?
            .unwrap_or(Value::Null))
    }

    /// What would differ from the run this draft came from, value by value.
    fn draft_changes(&self, draft: &Draft, preview: &Value) -> Result<Value, ServiceError> {
        let Some(source) = &draft.source_run else {
            return Ok(json!([]));
        };
        let Ok(run) = project_run(self, source, false) else {
            return Ok(json!([]));
        };
        let mut changes = Vec::new();
        let mut differ = |field: String, from: &Value, to: &Value| {
            if from != to {
                changes.push(json!({"field":field,"from":from,"to":to}));
            }
        };
        let input = self.dataset_label(&draft.choices["dataset"])?;
        if draft.choices["dataset"] != run["dataset"] {
            differ("input".into(), &run["dataset_name"], &input["name"]);
        } else {
            differ(
                "input_revision".into(),
                &run["revision_number"],
                &input["revision"],
            );
        }
        differ("problem".into(), &run["problem"], &draft.choices["problem"]);
        if !preview.is_null() {
            differ("model".into(), &run["model"], &preview["model"]);
            differ(
                "build".into(),
                &run["config"]["build_digest"],
                &preview["build"],
            );
            // Identity decides; people read the name.
            if run["profile"] != preview["profile"] {
                differ(
                    "profile".into(),
                    &run["profile_name"],
                    &preview["profile_name"],
                );
            }
            differ(
                "profile_revision".into(),
                &run["config"]["profile_revision"],
                &preview["profile_revision"],
            );
            for section in ["solve", "weights", "params"] {
                let (from, to) = (&run["config"][section], &preview["settings"][section]);
                let keys: std::collections::BTreeSet<&String> = [from, to]
                    .into_iter()
                    .filter_map(Value::as_object)
                    .flat_map(Map::keys)
                    .collect();
                for key in keys {
                    let field = if section == "solve" {
                        key.clone()
                    } else {
                        format!("{section}.{key}")
                    };
                    differ(field, &from[key], &to[key]);
                }
            }
        }
        Ok(Value::Array(changes))
    }

    fn draft_view(&self, draft: &Draft) -> Result<Value, ServiceError> {
        let mut view = draft.choices.clone();
        view["id"] = json!(draft.id);
        view["source_run"] = json!(draft.source_run);
        view["edit_token"] = json!(draft.edit_token());
        view["input"] = self.dataset_label(&draft.choices["dataset"])?;
        view["profile_name"] = json!(
            self.conn
                .query_row(
                    "SELECT name FROM wb_profiles WHERE id=?1",
                    [draft.choices["profile"].as_str()],
                    |r| r.get::<_, String>(0),
                )
                .optional()?
        );
        let (preview, blocked) = match self.draft_preview(draft) {
            Ok(preview) => (preview, Value::Null),
            Err(error) => (
                Value::Null,
                json!({"code":error.code,"error":error.message}),
            ),
        };
        view["changes"] = self.draft_changes(draft, &preview)?;
        view["preview"] = preview;
        view["blocked"] = blocked;
        Ok(view)
    }

    pub(super) fn drafts(&self) -> Result<Value, ServiceError> {
        let drafts = self
            .conn
            .prepare("SELECT id,source_run,choices FROM run_draft ORDER BY rowid DESC")?
            .query_map([], draft_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let views = drafts
            .iter()
            .map(|draft| self.draft_view(draft))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(json!({"ok":true,"drafts":views}))
    }

    pub(super) fn draft_save(&self, args: &Value) -> Result<Value, ServiceError> {
        let mut draft = if args.get("draft").is_some() {
            let draft = self.draft(&args["draft"])?;
            if args["expected_edit"] != draft.edit_token() {
                return Err(ServiceError::new(
                    "stale",
                    "This run was changed elsewhere. Review it again.",
                ));
            }
            draft
        } else {
            let mut draft = Draft {
                id: format!("draft-{}", studio_project::RequestId::generate().0),
                source_run: None,
                choices: json!({"overrides":settings::check(None)?,"evaluate":false}),
            };
            for key in CHOICES {
                if draft.choices.get(key).is_none() {
                    draft.choices[key] = Value::Null;
                }
            }
            if let Some(run) = args.get("from_run") {
                let id = run.as_str().ok_or_else(|| invalid_argument("from_run"))?;
                let run = project_run(self, id, false)?;
                draft.source_run = Some(id.to_owned());
                for key in ["dataset", "model", "profile", "priority", "problem"] {
                    draft.choices[key] = run[key].clone();
                }
                // A run without a recorded build or profile version stays
                // unresolved: today's defaults are not its history.
                let config = &run["config"];
                draft.choices["build"] = config["build_digest"].clone();
                if draft.choices["build"].is_null() {
                    draft.choices["build"] = config["expected_build"].clone();
                }
                draft.choices["profile_revision"] = config["profile_revision"].clone();
                draft.choices["overrides"] =
                    settings::check(Some(&run["overrides"]).filter(|v| !v.is_null()))?;
                draft.choices["evaluate"] = json!(run["kind"] == "evaluate");
            }
            draft
        };
        draft.choose(args)?;
        self.conn.execute(
            "INSERT INTO run_draft(id,source_run,choices,updated_at) VALUES(?1,?2,?3,?4)
             ON CONFLICT(id) DO UPDATE SET choices=excluded.choices,updated_at=excluded.updated_at",
            params![draft.id, draft.source_run, draft.choices.to_string(), now()],
        )?;
        Ok(json!({"ok":true,"draft":self.draft_view(&draft)?}))
    }

    pub(super) fn draft_delete(&self, args: &Value) -> Result<Value, ServiceError> {
        let draft = self.draft(&args["draft"])?;
        self.conn
            .execute("DELETE FROM run_draft WHERE id=?1", [&draft.id])?;
        Ok(json!({"ok":true,"deleted":draft.id}))
    }

    /// The draft becomes the run it previewed, in one transaction.
    pub(super) fn draft_submit(&mut self, cmd: &Command) -> Result<Value, ServiceError> {
        let draft = self.draft(&cmd.args["draft"])?;
        let mut args = self.draft_submission(&draft)?;
        args["preview_token"] = cmd.args["preview_token"].clone();
        let solving = draft.choices["evaluate"] != true;
        let submission = Command {
            op: if solving {
                "workbench.solve"
            } else {
                "workbench.evaluate"
            }
            .into(),
            args,
            ..cmd.clone()
        };
        let dataset = draft.choices["dataset"].as_str().unwrap_or_default();
        let reply = self.start_run(
            &submission,
            dataset,
            solving,
            Some(&draft.choices["overrides"]),
            (None, draft.choices["profile"].as_str().unwrap_or_default()),
            draft.choices["priority"].as_i64().unwrap_or(5),
        )?;
        self.conn
            .execute("DELETE FROM run_draft WHERE id=?1", [&draft.id])?;
        Ok(reply)
    }

    /// What fits a choice already made: the optimizers that read an input, or
    /// the inputs an optimizer reads.
    pub(super) fn compatible(&self, args: &Value) -> Result<Value, ServiceError> {
        match (args["dataset"].as_str(), args["model"].as_str()) {
            (Some(dataset), None) => {
                let model = self.wb_dataset(dataset)?.0;
                Ok(
                    json!({"ok":true,"dataset":dataset,"model":model,"versions":self.version_choices(&model)?}),
                )
            }
            (None, Some(model)) => {
                let build = engine_digest(&engine_for(&self.conn, model)?)?;
                let mut readable = vec![model.to_owned()];
                let parents = self
                    .conn
                    .prepare("SELECT DISTINCT parent_model FROM wb_builds WHERE model=?1 AND parent_model IS NOT NULL AND status='done'")?
                    .query_map([model], |r| r.get::<_, String>(0))?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                for parent in parents {
                    let fits = engine_for(&self.conn, &parent)
                        .and_then(|path| engine_digest(&path))
                        .and_then(|current| {
                            self.compatible_engine(&parent, &current, model, &build)
                        })
                        .is_ok();
                    if fits {
                        readable.push(parent);
                    }
                }
                let datasets = self
                    .conn
                    .prepare("SELECT id FROM wb_datasets WHERE model IN (SELECT value FROM json_each(?1)) ORDER BY created_at DESC,rowid DESC")?
                    .query_map([json!(readable).to_string()], |r| r.get::<_, String>(0))?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                Ok(json!({"ok":true,"model":model,"build":build,"datasets":datasets}))
            }
            _ => Err(invalid_argument("either a dataset or a model")),
        }
    }
}

fn draft_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Draft> {
    let choices: String = row.get(2)?;
    Ok(Draft {
        id: row.get(0)?,
        source_run: row.get(1)?,
        choices: serde_json::from_str(&choices).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                2,
                rusqlite::types::Type::Text,
                Box::new(error),
            )
        })?,
    })
}
