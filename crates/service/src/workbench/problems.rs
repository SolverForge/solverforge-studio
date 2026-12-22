//! A Problem owns definitions and references, never the resources themselves.
use super::*;
use studio_project::id::{FormulationId, ProblemId};

// Only these constants may be interpolated as SQL identifiers.
const KINDS: &[&str] = &[
    "model",
    "dataset",
    "run",
    "experiment",
    "directory",
    "session",
    "artifact",
    "formulation",
];
fn text<'a>(args: &'a Value, key: &str) -> Result<&'a str, ServiceError> {
    args[key]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid_argument(key))
}
fn kind(args: &Value) -> Result<&'static str, ServiceError> {
    KINDS
        .iter()
        .copied()
        .find(|k| args["kind"] == *k)
        .ok_or_else(|| invalid_argument("kind"))
}
impl Service {
    fn current_problem(&self, id: &str) -> Result<i64, ServiceError> {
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
                let mut stmt=self.conn.prepare("SELECT id,name,revision FROM problems p JOIN problem_revisions r ON r.problem=p.id WHERE archived=0 AND revision=(SELECT max(revision) FROM problem_revisions WHERE problem=p.id) ORDER BY CAST(updated AS INTEGER) DESC,p.rowid DESC")?;
                let items=stmt.query_map([],|r|Ok(json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,"revision":r.get::<_,i64>(2)?})))?.collect::<Result<Vec<_>,_>>()?;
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
                for k in KINDS {
                    self.conn
                        .execute(&format!("DELETE FROM problem_{k} WHERE problem=?"), [id])?;
                }
                self.conn
                    .execute("DELETE FROM problem_builds WHERE problem=?", [id])?;
                self.conn
                    .execute("UPDATE problems SET archived=1 WHERE id=?", [id])?;
                Ok(json!({"ok":true}))
            }
            "formulation.list" => self.targets("formulation", ""),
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
                    "INSERT OR IGNORE INTO problem_formulation VALUES (?,?)",
                    [problem, &id],
                )?;
                Ok(json!({"ok":true,"formulation":id}))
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
            _ => Err(invalid_argument("operation")),
        }
    }
    fn problem_record(&self, id: &str, revision: i64) -> Result<Value, ServiceError> {
        self.conn.query_row("SELECT name,definition,created FROM problem_revisions WHERE problem=? AND revision=?",params![id,revision],|r|Ok(json!({"ok":true,"problem":{"id":id,"revision":revision,"name":r.get::<_,String>(0)?,"definition":r.get::<_,String>(1)?,"created":r.get::<_,String>(2)?}}))).optional()?.ok_or_else(||ServiceError::new("unknown_problem","Unknown Problem revision"))
    }
    fn index_formulations(&self) -> Result<(), ServiceError> {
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
                "SELECT r.id,coalesce(nullif(r.label,''),nullif(d.name,''),r.model),r.model,r.created_at,r.kind FROM wb_runs r LEFT JOIN wb_datasets d ON d.id=r.dataset ORDER BY r.rowid DESC"
            }
            "experiment" => "SELECT id,name,model FROM wb_experiments ORDER BY rowid DESC",
            "directory" => "SELECT id,name,data_dir FROM projects",
            "session" => {
                "SELECT request_id,coalesce(title,session_id,request_id),harness FROM conversations WHERE session_id IS NOT NULL ORDER BY updated_at DESC"
            }
            "artifact" => "SELECT sha256,sha256,size||' B' FROM artifacts",
            "formulation" => {
                self.index_formulations()?;
                "SELECT f.id,f.file,p.data_dir,f.directory,v.revision,v.digest FROM formulations f JOIN projects p ON p.id=f.directory JOIN formulation_versions v ON v.formulation=f.id WHERE v.rowid=(SELECT max(rowid) FROM formulation_versions WHERE formulation=f.id)"
            }
            "model" => "",
            _ => return Err(invalid_argument("kind")),
        };
        let linked = self
            .conn
            .prepare(&format!("SELECT target FROM problem_{k} WHERE problem=?"))?
            .query_map([id], |r| r.get::<_, String>(0))?
            .collect::<Result<std::collections::HashSet<_>, _>>()?;
        let items: Vec<Value> = if k == "model" {
            catalog(self)?.iter().map(|m|json!({"id":m["model"],"name":m["name"],"detail":m["model"],"linked":linked.contains(m["model"].as_str().unwrap_or_default())})).collect()
        } else {
            self.conn.prepare(rows)?.query_map([],|r|{
                let key:String=r.get(0)?;let name:String=r.get(1)?;
                let mut item=json!({"id":key,"name":if name.is_empty(){&key}else{&name},"detail":r.get::<_,Option<String>>(2)?,"linked":linked.contains(&key)});
                if k=="run"{item["created_at"]=json!(r.get::<_,String>(3)?);item["operation"]=json!(r.get::<_,String>(4)?);}
                if k=="formulation"{item["directory"]=json!(r.get::<_,String>(3)?);item["revision"]=json!(r.get::<_,String>(4)?);item["digest"]=json!(r.get::<_,String>(5)?);}
                Ok(item)
            })?.collect::<Result<_,_>>()?
        };
        let mut counts = Map::new();
        if !id.is_empty() {
            for k in KINDS {
                let count: i64 = self.conn.query_row(
                    &format!("SELECT count(*) FROM problem_{k} WHERE problem=?"),
                    [id],
                    |r| r.get(0),
                )?;
                counts.insert((*k).into(), json!(count));
            }
        }
        Ok(json!({"ok":true,"items":items,"counts":counts}))
    }
}

impl Service {
    // Called inside the same transaction as the write and its retry receipt.
    pub(crate) fn associate_output(&self, cmd: &Command, out: &Value) -> Result<(), ServiceError> {
        if !matches!(
            cmd.op.as_str(),
            "workbench.model_register" | "workbench.dataset_create" | "workbench.dataset_patch"
        ) || (cmd.args.get("problem").is_none() && cmd.args.get("problem_revision").is_none())
        {
            return Ok(());
        }
        let (id, _) = self.checked_problem(&cmd.args)?;
        let (table, key) = if cmd.op != "workbench.model_register" {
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
        if cmd.op == "workbench.experiment_final" {
            self.conn.execute("INSERT INTO run_origin SELECT ?,problem,revision FROM experiment_origin WHERE experiment=?",[target,text(&cmd.args,"experiment")?])?;
            self.conn.execute("INSERT INTO problem_run SELECT problem,run FROM run_origin JOIN problems ON problems.id=problem WHERE run=? AND archived=0",[target])?;
        } else if cmd.args.get("problem").is_some() || cmd.args.get("problem_revision").is_some() {
            let (id, n) = self.checked_problem(&cmd.args)?;
            self.conn.execute(
                &format!("INSERT INTO {k}_origin VALUES (?,?,?)"),
                params![target, id, n],
            )?;
            self.conn.execute(
                &format!("INSERT INTO problem_{k} VALUES (?,?)"),
                [id, target],
            )?;
        }
        Ok(())
    }
}
