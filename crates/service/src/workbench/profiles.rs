//! Workbench settings profiles: a read-only Standard per
//! model, saved profiles with typed weights, parameters and solve limits,
//! one default per model, revision-checked saves, and a JSON round trip.

use super::*;

/// Most profiles a model keeps.
const MAX_PROFILES: i64 = 50;
const EXPORT_FORMAT: &str = "solverforge-workbench-profile";

/// One stored profile.
pub(super) struct Profile {
    pub id: String,
    pub model: String,
    pub name: String,
    pub description: String,
    pub settings: Value,
    pub readonly: bool,
    pub is_default: bool,
    pub revision: i64,
    pub updated_at: String,
}

const PROFILE_COLUMNS: &str =
    "id, model, name, description, settings, readonly, is_default, revision, updated_at";

fn profile_row(r: &rusqlite::Row) -> rusqlite::Result<Profile> {
    Ok(Profile {
        id: r.get(0)?,
        model: r.get(1)?,
        name: r.get(2)?,
        description: r.get(3)?,
        settings: serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or_else(|_| json!({})),
        readonly: r.get(5)?,
        is_default: r.get(6)?,
        revision: r.get(7)?,
        updated_at: r.get(8)?,
    })
}

fn section(settings: &Value, name: &str) -> Value {
    match &settings[name] {
        Value::Object(fields) => Value::Object(fields.clone()),
        _ => json!({}),
    }
}

pub(super) fn profile_view(profile: &Profile) -> Value {
    json!({
        "id": profile.id,
        "model_id": profile.model,
        "name": profile.name,
        "description": profile.description,
        "weights": section(&profile.settings, "weights"),
        "params": section(&profile.settings, "params"),
        "solve": section(&profile.settings, "solve"),
        "is_default": profile.is_default,
        "read_only": profile.readonly,
        "revision": profile.revision,
        "updated_at": profile.updated_at,
    })
}

