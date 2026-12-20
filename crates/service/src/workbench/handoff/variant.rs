//! Branch a registered model without writing to the practitioner's checkout.
use super::*;

impl Service {
    pub(in crate::workbench) fn variant(
        &self,
        args: &Value,
        op: &str,
        actor: &str,
    ) -> Result<Value, ServiceError> {
        let draft = args["id"].as_str();
        if args.get("id").is_some() && draft.is_none_or(str::is_empty) {
            return Err(invalid_argument("a draft id"));
        }
        let stale = || ServiceError::new("stale", "Draft changed or removed. Reload drafts.");
        if op == "workbench.variant_drafts" {
            let mut query = self.conn.prepare(
                "SELECT id,parent,revision,edits,proposed_by,updated FROM wb_variant_drafts
                 WHERE ?1 IS NULL OR parent=?1 ORDER BY updated DESC,rowid DESC",
            )?;
            let mut rows = query.query([args["model"].as_str()])?;
            let mut drafts = Vec::new();
            while let Some(row) = rows.next()? {
                let edits: Value = serde_json::from_str(&row.get::<_, String>(3)?)
                    .map_err(|e| ServiceError::new("storage", e.to_string()))?;
                drafts.push(
                    json!({"id":row.get::<_, String>(0)?,"parent":row.get::<_, String>(1)?,
                    "revision":row.get::<_, String>(2)?,"edits":edits,
                    "proposed_by":row.get::<_, String>(4)?,"updated":row.get::<_, String>(5)?}),
                );
            }
            return Ok(json!({"ok":true,"drafts":drafts}));
        }
        if op == "workbench.variant_draft_discard" {
            let key = draft.ok_or_else(|| invalid_argument("a draft id"))?;
            if self
                .conn
                .execute("DELETE FROM wb_variant_drafts WHERE id=?1", [key])?
                == 0
            {
                return Err(stale());
            }
            return Ok(json!({"ok":true,"discarded":key}));
        }
        let id = args["model"]
            .as_str()
            .ok_or_else(|| invalid_argument("a registered model"))?;
        let source: String = self
            .conn
            .query_row(
                "SELECT source FROM wb_models WHERE id=?1 AND engine != ''",
                [id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| invalid_argument("a built custom model"))?;
        let data = self.service_dir();
        let root = guards::project_dir(&source, data.as_deref())?;
        if root != Path::new(&source) {
            return Err(invalid_argument("the original model directory"));
        }
        let mut files = source::variant_project(&root)
            .map_err(|e| ServiceError::new("unsupported_source", e.to_string()))?;
        let revision = source::digest(&files);
        let editable = |name: &str| name.ends_with(".rs") || name == "solver.toml";
        if op == "workbench.variant_source" {
            let mut sources = serde_json::Map::new();
            for (key, bytes) in files {
                let name = &key["model/".len()..];
                if editable(name) {
                    sources.insert(
                        name.to_owned(),
                        Value::String(
                            String::from_utf8(bytes)
                                .map_err(|_| invalid_argument("UTF-8 source"))?,
                        ),
                    );
                }
            }
            let comparison = self
                .conn
                .query_row(
                    "SELECT b.parent_model,b.correctness,p.build_digest FROM wb_models m
                 JOIN wb_builds b ON b.model=m.id AND b.engine=m.engine
                 JOIN wb_models original ON original.id=b.parent_model
                 JOIN wb_builds p ON p.model=original.id AND p.engine=original.engine
                 WHERE m.id=?1",
                    [id],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, Option<String>>(1)?,
                            r.get::<_, String>(2)?,
                        ))
                    },
                )
                .optional()?;
            let mut answer = json!({"ok":true,"revision":revision,"sources":sources});
            if let Some((parent, stored, digest)) = comparison {
                let mut query=self.conn.prepare("SELECT id,name FROM wb_datasets WHERE model=?1 AND held_out=0 ORDER BY name,id")?;
                let choices = query
                    .query_map([&parent], |r| {
                        Ok(json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?}))
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                let previous = datasets::parse(stored, Value::Null);
                answer["parent"] = json!(parent);
                answer["datasets"] = json!(choices);
                if previous["parent_digest"] == digest {
                    answer["check"] = previous;
                }
            }
            return Ok(answer);
        }
        if args["revision"] != revision {
            return Err(ServiceError::new(
                "stale",
                "Model files changed. Reopen the source before creating a variant.",
            ));
        }
        let edits = args["edits"]
            .as_object()
            .ok_or_else(|| invalid_argument("a map of changed files"))?;
        let mut changes = Vec::new();
        let saving = op == "workbench.variant_draft_save";
        let review = op == "workbench.variant_review";
        let mut patch = String::new();
        for (name, value) in edits {
            let old = files
                .get_mut(&format!("model/{name}"))
                .filter(|_| editable(name))
                .ok_or_else(|| invalid_argument("an existing Rust source file or solver.toml"))?;
            let text = value
                .as_str()
                .filter(|s| !s.contains('\0'))
                .ok_or_else(|| invalid_argument("source text"))?;
            if old != text.as_bytes() {
                if saving {
                    *old = text.as_bytes().to_vec();
                    changes.push(json!(name));
                    continue;
                }
                let before =
                    std::str::from_utf8(old).map_err(|_| invalid_argument("UTF-8 source"))?;
                let diff = similar::TextDiff::configure()
                    .timeout(Duration::from_secs(1))
                    .diff_lines(before, text);
                if review {
                    let mut hunks = Vec::new();
                    for group in diff.grouped_ops(3) {
                        for op in group {
                            for change in diff.iter_changes(&op) {
                                let prefix = match change.tag() {
                                    similar::ChangeTag::Equal => ' ',
                                    similar::ChangeTag::Delete => '-',
                                    similar::ChangeTag::Insert => '+',
                                };
                                hunks.push(format!("{prefix}{}", change.value()));
                            }
                        }
                    }
                    changes.push(json!({"file":name,"before_sha256":hex_digest(old),
                        "after_sha256":hex_digest(text.as_bytes()),"hunks":hunks}));
                } else {
                    patch.push_str(
                        &diff
                            .unified_diff()
                            .header(&format!("a/{name}"), &format!("b/{name}"))
                            .to_string(),
                    );
                    changes.push(json!({"file":name,"before":hex_digest(old),"after":hex_digest(text.as_bytes())}));
                }
                *old = text.as_bytes().to_vec();
            }
        }
        if changes.is_empty() || files.values().map(Vec::len).sum::<usize>() > 32 * 1024 * 1024 {
            return Err(invalid_argument("a changed model of at most 32 MiB"));
        }
        if saving {
            // Replace the key on each save: a stale editor cannot overwrite another revision.
            let key: String = if let Some(key) = draft {
                self.conn
                    .query_row(
                        "UPDATE wb_variant_drafts SET id=lower(hex(randomblob(16))), edits=?4,
                     updated=strftime('%Y-%m-%dT%H:%M:%fZ','now')
                     WHERE id=?1 AND parent=?2 AND revision=?3 RETURNING id",
                        params![key, id, revision, args["edits"].to_string()],
                        |r| r.get(0),
                    )
                    .optional()?
                    .ok_or_else(stale)?
            } else {
                self.conn.query_row(
                    "INSERT INTO wb_variant_drafts(parent,revision,edits,proposed_by)
                     VALUES (?1,?2,?3,?4) RETURNING id",
                    params![id, revision, args["edits"].to_string(), actor],
                    |r| r.get(0),
                )?
            };
            return Ok(json!({"ok":true,"id":key}));
        }
        let candidate = source::digest(&files);
        if review {
            return Ok(json!({"ok":true,"revision":revision,"variant":candidate,
                "changes":changes,"dependencies":"unchanged","network":"none"}));
        }
        let path = args["path"]
            .as_str()
            .filter(|s| Path::new(s).is_absolute())
            .ok_or_else(|| invalid_argument("a new absolute folder path"))?;
        let parent = Path::new(path)
            .parent()
            .and_then(Path::to_str)
            .ok_or_else(|| invalid_argument("a parent directory"))?;
        if guards::project_dir(parent, data.as_deref())?.starts_with(&root) {
            return Err(invalid_argument("a folder outside the original project"));
        }
        let proposed_by = if let Some(key) = draft {
            self.conn.query_row(
                "SELECT proposed_by FROM wb_variant_drafts WHERE id=?1 AND parent=?2 AND revision=?3 AND edits=?4",
                params![key,id,revision,args["edits"].to_string()], |r| r.get::<_, String>(0),
            ).optional()?.ok_or_else(stale)?
        } else {
            actor.to_owned()
        };
        let record = json!({"parent":id,"revision":revision,"variant":candidate,"changes":changes,
            "accepted_by":actor,"proposed_by":proposed_by});
        let provenance = record.to_string();
        let mut output: Vec<_> = files
            .iter()
            .map(|(key, bytes)| (&key["model/".len()..], bytes.as_slice()))
            .collect();
        output.push(("studio-variant.json", provenance.as_bytes()));
        let destination = crate::optimizer::export_files(path, data.as_deref(), &output)?;
        self.conn.execute(
            "INSERT OR REPLACE INTO wb_variants(path,parent,revision,candidate,changes,patch) VALUES (?1,?2,?3,?4,?5,?6)",
            params![destination,id,revision,candidate,record["changes"].to_string(),patch],
        )?;
        if let Some(key) = draft {
            self.conn
                .execute("DELETE FROM wb_variant_drafts WHERE id=?1", [key])?;
        }
        Ok(json!({"ok":true,"path":destination,"record":record}))
    }
}
