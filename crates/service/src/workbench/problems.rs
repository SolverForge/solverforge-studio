//! A Problem owns its definition, formulations, runs and experiments. It
//! shares models, datasets and sessions by reference; archiving it never
//! deletes any of them.
use super::*;
use studio_project::id::{FormulationId, ProblemId};

// Only these constants may be interpolated as SQL identifiers.
const SHARED: &[&str] = &["model", "dataset", "session"];
const OWNED: &[&str] = &["formulation", "run", "experiment"];
/// The version of `v.digest`: contents are numbered in the order they were
/// first seen, so a file restored to its first content is v1 again.
pub(super) const VERSION: &str = "(SELECT count(*) FROM (SELECT min(rowid) first FROM formulation_versions WHERE formulation=f.id GROUP BY digest)
    WHERE first<=(SELECT min(rowid) FROM formulation_versions WHERE formulation=f.id AND digest=v.digest))";
fn text<'a>(args: &'a Value, key: &str) -> Result<&'a str, ServiceError> {
    args[key]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid_argument(key))
}
fn kind(args: &Value) -> Result<&'static str, ServiceError> {
    SHARED
        .iter()
        .chain(OWNED)
        .copied()
        .find(|k| args["kind"] == *k)
        .ok_or_else(|| invalid_argument("kind"))
}
impl Service {
    pub(super) fn current_problem(&self, id: &str) -> Result<i64, ServiceError> {
        self.conn.query_row("SELECT revision FROM problem_revisions JOIN problems ON id=problem WHERE id=? AND archived=0 ORDER BY revision DESC LIMIT 1",[id],|r|r.get(0)).optional()?.ok_or_else(||ServiceError::new("unknown_problem","Problem no longer available"))
    }
    fn checked_problem<'a>(&self, args: &'a Value) -> Result<(&'a str, i64), ServiceError> {
        let id = text(args, "problem")?;
        let revision = self.current_problem(id)?;
        if args["problem_revision"] != revision {
            return Err(ServiceError::new(
                "conflict",
                "Problem changed. Reload the definition.",
            ));
        }
        Ok((id, revision))
    }
    pub(crate) fn problem_op(&mut self, cmd: &Command) -> Result<Value, ServiceError> {
        let a = &cmd.args;
        match cmd.op.as_str() {
            "problem.list" => {
                let mut stmt=self.conn.prepare("SELECT id,name,revision,definition,updated FROM problems p JOIN problem_revisions r ON r.problem=p.id WHERE archived=0 AND revision=(SELECT max(revision) FROM problem_revisions WHERE problem=p.id) ORDER BY CAST(updated AS INTEGER) DESC,p.rowid DESC")?;
                let items=stmt.query_map([],|r|Ok(json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,"revision":r.get::<_,i64>(2)?,"definition":r.get::<_,String>(3)?,"updated":r.get::<_,String>(4)?})))?.collect::<Result<Vec<_>,_>>()?;
                Ok(json!({"ok":true,"items":items}))
            }
            "problem.get" => {
                let id = text(a, "problem")?;
                let revision = match a.get("problem_revision") {
                    Some(v) => v
                        .as_i64()
                        .ok_or_else(|| invalid_argument("problem_revision"))?,
                    None => self.current_problem(id)?,
                };
                self.problem_record(id, revision)
            }
            "problem.create" | "problem.update" => {
                let name = text(a, "name")?;
                let definition = match a.get("definition") {
                    Some(v) => v.as_str().ok_or_else(|| invalid_argument("definition"))?,
                    None if cmd.op == "problem.create" => "",
                    None => return Err(invalid_argument("definition")),
                };
                let (id, revision) = if cmd.op == "problem.create" {
                    let id = ProblemId::generate().0;
                    self.conn.execute(
                        "INSERT INTO problems(id,updated) VALUES (?,?)",
                        params![id, now()],
                    )?;
                    (id, 1)
                } else {
                    let (id, n) = self.checked_problem(a)?;
                    self.conn.execute(
                        "UPDATE problems SET updated=? WHERE id=?",
                        params![now(), id],
                    )?;
                    (id.to_owned(), n + 1)
                };
                self.conn.execute(
                    "INSERT INTO problem_revisions VALUES (?,?,?,?,?)",
                    params![id, revision, name, definition, now()],
                )?;
                self.problem_record(&id, revision)
            }
            "problem.delete" => {
                let (id, _) = self.checked_problem(a)?;
                self.verify_impact(a, "problem", id)?;
                for k in SHARED {
                    self.conn
                        .execute(&format!("DELETE FROM problem_{k} WHERE problem=?"), [id])?;
                }
                for table in ["problem_builds", "problem_profile"] {
                    self.conn
                        .execute(&format!("DELETE FROM {table} WHERE problem=?"), [id])?;
                }
                self.conn
                    .execute("UPDATE problems SET archived=1 WHERE id=?", [id])?;
                Ok(json!({"ok":true}))
            }
            "formulation.list" => self.targets("formulation", ""),
            "formulation.versions" => self.versions(text(a, "formulation")?),
            "formulation.link" => {
                let problem = text(a, "problem")?;
                self.current_problem(problem)?;
                self.index_formulations()?;
                let id: String = self
                    .conn
                    .query_row(
                        "SELECT id FROM formulations WHERE directory=? AND file=?",
                        [text(a, "directory")?, text(a, "file")?],
                        |r| r.get(0),
                    )
                    .optional()?
                    .ok_or_else(|| invalid_argument("file"))?;
                self.conn.execute(
                    "INSERT OR IGNORE INTO formulation_owner VALUES (?,?)",
                    [&id, problem],
                )?;
                let owner: (String, String) = self.conn.query_row(
                    "SELECT o.problem,(SELECT name FROM problem_revisions WHERE problem=o.problem ORDER BY revision DESC LIMIT 1) FROM formulation_owner o WHERE o.formulation=?",
                    [&id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?;
                if owner.0 != problem {
                    return Err(ServiceError::new(
                        "owned",
                        format!("This file belongs to {}", owner.1),
                    ));
                }
                Ok(json!({"ok":true,"formulation":id}))
            }
            "problem.activity" => {
                let id = text(a, "problem")?;
                self.current_problem(id)?;
                self.index_formulations()?;
                self.activity(id)
            }
            "problem.targets" => {
                let id = text(a, "problem")?;
                self.current_problem(id)?;
                self.targets(kind(a)?, id)
            }
            "problem.link" | "problem.unlink" => {
                let id = text(a, "problem")?;
                self.current_problem(id)?;
                let k = kind(a)?;
                let target = text(a, "target")?;
                if OWNED.contains(&k) {
                    return Err(ServiceError::new(
                        "owned",
                        format!("A {k} belongs to the Problem it was submitted in"),
                    ));
                }
                if cmd.op == "problem.link" {
                    if k == "model" && !catalog(self)?.iter().any(|m| m["model"] == target) {
                        return Err(invalid_argument("model"));
                    }
                    self.conn.execute(&format!("INSERT INTO problem_{k} VALUES (?,?) ON CONFLICT(problem,target) DO NOTHING"),[id,target]).map_err(|e|match e.sqlite_error_code(){Some(rusqlite::ErrorCode::ConstraintViolation)=>invalid_argument("target"),_=>e.into()})?;
                } else {
                    self.conn.execute(
                        &format!("DELETE FROM problem_{k} WHERE problem=? AND target=?"),
                        [id, target],
                    )?;
                }
                Ok(json!({"ok":true}))
            }
            "problem.prefer" => {
                let id = text(a, "problem")?;
                self.current_problem(id)?;
                let model = text(a, "model")?;
                match a["profile"].as_str().filter(|p| !p.is_empty()) {
                    Some(profile) => {
                        let profile = self.profile_record(model, Some(profile))?;
                        self.conn.execute(
                            "INSERT INTO problem_profile VALUES (?1,?2,?3,?4) ON CONFLICT(problem,model) DO UPDATE SET profile=?3,revision=?4",
                            params![id, model, profile.id, profile.revision],
                        )?;
                    }
                    None => {
                        self.conn.execute(
                            "DELETE FROM problem_profile WHERE problem=? AND model=?",
                            [id, model],
                        )?;
                    }
                }
                Ok(json!({"ok":true}))
            }
            "problem.file" => {
                let id = text(a, "problem")?;
                self.current_problem(id)?;
                let target = text(a, "target")?;
                match kind(a)? {
                    "run" => {
                        let experiment: Option<String> = self
                            .conn
                            .query_row("SELECT experiment FROM wb_runs WHERE id=?", [target], |r| {
                                r.get(0)
                            })
                            .optional()?
                            .ok_or_else(|| ServiceError::new("unknown_run", "Run not found"))?;
                        if experiment.is_some() {
                            return Err(ServiceError::new(
                                "owned",
                                "File the experiment this run belongs to",
                            ));
                        }
                        self.file_once("INSERT INTO run_owner SELECT ?2,?1,NULL WHERE NOT EXISTS(SELECT 1 FROM run_owner WHERE run=?2)", id, target)?;
                    }
                    "experiment" => {
                        if !self.conn.query_row(
                            "SELECT EXISTS(SELECT 1 FROM wb_experiments WHERE id=?)",
                            [target],
                            |r| r.get::<_, bool>(0),
                        )? {
                            return Err(ServiceError::new(
                                "unknown_experiment",
                                "Experiment not found",
                            ));
                        }
                        self.file_once("INSERT INTO experiment_owner SELECT ?2,?1,NULL WHERE NOT EXISTS(SELECT 1 FROM experiment_owner WHERE experiment=?2)", id, target)?;
                        self.conn.execute("INSERT OR IGNORE INTO run_owner SELECT id,?1,NULL FROM wb_runs WHERE experiment=?2", [id, target])?;
                    }
                    _ => return Err(invalid_argument("kind")),
                }
                Ok(json!({"ok":true}))
            }
            _ => Err(invalid_argument("operation")),
        }
    }
    fn file_once(&self, sql: &str, problem: &str, target: &str) -> Result<(), ServiceError> {
        if self.conn.execute(sql, [problem, target])? == 0 {
            return Err(ServiceError::new("owned", "Already belongs to a Problem"));
        }
        Ok(())
    }
    /// What happened in this Problem, newest first. An experiment's runs
    /// appear inside it, not beside it; a formulation appears at its latest
    /// version.
    fn activity(&mut self, id: &str) -> Result<Value, ServiceError> {
        let names = self.model_names()?;
        let mut stmt = self.conn.prepare(&format!(
            "SELECT 'run',r.id,coalesce(nullif(r.label,''),nullif(d.name,''),r.model),r.model,r.status,r.created_at,r.rowid,NULL
               FROM wb_runs r JOIN run_owner o ON o.run=r.id LEFT JOIN wb_datasets d ON d.id=r.dataset
              WHERE o.problem=?1 AND r.experiment IS NULL
             UNION ALL
             SELECT 'experiment',e.id,e.name,e.model,
                    (SELECT CASE WHEN sum(status IN ('queued','solving'))>0 THEN 'solving'
                        WHEN sum(status NOT IN ('completed','incomplete'))=count(*) THEN 'failed'
                        WHEN sum(status NOT IN ('completed','incomplete'))>0 THEN sum(status NOT IN ('completed','incomplete'))||' failed'
                        ELSE 'completed' END FROM wb_runs WHERE experiment=e.id),
                    e.created_at,e.rowid,NULL
               FROM wb_experiments e JOIN experiment_owner o ON o.experiment=e.id WHERE o.problem=?1
             UNION ALL
             SELECT 'formulation',f.id,f.file,'v'||{VERSION},'',rv.created_at,f.rowid,p.data_dir
               FROM formulations f JOIN projects p ON p.id=f.directory JOIN formulation_owner o ON o.formulation=f.id
               JOIN formulation_versions v ON v.formulation=f.id JOIN revisions rv ON rv.id=v.revision
              WHERE o.problem=?1 AND v.rowid=(SELECT max(rowid) FROM formulation_versions WHERE formulation=f.id)
             ORDER BY 6 DESC,7 DESC LIMIT 200",
        ))?;
        let mut items = stmt
            .query_map([id], |r| {
                Ok(json!({"kind":r.get::<_,String>(0)?,"id":r.get::<_,String>(1)?,"name":r.get::<_,String>(2)?,
                    "detail":r.get::<_,String>(3)?,"model_name":names.get(&r.get::<_,String>(3)?),"status":r.get::<_,Option<String>>(4)?,"at":r.get::<_,String>(5)?,"path":r.get::<_,Option<String>>(7)?}))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        self.run_outcomes(items.iter_mut().filter(|i| i["kind"] == "run"))?;
        Ok(json!({"ok":true,"items":items,"counts":self.counts(id)?}))
    }
    /// What tells one run of an input from the next: how it ended, and the
    /// profile version recorded with it.
    fn run_outcomes<'a>(
        &self,
        items: impl Iterator<Item = &'a mut Value>,
    ) -> Result<(), ServiceError> {
        let mut query = self.conn.prepare(
            "SELECT r.status,r.score,r.feasible,p.name,r.config->>'profile_revision'
               FROM wb_runs r LEFT JOIN wb_profiles p ON p.id=r.profile WHERE r.id=?1",
        )?;
        for item in items {
            let facts = query.query_row([item["id"].as_str()], |r| {
                Ok(json!({"status":r.get::<_,String>(0)?,"score":r.get::<_,Option<String>>(1)?,
                    "feasible":r.get::<_,Option<bool>>(2)?,"profile_name":r.get::<_,Option<String>>(3)?,
                    "profile_revision":r.get::<_,Option<i64>>(4)?}))
            })?;
            if let (Value::Object(item), Value::Object(facts)) = (item, facts) {
                item.extend(facts);
            }
        }
        Ok(())
    }
    /// The other current Problems that link to each shared record.
    fn also_linked(
        &self,
        kind: &str,
        id: &str,
    ) -> Result<std::collections::HashMap<String, Vec<Value>>, ServiceError> {
        let mut also = std::collections::HashMap::<String, Vec<Value>>::new();
        let mut query = self.conn.prepare(&format!(
            "SELECT l.target,p.id,(SELECT name FROM problem_revisions WHERE problem=p.id ORDER BY revision DESC LIMIT 1)
               FROM problem_{kind} l JOIN problems p ON p.id=l.problem
              WHERE NOT p.archived AND p.id<>?1 ORDER BY 3"
        ))?;
        let mut rows = query.query([id])?;
        while let Some(r) = rows.next()? {
            also.entry(r.get(0)?)
                .or_default()
                .push(json!({"id":r.get::<_,String>(1)?,"name":r.get::<_,String>(2)?}));
        }
        Ok(also)
    }
    fn model_names(&mut self) -> Result<std::collections::HashMap<String, String>, ServiceError> {
        Ok(catalog(self)?
            .iter()
            .filter_map(|m| Some((m["model"].as_str()?.into(), m["name"].as_str()?.into())))
            .collect())
    }
    fn uses_query(kind: &str) -> Option<&'static str> {
        match kind {
            "model" => Some("SELECT r.model FROM wb_runs r JOIN run_owner o ON o.run=r.id WHERE o.problem=?1
                 UNION SELECT e.model FROM wb_experiments e JOIN experiment_owner o ON o.experiment=e.id WHERE o.problem=?1"),
            "dataset" => Some("SELECT r.dataset FROM wb_runs r JOIN run_owner o ON o.run=r.id WHERE o.problem=?1
                 UNION SELECT i.dataset FROM experiment_input i JOIN experiment_owner o ON o.experiment=i.experiment JOIN wb_datasets d ON d.id=i.dataset WHERE o.problem=?1"),
            _=>None,
        }
    }
    fn counts(&self, id: &str) -> Result<Value, ServiceError> {
        let mut counts = Map::new();
        for k in SHARED.iter().chain(OWNED) {
            let table = match OWNED.contains(k) {
                true => format!("{k}_owner"),
                false => format!("problem_{k}"),
            };
            let query = match Self::uses_query(k) {
                Some(used) => format!(
                    "SELECT count(*) FROM (SELECT target FROM {table} WHERE problem=?1 UNION {used})"
                ),
                None => format!("SELECT count(*) FROM {table} WHERE problem=?1"),
            };
            let count: i64 = self.conn.query_row(&query, [id], |r| r.get(0))?;
            counts.insert((*k).into(), json!(count));
        }
        Ok(Value::Object(counts))
    }
    /// Every distinct content of a formulation, newest first, each readable
    /// from the artifact store whatever happened to the file since.
    fn versions(&self, id: &str) -> Result<Value, ServiceError> {
        let mut items = self
            .conn
            .prepare("SELECT v.digest,min(rv.created_at) FROM formulation_versions v JOIN revisions rv ON rv.id=v.revision WHERE v.formulation=? GROUP BY v.digest ORDER BY min(v.rowid)")?
            .query_map([id], |r| Ok(json!({"digest":r.get::<_,String>(0)?,"created_at":r.get::<_,String>(1)?})))?
            .collect::<Result<Vec<_>, _>>()?;
        if items.is_empty() {
            return Err(ServiceError::new(
                "unknown_formulation",
                "Formulation not found",
            ));
        }
        for (n, item) in items.iter_mut().enumerate() {
            item["version"] = json!(n + 1);
        }
        items.reverse();
        Ok(json!({"ok":true,"versions":items}))
    }
    fn problem_record(&self, id: &str, revision: i64) -> Result<Value, ServiceError> {
        self.conn.query_row("SELECT name,definition,created FROM problem_revisions WHERE problem=? AND revision=?",params![id,revision],|r|Ok(json!({"ok":true,"problem":{"id":id,"revision":revision,"name":r.get::<_,String>(0)?,"definition":r.get::<_,String>(1)?,"created":r.get::<_,String>(2)?}}))).optional()?.ok_or_else(||ServiceError::new("unknown_problem","Unknown Problem revision"))
    }
    /// Which of the recorded contents of a file this is: 1 for the first.
    pub(crate) fn formulation_version(
        &self,
        directory: &str,
        file: &str,
        digest: &str,
    ) -> Result<Option<i64>, ServiceError> {
        self.index_formulations()?;
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {VERSION} FROM formulations f JOIN formulation_versions v ON v.formulation=f.id
                      WHERE f.directory=?1 AND f.file=?2 AND v.digest=?3 LIMIT 1"
                ),
                params![directory, file, digest],
                |r| r.get(0),
            )
            .optional()?)
    }
    pub(super) fn index_formulations(&self) -> Result<(), ServiceError> {
        // Include pre-migration snapshots; no need to reopen a user's directory.
        let mut stmt=self.conn.prepare("SELECT r.id,r.project_id,r.digest FROM revisions r JOIN jobs j ON j.id='snapshot-'||r.id WHERE NOT EXISTS(SELECT 1 FROM formulation_index WHERE revision=r.id) ORDER BY r.rowid")?;
        let snapshots = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        for (rev, dir, digest) in snapshots {
            let files = self.artifact_json(&digest)?;
            for (file, sha) in files
                .as_object()
                .ok_or_else(|| invalid_argument("manifest"))?
            {
                if !matches!(
                    file.to_ascii_lowercase().rsplit('.').next(),
                    Some("lp" | "mps")
                ) {
                    continue;
                }
                self.conn.execute(
                    "INSERT OR IGNORE INTO formulations VALUES (?,?,?)",
                    params![FormulationId::generate().0, dir, file],
                )?;
                self.conn.execute("INSERT OR IGNORE INTO formulation_versions SELECT id,?,? FROM formulations WHERE directory=? AND file=?",params![rev,sha.as_str(),dir,file])?;
            }
            self.conn
                .execute("INSERT INTO formulation_index VALUES (?)", [rev])?;
        }
        Ok(())
    }
    fn targets(&mut self, k: &str, id: &str) -> Result<Value, ServiceError> {
        let rows = match k {
            "dataset" => "SELECT id,name,model FROM wb_datasets",
            "run" => {
                "SELECT r.id,coalesce(nullif(r.label,''),nullif(d.name,''),r.model),r.model,r.created_at,r.kind FROM wb_runs r JOIN run_owner o ON o.run=r.id LEFT JOIN wb_datasets d ON d.id=r.dataset WHERE o.problem=?1 ORDER BY r.rowid DESC"
            }
            "experiment" => {
                "SELECT e.id,e.name,e.model FROM wb_experiments e JOIN experiment_owner o ON o.experiment=e.id WHERE o.problem=?1 ORDER BY e.rowid DESC"
            }
            "session" => {
                "SELECT request_id,coalesce(title,session_id,request_id),harness FROM conversations WHERE session_id IS NOT NULL ORDER BY updated_at DESC"
            }
            "formulation" => {
                self.index_formulations()?;
                &format!("SELECT f.id,f.file,p.data_dir,f.directory,v.revision,v.digest,{VERSION},o.problem,
                        (SELECT name FROM problem_revisions WHERE problem=o.problem ORDER BY revision DESC LIMIT 1)
                   FROM formulations f JOIN projects p ON p.id=f.directory JOIN formulation_versions v ON v.formulation=f.id
                   LEFT JOIN formulation_owner o ON o.formulation=f.id
                  WHERE v.rowid=(SELECT max(rowid) FROM formulation_versions WHERE formulation=f.id) AND (?1='' OR o.problem=?1)")
            }
            "model" => "",
            _ => return Err(invalid_argument("kind")),
        };
        let owned = OWNED.contains(&k);
        let linked = if owned {
            Default::default()
        } else {
            self.conn
                .prepare(&format!("SELECT target FROM problem_{k} WHERE problem=?"))?
                .query_map([id], |r| r.get::<_, String>(0))?
                .collect::<Result<std::collections::HashSet<_>, _>>()?
        };
        let used = if let Some(query) = Self::uses_query(k) {
            self.conn
                .prepare(query)?
                .query_map([id], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<std::collections::HashSet<_>>>()?
        } else {
            Default::default()
        };
        let names = match k {
            "run" | "experiment" | "dataset" => self.model_names()?,
            _ => Default::default(),
        };
        let mut items: Vec<Value> = if k == "model" {
            let preferred = self
                .conn
                .prepare("SELECT q.model,q.profile,p.name,q.revision,p.revision FROM problem_profile q JOIN wb_profiles p ON p.id=q.profile WHERE q.problem=?")?
                .query_map([id], |r| Ok((r.get::<_, String>(0)?, json!({"profile":r.get::<_, String>(1)?,"profile_name":r.get::<_, String>(2)?,
                    "profile_revision":r.get::<_, i64>(3)?,"profile_latest":r.get::<_, i64>(4)?}))))?
                .collect::<Result<std::collections::HashMap<_, _>, _>>()?;
            catalog(self)?.iter().map(|m|{
                let key = m["model"].as_str().unwrap_or_default();
                let mut item = json!({"id":m["model"],"name":m["name"],"detail":m["model"],"linked":linked.contains(key),"used":used.contains(key)});
                if let Some(Value::Object(profile)) = preferred.get(key) {
                    item.as_object_mut().unwrap().extend(profile.clone());
                }
                item
            }).collect()
        } else {
            let mut stmt = self.conn.prepare(rows)?;
            let bound: &[&dyn rusqlite::ToSql] = if owned { &[&id] } else { &[] };
            let owned = owned && !id.is_empty();
            stmt.query_map(bound,|r|{
                let key:String=r.get(0)?;let name:String=r.get(1)?;
                let mut item=json!({"id":key,"name":if name.is_empty(){&key}else{&name},"detail":r.get::<_,Option<String>>(2)?,"linked":owned||linked.contains(&key)});
                if k=="dataset" { item["used"]=json!(used.contains(&key)); }
                if let Some(name)=item["detail"].as_str().and_then(|m|names.get(m)){item["model_name"]=json!(name);}
                if k=="run"{item["created_at"]=json!(r.get::<_,String>(3)?);item["operation"]=json!(r.get::<_,String>(4)?);}
                if k=="formulation"{item["directory"]=json!(r.get::<_,String>(3)?);item["revision"]=json!(r.get::<_,String>(4)?);item["digest"]=json!(r.get::<_,String>(5)?);item["version"]=json!(r.get::<_,i64>(6)?);item["problem"]=json!(r.get::<_,Option<String>>(7)?);item["problem_name"]=json!(r.get::<_,Option<String>>(8)?);}
                Ok(item)
            })?.collect::<Result<_,_>>()?
        };
        if k == "run" {
            self.run_outcomes(items.iter_mut())?;
        } else if !id.is_empty() && matches!(k, "model" | "dataset") {
            let also = self.also_linked(k, id)?;
            for item in &mut items {
                item["also"] = json!(
                    item["id"]
                        .as_str()
                        .and_then(|key| also.get(key))
                        .unwrap_or(&Vec::new())
                );
            }
        }
        let counts = if id.is_empty() {
            json!({})
        } else {
            self.counts(id)?
        };
        Ok(json!({"ok":true,"items":items,"counts":counts}))
    }
}

impl Service {
    /// The profile a submission uses: the one it names, at the version it
    /// names, else the exact version its Problem prefers, else the default.
    pub(super) fn submitted_profile(
        &self,
        args: &Value,
        model: &str,
        named: &str,
    ) -> Result<profiles::Profile, ServiceError> {
        let preferred: Option<(String, i64)> = match args["problem"].as_str() {
            Some(problem) if named.is_empty() => self
                .conn
                .query_row(
                    "SELECT profile,revision FROM problem_profile WHERE problem=? AND model=?",
                    [problem, model],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?,
            _ => None,
        };
        let chosen = match args.get("profile_revision").filter(|v| !v.is_null()) {
            None => preferred,
            Some(_) if named.is_empty() => {
                return Err(invalid_argument("a profile with its revision"));
            }
            Some(revision) => Some((
                named.to_owned(),
                revision
                    .as_i64()
                    .ok_or_else(|| invalid_argument("profile_revision"))?,
            )),
        };
        let Some((id, revision)) = chosen else {
            return self.profile_record(model, Some(named));
        };
        let mut profile = self.profile_record(model, Some(&id))?;
        let settings: String = self
            .conn
            .query_row(
                "SELECT settings FROM wb_profile_versions WHERE profile=? AND revision=?",
                params![profile.id, revision],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| {
                ServiceError::new(
                    "unknown_profile",
                    format!("{} has no version {revision}", profile.name),
                )
            })?;
        profile.settings = serde_json::from_str(&settings)
            .map_err(|e| ServiceError::new("storage", e.to_string()))?;
        profile.revision = revision;
        Ok(profile)
    }
    // Called inside the same transaction as the write and its retry receipt.
    pub(crate) fn associate_output(&self, cmd: &Command, out: &Value) -> Result<(), ServiceError> {
        if !matches!(
            cmd.op.as_str(),
            "workbench.model_register"
                | "workbench.dataset_create"
                | "workbench.dataset_patch"
                | "workbench.fill_apply"
                | "workbench.move_apply"
                | "formulation.save_candidate"
        ) || (cmd.args.get("problem").is_none() && cmd.args.get("problem_revision").is_none())
        {
            return Ok(());
        }
        let (id, _) = self.checked_problem(&cmd.args)?;
        let (table, key) = if cmd.op == "formulation.save_candidate" {
            ("dataset", &out["child_dataset"]["id"])
        } else if cmd.op != "workbench.model_register" {
            ("dataset", &out["dataset"]["id"])
        } else if out["build"].is_object() {
            ("builds", &out["build"]["id"])
        } else {
            ("model", &out["model"]["id"])
        };
        self.conn.execute(
            &format!("INSERT OR IGNORE INTO problem_{table} VALUES (?,?)"),
            [
                id,
                key.as_str()
                    .ok_or_else(|| invalid_argument("output identity"))?,
            ],
        )?;
        Ok(())
    }
    pub(super) fn pin_problem(
        &self,
        cmd: &Command,
        k: &str,
        target: &str,
    ) -> Result<(), ServiceError> {
        // An experiment's runs belong where the experiment does.
        if cmd.op == "workbench.experiment_final" {
            self.conn.execute("INSERT INTO run_owner SELECT ?,problem,revision FROM experiment_owner WHERE experiment=?",[target,text(&cmd.args,"experiment")?])?;
        } else if cmd.args.get("problem").is_some() || cmd.args.get("problem_revision").is_some() {
            let (id, n) = self.checked_problem(&cmd.args)?;
            self.conn.execute(
                &format!("INSERT INTO {k}_owner VALUES (?,?,?)"),
                params![target, id, n],
            )?;
            self.conn.execute(
                "UPDATE problems SET updated=? WHERE id=?",
                params![now(), id],
            )?;
            // Work done here uses its model and dataset here.
            if k == "run" {
                self.conn.execute(
                    "INSERT OR IGNORE INTO problem_model SELECT ?1,model FROM wb_runs WHERE id=?2",
                    [id, target],
                )?;
                self.conn.execute("INSERT OR IGNORE INTO problem_dataset SELECT ?1,dataset FROM wb_runs WHERE id=?2", [id, target])?;
            }
        }
        Ok(())
    }
}