impl Service {
    /// The model's Standard profile: read-only, the model's own settings.
    pub(super) fn ensure_standard_profile(&self, model: &str) -> Result<(), ServiceError> {
        self.conn.execute(
            "INSERT INTO wb_profiles (id, model, name, description, settings, readonly, is_default,
                                      revision, created_at, updated_at)
             VALUES (?1, ?2, 'Standard', 'The model''s own weights and solve settings.', ?3, 1, 0, 1, ?4, ?4)
             ON CONFLICT(id) DO NOTHING",
            params![format!("{model}-standard"), model, settings::standard().to_string(), now()],
        )?;
        Ok(())
    }

    pub(super) fn profiles_of(&self, model: &str) -> Result<Vec<Profile>, ServiceError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {PROFILE_COLUMNS} FROM wb_profiles WHERE model=?1 ORDER BY readonly DESC, name"
        ))?;
        let rows: Vec<Profile> = stmt
            .query_map(params![model], profile_row)?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// A model's profile by id or name; its default when `reference` is
    /// empty (the Standard profile until another is made default).
    /// What tells one profile from another in a list: everything it sets, its
    /// version, the Problems that prefer it and the runs that used it.
    pub(super) fn profile_facts(&self, model: &str, id: &str) -> Result<Value, ServiceError> {
        let problems = self
            .conn
            .prepare_cached(
                "SELECT l.problem,l.revision,(SELECT name FROM problem_revisions WHERE problem=l.problem ORDER BY revision DESC LIMIT 1)
                 FROM problem_profile l JOIN problems p ON p.id=l.problem WHERE l.profile=?1 AND NOT p.archived ORDER BY 3",
            )?
            .query_map([id], |r| {
                Ok(json!({"id":r.get::<_,String>(0)?,"revision":r.get::<_,i64>(1)?,"name":r.get::<_,Option<String>>(2)?}))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let (settings, revision, read_only, runs): (String, i64, bool, i64) =
            self.conn.query_row(
                "SELECT settings,revision,readonly,(SELECT count(*) FROM wb_runs WHERE profile=p.id) FROM wb_profiles p WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )?;
        // Until someone chooses, the model's own profile is the default.
        let is_default = self.profile_record(model, None)?.id == id;
        let settings: Value = serde_json::from_str(&settings).unwrap_or_else(|_| json!({}));
        Ok(
            json!({"settings":settings,"revision":revision,"is_default":is_default,"read_only":read_only,"runs":runs,"problems":problems}),
        )
    }

    pub(super) fn profile_record(
        &self,
        model: &str,
        reference: Option<&str>,
    ) -> Result<Profile, ServiceError> {
        let found = match reference.filter(|r| !r.is_empty()) {
            None => self
                .conn
                .query_row(
                    &format!(
                        "SELECT {PROFILE_COLUMNS} FROM wb_profiles WHERE model=?1
                         ORDER BY is_default DESC, readonly DESC LIMIT 1"
                    ),
                    params![model],
                    profile_row,
                )
                .optional()?,
            Some(reference) => self
                .conn
                .query_row(
                    &format!(
                        "SELECT {PROFILE_COLUMNS} FROM wb_profiles
                         WHERE model=?1 AND (id=?2 OR name=?2) ORDER BY id=?2 DESC LIMIT 1"
                    ),
                    params![model, reference],
                    profile_row,
                )
                .optional()?,
        };
        found.ok_or_else(|| {
            let names: Vec<String> = self
                .profiles_of(model)
                .unwrap_or_default()
                .into_iter()
                .map(|p| p.name)
                .collect();
            ServiceError::new(
                "unknown_profile",
                format!(
                    "model {model} has no profile {:?}; it has {}",
                    reference.unwrap_or_default(),
                    names.join(", ")
                ),
            )
        })
    }

    /// `(id, name, settings)` of the profile a run or check reads.
    pub(super) fn profile_settings(
        &self,
        model: &str,
        reference: Option<&str>,
    ) -> Result<(String, String, Value), ServiceError> {
        let profile = self.profile_record(model, reference)?;
        Ok((profile.id, profile.name, profile.settings))
    }

    fn save_profile(&mut self, args: &Value) -> Result<Value, ServiceError> {
        let model = args["model"]
            .as_str()
            .ok_or_else(|| invalid_argument("a model id"))?;
        let name = args["name"]
            .as_str()
            .map(str::trim)
            .filter(|n| !n.is_empty());
        let name = name.ok_or_else(|| invalid_argument("a profile name"))?;
        if name.chars().count() > 120 {
            return Err(ServiceError::new(
                "invalid_name",
                "a profile's name is at most 120 characters",
            ));
        }
        let described = described(self, model)?;
        let given = Some(&args["settings"]).filter(|s| !s.is_null());
        let merged = match args["copy_from"].as_str().filter(|c| !c.is_empty()) {
            Some(base) => {
                let base = self.profile_record(model, Some(base))?.settings;
                let given = settings::check(given)?;
                settings::check(Some(&settings::merge(&[Some(&base), Some(&given)])))?
            }
            None => settings::check(given)?,
        };
        settings::check_weight_names(&described, &merged["weights"])?;
        settings::check_params(&described, &merged["params"])?;
        let description = args["description"].as_str().unwrap_or_default();
        let id = args["profile"].as_str().filter(|p| !p.is_empty());
        let clash: Option<String> = self
            .conn
            .query_row(
                "SELECT id FROM wb_profiles WHERE model=?1 AND name=?2",
                params![model, name],
                |r| r.get(0),
            )
            .optional()?;
        if clash.is_some() && clash.as_deref() != id {
            return Err(ServiceError::new(
                "name_taken",
                format!("model {model} already has a profile named {name:?}"),
            ));
        }
        let id = match id {
            None => {
                let count: i64 = self.conn.query_row(
                    "SELECT count(*) FROM wb_profiles WHERE model=?1",
                    params![model],
                    |r| r.get(0),
                )?;
                if count >= MAX_PROFILES {
                    return Err(ServiceError::new(
                        "too_many_profiles",
                        "a model keeps at most 50 profiles",
                    ));
                }
                let id = studio_project::ProfileId::generate().0;
                self.conn.execute(
                    "INSERT INTO wb_profiles (id, model, name, description, settings, readonly, is_default,
                                              revision, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, 0, 0, 1, ?6, ?6)",
                    params![id, model, name, description, merged.to_string(), now()],
                )?;
                id
            }
            Some(id) => {
                let current = self
                    .conn
                    .query_row(
                        &format!("SELECT {PROFILE_COLUMNS} FROM wb_profiles WHERE id=?1"),
                        params![id],
                        profile_row,
                    )
                    .optional()?
                    .filter(|p| p.model == model)
                    .ok_or_else(|| {
                        ServiceError::new(
                            "unknown_profile",
                            format!("model {model} has no profile {id:?}"),
                        )
                    })?;
                if current.readonly {
                    return Err(ServiceError::new(
                        "read_only",
                        "the Standard profile is read-only; save a copy instead",
                    ));
                }
                if let Some(expected) = args["expected_revision"].as_i64()
                    && expected != current.revision
                {
                    return Err(ServiceError::new(
                        "stale",
                        format!(
                            "profile changed: revision {}, expected {expected}",
                            current.revision
                        ),
                    ));
                }
                self.conn.execute(
                    "UPDATE wb_profiles SET name=?1, description=?2, settings=?3,
                            revision=revision+1, updated_at=?4 WHERE id=?5 AND revision=?6",
                    params![
                        name,
                        description,
                        merged.to_string(),
                        now(),
                        id,
                        current.revision
                    ],
                )?;
                id.to_string()
            }
        };
        let saved = self.profile_record(model, Some(&id))?;
        Ok(profile_view(&saved))
    }

    fn export_profile(&self, model: &str, reference: &str) -> Result<Value, ServiceError> {
        let profile = self.profile_record(model, Some(reference))?;
        Ok(json!({
            "format": EXPORT_FORMAT,
            "model_id": model,
            "name": profile.name,
            "description": profile.description,
            "weights": section(&profile.settings, "weights"),
            "params": section(&profile.settings, "params"),
            "solve": section(&profile.settings, "solve"),
        }))
    }

    pub(super) fn profiles_op(&mut self, op: &str, args: &Value) -> Result<Value, ServiceError> {
        let model = || {
            args["model"]
                .as_str()
                .ok_or_else(|| invalid_argument("a model id"))
        };
        let reference = || {
            args["profile"]
                .as_str()
                .filter(|p| !p.is_empty())
                .ok_or_else(|| invalid_argument("a profile id or name"))
        };
        match op {
            "workbench.profile_save" => {
                Ok(json!({"ok": true, "profile": self.save_profile(args)?}))
            }
            "workbench.profile_default" => {
                let model = model()?;
                described(self, model)?;
                let profile = self.profile_record(model, Some(reference()?))?;
                self.conn.execute(
                    "UPDATE wb_profiles SET is_default = (id = ?1) WHERE model = ?2",
                    params![profile.id, model],
                )?;
                let profile = self.profile_record(model, Some(&profile.id))?;
                Ok(json!({"ok": true, "profile": profile_view(&profile)}))
            }
            "workbench.profile_delete" => {
                let model = model()?;
                let profile = self.profile_record(model, Some(reference()?))?;
                if profile.readonly {
                    return Err(ServiceError::new(
                        "read_only",
                        "the Standard profile cannot be deleted",
                    ));
                }
                let user: Option<String> = self
                    .conn
                    .query_row(
                        "SELECT (SELECT name FROM problem_revisions r WHERE r.problem=q.problem ORDER BY revision DESC LIMIT 1)
                         FROM problem_profile q WHERE q.profile=?1 LIMIT 1",
                        params![profile.id],
                        |r| r.get(0),
                    )
                    .optional()?;
                if let Some(user) = user {
                    return Err(ServiceError::new(
                        "in_use",
                        format!("{user} prefers this profile. Choose another one there first."),
                    ));
                }
                self.verify_impact(args, "profile", &profile.id)?;
                self.require_disposable("profile", &profile.id)?;
                self.conn
                    .execute("DELETE FROM wb_profiles WHERE id=?1", params![profile.id])?;
                Ok(json!({"ok": true, "deleted": profile.id}))
            }
            "workbench.profile_export" => {
                let model = model()?;
                let path = args["path"]
                    .as_str()
                    .ok_or_else(|| invalid_argument("an export path"))?;
                let document = self.export_profile(model, reference()?)?;
                Ok(json!({"ok": true, "path": self.write_json(path, &document)?}))
            }
            "workbench.profile_import" => {
                let has_path = args["path"].is_string();
                let has_document = !args["document"].is_null();
                if has_path == has_document {
                    return Err(ServiceError::new(
                        "one_source",
                        "give exactly one of path or document",
                    ));
                }
                let document = match args["path"].as_str() {
                    Some(path) => self.read_json(path)?,
                    None => args["document"].clone(),
                };
                if document["format"] != EXPORT_FORMAT {
                    return Err(ServiceError::new(
                        "invalid_profile",
                        "not an exported workbench profile",
                    ));
                }
                let name = args["name"]
                    .as_str()
                    .filter(|n| !n.is_empty())
                    .or_else(|| document["name"].as_str())
                    .unwrap_or("Imported");
                let save = json!({
                    "model": document["model_id"],
                    "name": name,
                    "description": document["description"],
                    "settings": {
                        "weights": section(&document, "weights"),
                        "params": section(&document, "params"),
                        "solve": section(&document, "solve"),
                    },
                });
                Ok(json!({"ok": true, "profile": self.save_profile(&save)?}))
            }
            _ => Err(ServiceError::new("unknown_op", format!("unknown op {op}"))),
        }
    }
}
