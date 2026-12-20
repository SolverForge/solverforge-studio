//! Branch a registered model without writing to the practitioner's checkout.
use super::*;

impl Service {
    pub(in crate::workbench) fn variant(
        &self,
        args: &Value,
        op: &str,
    ) -> Result<Value, ServiceError> {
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
            return Ok(json!({"ok":true,"revision":revision,"sources":sources}));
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
        let record = json!({"parent":id,"revision":revision,"variant":candidate,"changes":changes});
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
        Ok(json!({"ok":true,"path":destination,"record":record}))
    }
}
