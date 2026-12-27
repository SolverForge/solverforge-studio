//! Experiment orchestration. The pinned host alone evaluates candidate plans.
use super::*;

fn selection(value: &Value, code: &str) -> Result<Vec<String>, ServiceError> {
    let bad = || ServiceError::new(code, "Select at least one valid ID");
    let mut ids = Vec::new();
    for id in value.as_array().filter(|v| !v.is_empty()).ok_or_else(bad)? {
        let id = id
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(bad)?
            .to_owned();
        if !ids.contains(&id) {
            ids.push(id);
        }
        if ids.len() > 200 {
            return Err(too_many());
        }
    }
    Ok(ids)
}
fn too_many() -> ServiceError {
    ServiceError::new(
        "too_many_runs",
        "An experiment may queue at most 200 solves",
    )
}

fn repetitions(args: &Value) -> Result<u64, ServiceError> {
    args.get("repeats")
        .map_or(Some(1), Value::as_u64)
        .filter(|n| (1..=20).contains(n))
        .ok_or_else(|| ServiceError::new("invalid_repeats", "Choose 1–20 repeats"))
}

#[derive(serde::Deserialize, serde::Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Version {
    model: String,
    build: String,
    profile: String,
}

fn requested_versions(
    args: &Value,
    model: &str,
    build: &str,
) -> Result<Vec<Version>, ServiceError> {
    let Some(input) = args.get("versions") else {
        return Ok(selection(&args["profiles"], "invalid_profiles")?
            .into_iter()
            .map(|profile| Version {
                model: model.to_owned(),
                build: build.to_owned(),
                profile,
            })
            .collect());
    };
    let invalid = || ServiceError::new("invalid_versions", "Select profiles or pinned versions");
    if args.get("profiles").is_some() {
        return Err(invalid());
    }
    let entries = input
        .as_array()
        .filter(|v| !v.is_empty())
        .ok_or_else(invalid)?;
    if entries.len() > 200 {
        return Err(too_many());
    }
    entries
        .iter()
        .map(|entry| {
            let version: Version = serde_json::from_value(entry.clone()).map_err(|_| invalid())?;

            if version.profile.trim().is_empty() {
                return Err(invalid());
            }
            Ok(version)
        })
        .collect()
}

struct MatrixPlan {
    response: Value,
    versions: Vec<Version>,
    engines: std::collections::BTreeMap<String, PathBuf>,
    judge_build: String,
}

struct MatrixColumns<'a> {
    repetition: u64,
    plan: &'a MatrixPlan,
    overrides: &'a Value,
    priority: i64,
}
impl Service {
    pub(super) fn compatible_engine(
        &self,
        model: &str,
        build: &str,
        selected: &str,
        digest: &str,
    ) -> Result<PathBuf, ServiceError> {
        if digest == build && model == selected {
            return engine_for(&self.conn, model);
        }
        let unavailable = || {
            ServiceError::new(
                "incompatible_versions",
                "The selected build is unavailable or has changed",
            )
        };
        let path: String = self.conn.query_row(
                    "SELECT engine FROM wb_builds WHERE model=?1 AND build_digest=?2 AND status='done' AND engine IS NOT NULL ORDER BY rowid DESC LIMIT 1",
                    params![selected,digest], |r| r.get(0),
                ).optional()?.ok_or_else(unavailable)?;
        // An older build of the same model can declare different data too.
        if !self.conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM wb_builds child JOIN wb_builds parent
                 ON parent.model IN (child.model,child.parent_model) AND child.domain_digest=parent.domain_digest
                 WHERE child.model=?1 AND child.build_digest=?2 AND parent.model=?3 AND parent.build_digest=?4
                 AND child.status='done' AND parent.status='done')",
                params![selected,digest,model,build], |row| row.get::<_,bool>(0),
            )? {
                return Err(ServiceError::new("incompatible_versions", "Select a build of this model or a variant with the same data schema"));
            }
        let path = PathBuf::from(path);
        if engine_digest(&path).map_err(|_| unavailable())? != digest {
            return Err(unavailable());
        }
        Ok(path)
    }

    pub(super) fn version_choices(&self, model: &str) -> Result<Value, ServiceError> {
        let current = engine_digest(&engine_for(&self.conn, model)?)?;
        let mut builds = vec![(model.to_owned(), current.clone())];
        let mut query = self.conn.prepare(
            "SELECT b.model,b.build_digest FROM wb_builds b
             WHERE b.status='done' AND b.build_digest IS NOT NULL AND
             ?1 IN (b.model,b.parent_model) AND EXISTS(
                 SELECT 1 FROM wb_builds p WHERE p.model=?1 AND p.build_digest=?2
                 AND p.domain_digest=b.domain_digest AND p.status='done')
             ORDER BY b.created_at DESC,b.rowid DESC",
        )?;
        for row in query.query_map(params![model, current], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })? {
            let pair = row?;
            if !builds.contains(&pair) {
                builds.push(pair);
            }
        }
        let mut choices = Vec::new();
        for (index, (owner, build)) in builds.into_iter().enumerate() {
            for profile in self.profiles_of(&owner)? {
                choices.push(json!({"version":{"model":owner,"build":build,"profile":profile.id},
                    "name":profile.name,"current":index==0,"selected":index==0 && profile.readonly}));
            }
        }
        Ok(Value::Array(choices))
    }

    fn experiment_selection(
        &self,
        args: &Value,
    ) -> Result<(Vec<String>, Vec<String>), ServiceError> {
        let requested = selection(&args["datasets"], "invalid_datasets")?;
        let mut active = Vec::new();
        let mut held = Vec::new();
        let mut model = None;
        for id in requested {
            let dataset = self.dataset_record(&id)?;
            if model.as_ref().is_some_and(|m| m != &dataset.model) {
                return Err(ServiceError::new(
                    "mixed_models",
                    "Use datasets from one model",
                ));
            }
            model = Some(dataset.model);
            if dataset.held_out {
                held.push(id);
            } else {
                active.push(id);
            }
        }
        if active.is_empty() {
            return Err(ServiceError::new(
                "all_held_out",
                format!(
                    "All {} selected datasets are held out. Include a working dataset.",
                    held.len()
                ),
            ));
        }
        Ok((active, held))
    }
    /// Preview only: read stored profiles without seeding the Standard row.
    pub(super) fn experiment_plan(&self, args: &Value) -> Result<Value, ServiceError> {
        let (datasets, held) = self.experiment_selection(args)?;
        Ok(self.matrix_plan(args, &datasets, held.len())?.response)
    }

    fn matrix_plan(
        &self,
        args: &Value,
        datasets: &[String],
        held_count: usize,
    ) -> Result<MatrixPlan, ServiceError> {
        let repeats = repetitions(args)?;
        let model = self.wb_dataset(&datasets[0])?.0;
        let engine = engine_for(&self.conn, &model)?;
        let build = engine_digest(&engine)?;
        let mut engines = std::collections::BTreeMap::from([(build.clone(), engine)]);
        let references = requested_versions(args, &model, &build)?;
        // Check the judge and each distinct optimizer once, including variants.
        let mut checked = std::collections::BTreeSet::from([model.as_str()]);
        self.require_current_build(&model)?;
        for version in &references {
            if checked.insert(version.model.as_str()) {
                self.require_current_build(&version.model)?;
            }
        }
        let resolve = |model: &str, name: &str| -> Result<(String, Value, i64), ServiceError> {
            let stored = self.profiles_of(model)?;
            let standard = format!("{model}-standard");
            if let Some(record) = stored
                .iter()
                .find(|p| p.id == name)
                .or_else(|| stored.iter().find(|p| p.name == name))
            {
                Ok((record.id.clone(), record.settings.clone(), record.revision))
            } else if name == "Standard" || name == standard {
                Ok((standard.clone(), settings::standard(), 1))
            } else {
                Err(ServiceError::new(
                    "unknown_profile",
                    format!("Unknown profile: {name}"),
                ))
            }
        };
        let judge = resolve(
            &model,
            args["judge"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("Standard"),
        )?;
        let mut versions = Vec::new();
        for mut version in references {
            if version.model != model || !engines.contains_key(&version.build) {
                let path =
                    self.compatible_engine(&model, &build, &version.model, &version.build)?;
                engines.insert(version.build.clone(), path);
            }
            let (id, settings, revision) = resolve(&version.model, &version.profile)?;
            version.profile = id;
            if !versions.iter().any(|(v, _, _)| v == &version) {
                versions.push((version, settings, revision));
            }
        }
        let count = datasets.len() * versions.len() * repeats as usize;
        if count > 200 {
            return Err(too_many());
        }
        let overrides = settings::check(args.get("overrides"))?;
        let budget = |key: &str| {
            args[key]
                .as_u64()
                .filter(|v| (1..=i32::MAX as u64).contains(v))
                .ok_or_else(|| invalid_argument(key))
        };
        let wall = budget("budget_wall_s")?;
        let cpu = budget("budget_cpu_s")?;
        let memory = if args.get("memory_mb_per_run").is_some() {
            budget("memory_mb_per_run")?
        } else {
            4096
        };
        if !(32..=1048576).contains(&memory) {
            return Err(invalid_argument("memory_mb_per_run"));
        }
        let disk = if args.get("disk_mb").is_some() {
            budget("disk_mb")?
        } else {
            1024
        };
        let mut matrix = Vec::new();
        let mut total = 0u64;
        let overflow = || invalid_argument("a representable experiment duration");
        let mut widths = Vec::new();
        for dataset in datasets {
            let (current, _, own, _) = self.wb_dataset(dataset)?;
            if current != model {
                return Err(ServiceError::new(
                    "mixed_models",
                    "Use datasets from one model",
                ));
            }
            for (version, settings, _) in &versions {
                let (config, _) = self.layered(dataset, settings, &overrides, &own)?;
                let solve = &config["solve"];
                let seconds = solve["seconds"]
                    .as_u64()
                    .ok_or_else(|| invalid_argument("a time limit for every run"))?;
                let cores = solve["cores"].as_u64().unwrap_or(1);
                let cost = seconds
                    .checked_mul(cores)
                    .and_then(|n| n.checked_mul(repeats))
                    .ok_or_else(overflow)?;
                total = total.checked_add(cost).ok_or_else(overflow)?;
                matrix.push(json!({"dataset":dataset,"profile":version.profile,"version":version,"cores":cores,"seconds":seconds,"repeats":repeats,"cpu_s":cost}));
                widths.push((cores, seconds));
            }
        }
        // Estimate on an idle queue with the same FIFO order and slot limit.
        let cores = Allocation::available()?.len();
        let mut free = vec![0u64; cores];
        let mut slots = vec![0u64; self.queue.slots().min(cores)];
        let mut last_start = 0;
        for _ in 0..repeats {
            for &(width, seconds) in &widths {
                if width == 0 || width > cores as u64 {
                    return Err(ServiceError::new(
                        "limits_unavailable",
                        format!("Requested {width} cores, {cores} available"),
                    ));
                }
                free.sort_unstable();
                slots.sort_unstable();
                last_start = last_start.max(free[width as usize - 1]).max(slots[0]);
                let end = last_start.checked_add(seconds).ok_or_else(overflow)?;
                slots[0] = end;
                free[..width as usize].fill(end);
            }
        }
        let elapsed = slots.into_iter().max().unwrap_or(0);
        let inputs = args["datasets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|id| self.input_choice(id, &args["checks"][id]))
            .collect::<Result<Vec<_>, _>>()?;
        let token = hex_digest(
            json!([
                inputs,
                versions,
                judge,
                build,
                overrides,
                repeats,
                cpu,
                wall,
                disk,
                memory,
                args["priority"],
                args["problem"],
                args["problem_revision"],
                road_network_block(&self.conn)?
            ])
            .to_string()
            .as_bytes(),
        );
        let versions: Vec<_> = versions
            .into_iter()
            .map(|(version, _, _)| version)
            .collect();
        let mut warning = None;
        for version in &versions {
            let row = self
                .conn
                .query_row(
                    "SELECT correctness FROM wb_builds WHERE model=?1 AND build_digest=?2
                 AND status='done' AND parent_model IS NOT NULL ORDER BY rowid DESC LIMIT 1",
                    params![version.model, version.build],
                    |r| r.get::<_, Option<String>>(0),
                )
                .optional()?;
            if let Some(record) = row {
                let check = datasets::parse(record, Value::Null);
                if check["status"] == "mismatch" {
                    warning = Some("mismatch");
                    break;
                }
                if check["status"] != "pass"
                    || (version.model != model && check["parent_digest"] != build)
                {
                    warning = Some("unknown");
                }
            }
        }
        Ok(MatrixPlan {
            engines,
            judge_build: build,
            response: json!({"ok":true,"plan":{"inputs":inputs,"preview_token":token,"correctness_warning":warning,"versions":versions,"held_out_count":held_count,"disk_mb":disk,"memory_mb_per_run":memory,"matrix":matrix,"runs":count,"cpu_s":total,"estimated_wall_s":elapsed,"fits":total<=cpu && elapsed<=wall}}),
            versions,
        })
    }

    pub(super) fn create_experiment(&mut self, cmd: &Command) -> Result<Value, ServiceError> {
        let args = &cmd.args;
        let (datasets, held) = self.experiment_selection(args)?;
        let repeats = repetitions(args)?;
        let priority = args
            .get("priority")
            .map_or(Some(3), Value::as_i64)
            .filter(|n| (0..=10).contains(n))
            .ok_or_else(|| ServiceError::new("invalid_priority", "Choose priority 0–10"))?;
        let plan = self.matrix_plan(args, &datasets, held.len())?;
        let preview = &plan.response;
        Service::verify_preview(args, &preview["plan"]["preview_token"])?;
        let inputs = preview["plan"]["inputs"].as_array().unwrap();
        if inputs.iter().any(|i| {
            i["association"].is_null() && i["checks"].as_array().is_some_and(|c| !c.is_empty())
        }) {
            return Err(ServiceError::new(
                "check_required",
                "Choose one formulation check for each linked input",
            ));
        }
        if inputs.iter().any(|i| !i["association"].is_null())
            && (args["accept_checks"] != true || !args["preview_token"].is_string())
        {
            return Err(ServiceError::new(
                "confirmation_required",
                "Review the linked formulation checks and their owners in experiment_plan before accepting them",
            ));
        }
        let versions = &plan.versions;
        let model = self.wb_dataset(&datasets[0])?.0;
        let standard = format!("{model}-standard");
        let judge = self.profile_record(
            &model,
            Some(
                args["judge"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&standard),
            ),
        )?;
        let overrides = settings::check(args.get("overrides"))?;
        let id = format!("experiment-{}", studio_project::RequestId::generate().0);
        let n: i64 = self.conn.query_row(
            "SELECT count(*)+1 FROM wb_experiments WHERE model=?1",
            [&model],
            |r| r.get(0),
        )?;
        let default = format!("Experiment {n}");
        let name = args["name"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&default);
        let wall = args["budget_wall_s"].as_u64().unwrap();
        let cpu = args["budget_cpu_s"].as_u64().unwrap();
        if !preview["plan"]["matrix"]
            .as_array()
            .unwrap()
            .iter()
            .any(|cell| {
                cell["seconds"].as_u64().unwrap() <= wall
                    && cell["cpu_s"].as_u64().unwrap() / repeats <= cpu
            })
        {
            return Err(ServiceError::new(
                "budget_too_small",
                "Allow enough CPU and wall time for at least one run",
            ));
        }
        let memory = preview["plan"]["memory_mb_per_run"].as_u64().unwrap();
        let disk = preview["plan"]["disk_mb"].as_u64().unwrap();

        self.conn.execute("INSERT INTO wb_experiments (id,model,name,datasets,versions,judge,repeats,overrides,created_at,budget_wall_s,budget_cpu_s,memory_mb_per_run,disk_mb,deadline_ms) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,CAST(unixepoch('subsec')*1000 AS INTEGER)+?10*1000)",params![id,model,name,json!(datasets).to_string(),json!(versions).to_string(),judge.id,repeats,overrides.to_string(),now(),wall,cpu,memory,disk])?;
        self.pin_problem(cmd, "experiment", &id)?;
        self.conn.execute(
            "UPDATE wb_experiments SET correctness_warning=?1 WHERE id=?2",
            params![preview["plan"]["correctness_warning"].as_str(), id],
        )?;
        if !held.is_empty() {
            self.conn.execute(
                "UPDATE wb_experiments SET held_out_datasets=?1 WHERE id=?2",
                params![json!(held).to_string(), id],
            )?;
        }
        for input in inputs {
            self.conn.execute(
                "UPDATE experiment_input SET review=?1 WHERE experiment=?2 AND dataset=?3",
                params![
                    input["association"]["artifact"].as_str(),
                    id,
                    input["dataset"].as_str()
                ],
            )?;
        }
        if !held.is_empty() {
            let digest = self.experiment_digest(&id, &judge, versions, &held, &plan.judge_build)?;
            self.conn.execute(
                "UPDATE wb_experiments SET version_digest=?1 WHERE id=?2",
                params![digest, id],
            )?;
        }
        // The enclosing command transaction makes admission all-or-nothing. Workers
        // only start after commit, even if a later combination fails validation.
        for repetition in 1..=repeats {
            self.queue_matrix(
                cmd,
                &id,
                &datasets,
                &judge,
                MatrixColumns {
                    repetition,
                    plan: &plan,
                    overrides: &overrides,
                    priority,
                },
            )?;
        }
        self.experiment("workbench.experiment", &json!({"experiment":id}))
    }

    fn experiment_digest(
        &self,
        experiment: &str,
        judge: &profiles::Profile,
        versions: &[Version],
        held: &[String],
        build: &str,
    ) -> Result<String, ServiceError> {
        let settings = versions
            .iter()
            .map(|v| {
                self.profile_record(&v.model, Some(&v.profile))
                    .map(|p| p.settings)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut inputs = Vec::new();
        for id in held {
            let (model, _, config, digest) = self.wb_dataset(id)?;
            if model != judge.model || !self.dataset_record(id)?.held_out {
                return Err(ServiceError::new(
                    "stale_experiment",
                    "The held-out selection changed",
                ));
            }
            let revision: String =
                self.conn
                    .query_row("SELECT id FROM dataset_head WHERE dataset=?1", [id], |r| {
                        r.get(0)
                    })?;
            inputs.push((
                config,
                digest,
                revision,
                self.formulation_binding(id, experiment)?,
            ));
        }
        Ok(hex_digest(
            json!([build, settings, judge.settings, inputs])
                .to_string()
                .as_bytes(),
        ))
    }

    fn queue_matrix(
        &mut self,
        cmd: &Command,
        id: &str,
        datasets: &[String],
        judge: &profiles::Profile,
        columns: MatrixColumns<'_>,
    ) -> Result<(), ServiceError> {
        let MatrixColumns {
            repetition,
            plan,
            overrides,
            priority,
        } = columns;
        for dataset in datasets {
            let own = self.wb_dataset(dataset)?.2;
            let (mut frozen, _) = self.layered(dataset, &judge.settings, &json!({}), &own)?;
            frozen["engine"] = json!(plan.engines[&plan.judge_build]);
            frozen["model"] = json!(judge.model);
            frozen["expected_build"] = json!(plan.judge_build);
            if let Some(binding) = self.formulation_binding(dataset, id)? {
                frozen["formulation"] = binding;
            }
            for (column, version) in plan.versions.iter().enumerate() {
                let receipt = self.start_run(
                    cmd,
                    dataset,
                    true,
                    Some(overrides),
                    (Some(&version.model), &version.profile),
                    priority,
                )?;
                self.conn.execute(
                    "UPDATE wb_runs SET experiment=?1,judge_config=?2,
                     config=json_set(config,'$.expected_build',?4,'$.engine',?5,'$.column',?6,
                        '$.build_record',(SELECT b.id FROM wb_builds b WHERE b.model=wb_runs.model AND b.build_digest=?4 AND b.status='done' ORDER BY b.rowid DESC LIMIT 1)) WHERE id=?3",
                    params![id, frozen.to_string(), receipt["run"]["id"].as_str(), version.build, plan.engines[&version.build].to_string_lossy(),column],
                )?;
                self.conn.execute("INSERT INTO experiment_cell SELECT experiment,dataset,?2,?3,model,
                    config->>'expected_build',profile,config->>'profile_revision',id,id FROM wb_runs WHERE id=?1",
                    params![receipt["run"]["id"].as_str(),column,repetition])?;
            }
        }
        Ok(())
    }

    pub(super) fn final_experiment(&mut self, cmd: &Command) -> Result<Value, ServiceError> {
        let result = self.experiment("workbench.experiment", &cmd.args)?;
        let report = &result["experiment"];
        let id = report["id"].as_str().unwrap();
        if !report["final_run_at"].is_null() {
            return Err(ServiceError::new(
                "already_final",
                "The held-out run has already been requested",
            ));
        }
        let held = selection(&report["held_out_datasets"], "no_held_out")?;
        let versions: Vec<Version> =
            serde_json::from_value(report["versions"].clone()).map_err(|_| {
                ServiceError::new("stale_experiment", "Missing original optimizer build")
            })?;
        if held.len() * versions.len() > 200 {
            return Err(too_many());
        }
        if report["done"] != true
            || !report["cells"]
                .as_array()
                .unwrap()
                .iter()
                .all(|cell| cell["finished"] == report["repeats"])
        {
            return Err(ServiceError::new(
                "unfinished_experiment",
                "Finish and judge all working runs first",
            ));
        }
        let judge = self.profile_record(
            report["model_id"].as_str().unwrap(),
            report["judge"].as_str(),
        )?;
        let build = engine_digest(&engine_for(&self.conn, &judge.model)?)?;
        let digest = self.experiment_digest(id, &judge, &versions, &held, &build)?;
        let expected: Option<String> = self.conn.query_row(
            "SELECT version_digest FROM wb_experiments WHERE id=?1",
            [id],
            |r| r.get(0),
        )?;
        if expected.as_ref() != Some(&digest) {
            return Err(ServiceError::new(
                "stale_experiment",
                "The optimizer, judge or held-out inputs changed. Start a new experiment.",
            ));
        }
        let mut proposal = report["budget"].clone();
        proposal["versions"] = report["versions"].clone();
        proposal["overrides"] = report["overrides"].clone();
        let plan = self.matrix_plan(&proposal, &held, 0)?;
        let estimate = &plan.response;
        let cpu = estimate["plan"]["cpu_s"].as_u64().unwrap();
        let wall = estimate["plan"]["estimated_wall_s"].as_u64().unwrap();
        if self.conn.execute(
            "UPDATE wb_experiments SET final_run_at=?1
            WHERE id=?2 AND final_run_at IS NULL AND budget_cpu_s-charged_cpu_s>=?3
            AND deadline_ms-unixepoch('subsec')*1000>=?4*1000 AND disk_exhausted=0",
            params![now(), id, cpu, wall],
        )? != 1
        {
            return Err(ServiceError::new(
                "budget_spent",
                format!(
                    "The held-out run needs {cpu} CPU seconds and about {wall} seconds of wall time"
                ),
            ));
        }
        self.queue_matrix(
            cmd,
            id,
            &held,
            &judge,
            MatrixColumns {
                repetition: 1,
                plan: &plan,
                overrides: &report["overrides"],
                priority: 3,
            },
        )?;
        self.experiment("workbench.experiment", &cmd.args)
    }
    pub(super) fn experiment(&mut self, op: &str, args: &Value) -> Result<Value, ServiceError> {
        let id = args["experiment"]
            .as_str()
            .ok_or_else(|| invalid_argument("experiment"))?;
        let mut report=self.conn.query_row("SELECT e.name,e.model,
            (SELECT json_group_array(dataset ORDER BY position) FROM experiment_input WHERE experiment=e.id AND held=0),
            e.versions,e.judge,e.repeats,e.overrides,e.created_at,p.name,
            (SELECT json_group_array(dataset ORDER BY position) FROM experiment_input WHERE experiment=e.id AND held=1),e.final_run_at,e.correctness_warning FROM wb_experiments e LEFT JOIN wb_profiles p ON p.id=e.judge WHERE e.id=?1",[id],|r|{
            let parse=|i:usize| ->rusqlite::Result<Value>{let raw:String=r.get(i)?;serde_json::from_str(&raw).map_err(|e|rusqlite::Error::FromSqlConversionFailure(i,rusqlite::types::Type::Text,Box::new(e)))};
            let versions = parse(3)?;
            let profiles: Vec<_> = versions.as_array().into_iter().flatten().map(|v| &v["profile"]).collect();
            Ok(json!({"id":id,"name":r.get::<_,String>(0)?,"model_id":r.get::<_,String>(1)?,"final_run_at":r.get::<_,Option<String>>(10)?,"correctness_warning":r.get::<_,Option<String>>(11)?,"datasets":parse(2)?,"held_out_datasets":parse(9)?,"versions":versions,"profiles":profiles,"judge":r.get::<_,Option<String>>(4)?,"repeats":r.get::<_,i64>(5)?,"overrides":parse(6)?,"created_at":r.get::<_,String>(7)?,"judge_name":r.get::<_,Option<String>>(8)?}))
        }).optional()?.ok_or_else(||ServiceError::new("unknown_experiment","Experiment not found"))?;
        if let Some((problem,revision,name))=self.conn.query_row("SELECT o.problem,o.revision,coalesce((SELECT name FROM problem_revisions pr WHERE pr.problem=o.problem AND pr.revision=o.revision),(SELECT name FROM problem_revisions pr WHERE pr.problem=o.problem ORDER BY pr.revision DESC LIMIT 1)) FROM experiment_owner o WHERE o.experiment=?",[id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,Option<i64>>(1)?,r.get::<_,String>(2)?))).optional()?{
            report["problem"]=json!(problem); report["problem_revision"]=json!(revision);report["problem_name"]=json!(name);
        }
        let mut members = self.conn.prepare("SELECT dataset,revision,held,version_index,repetition,model,build,profile,profile_revision,expected_run,verified
            FROM experiment_members WHERE experiment=?1 ORDER BY held,position,version_index,repetition")?;
        let expected = members.query_map([id], |r| Ok(json!({
            "dataset":r.get::<_,String>(0)?,"revision":r.get::<_,Option<String>>(1)?,"held":r.get::<_,bool>(2)?,
            "column":r.get::<_,usize>(3)?,"repeat":r.get::<_,usize>(4)?,"model":r.get::<_,String>(5)?,
            "build":r.get::<_,String>(6)?,"profile":r.get::<_,String>(7)?,"profile_revision":r.get::<_,i64>(8)?,
            "run":r.get::<_,String>(9)?,"verified":r.get::<_,bool>(10)?
        })))?.collect::<rusqlite::Result<Vec<_>>>()?;
        drop(members);
        let recorded = self.conn.prepare("SELECT c.dataset,c.label,c.version_index,c.repetition,c.expected_run,r.id IS NOT NULL
            FROM experiment_receipt c LEFT JOIN wb_runs r ON r.id=c.expected_run AND r.experiment=c.experiment
              AND r.dataset=c.dataset AND r.config->>'column'=c.version_index
            WHERE c.experiment=?1 ORDER BY c.dataset,c.version_index,c.repetition")?
            .query_map([id], |r| Ok(json!({"dataset":r.get::<_,String>(0)?,"name":r.get::<_,Option<String>>(1)?,
                "column":r.get::<_,usize>(2)?,"repeat":r.get::<_,usize>(3)?,"run":r.get::<_,String>(4)?,"present":r.get::<_,bool>(5)?})))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let ids = self
            .conn
            .prepare("SELECT id FROM wb_runs WHERE experiment=?1 ORDER BY rowid DESC")?
            .query_map([id], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if op == "workbench.experiment_delete" {
            if args["confirmed"] != true {
                return Err(ServiceError::new(
                    "confirmation_required",
                    "Confirm removal of this experiment and its runs",
                ));
            }
            if self.conn.query_row("SELECT EXISTS(SELECT 1 FROM wb_runs WHERE experiment=?1 AND (status IN ('queued','solving') OR (status IN ('completed','incomplete') AND score IS NOT NULL AND judged_score IS NULL AND judge_config IS NOT NULL AND judge_error IS NULL)))",[id],|r|r.get::<_,bool>(0))?{return Err(ServiceError::new("busy","Cancel active solves and wait for evaluation before deleting"));}
            self.verify_impact(args, "experiment", id)?;
            self.require_disposable("experiment", id)?;
            self.conn.execute("DELETE FROM wb_run_points WHERE run IN (SELECT id FROM wb_runs WHERE experiment=?1)",[id])?;
            self.conn
                .execute("DELETE FROM wb_runs WHERE experiment=?1", [id])?;
            self.conn
                .execute("DELETE FROM wb_experiments WHERE id=?1", [id])?;
            return Ok(json!({"ok":true,"deleted":id}));
        }
        let mut runs = Vec::new();
        for run in ids {
            let mut record = run_record(self, &run)?;
            if op == "workbench.experiment_cancel"
                && matches!(record["status"].as_str(), Some("queued" | "solving"))
            {
                self.workbench_op("workbench.cancel", &json!({"run":run}))?;
                record = run_record(self, &run)?;
            }
            if let Some(member) = expected.iter().chain(&recorded).find(|m| m["run"] == run) {
                record["repetition"] = member["repeat"].clone();
            }
            runs.push(record);
        }
        // Only a recorded copy of the exact checked plan establishes a
        // target time. A variant's intermediate scores use its own weights.
        let mut first_seen = self
            .conn
            .prepare("SELECT min(elapsed_ms) FROM wb_run_points WHERE run=?1 AND plan_digest=?2")?;
        for record in &mut runs {
            if record["judged_score"].is_string() {
                record["checked_plan_ms"] = json!(first_seen.query_row(
                    params![record["id"].as_str(), record["plan_digest"].as_str()],
                    |row| { row.get::<_, Option<u64>>(0) }
                )?);
                record["unassigned"] = record["config"]
                    .get("judged_unassigned")
                    .cloned()
                    .unwrap_or_else(|| json!(super::ranking::unassigned(&record["kpis"])));
            }
        }
        super::ranking::summarize(&mut report, &runs);
        // Held-out columns have no run records to supply labels before the final.
        let mut usage = self.conn.prepare(
            "SELECT id,name,held_out_runs FROM wb_datasets WHERE id IN (SELECT value FROM json_each(?1))",
        )?;
        let mut rows = usage.query([report["held_out_datasets"].to_string()])?;
        report["held_out_runs"] = json!({});
        while let Some(row) = rows.next()? {
            let key: String = row.get(0)?;
            report["dataset_names"][&key] = json!(row.get::<_, String>(1)?);
            report["held_out_runs"][&key] = json!(row.get::<_, u64>(2)?);
        }
        if !report["final_run_at"].is_null() {
            let held = &report["held_out_datasets"];
            let finals = runs
                .iter()
                .filter(|r| held.as_array().unwrap().contains(&r["dataset"]))
                .cloned()
                .collect::<Vec<_>>();
            let mut section = json!({"datasets":held,"versions":report["versions"],"profiles":report["profiles"],"repeats":1});
            super::ranking::summarize(&mut section, &finals);
            section["ranking"] = json!([]);
            if let Some(gaps) = section["evidence_gaps"].as_array() {
                report["evidence_gaps"]
                    .as_array_mut()
                    .unwrap()
                    .extend_from_slice(gaps);
            }
            report["final"] = section;
        }
        for member in &recorded {
            let dataset = member["dataset"].as_str().unwrap();
            if member["name"].is_string() && report["dataset_names"][dataset].is_null() {
                report["dataset_names"][dataset] = member["name"].clone();
            }
            if member["present"] != true {
                report["evidence_gaps"]
                    .as_array_mut()
                    .unwrap()
                    .push(member.clone());
            }
        }
        report["recorded_members"] = Value::Array(recorded);
        if !expected.is_empty() {
            let gaps = report["evidence_gaps"].as_array_mut().unwrap();
            gaps.extend(expected.iter().filter(|m| m["verified"] != true).cloned());
            for run in &runs {
                if expected.iter().any(|m| m["dataset"] == run["dataset"])
                    && !expected.iter().any(|m| m["run"] == run["id"])
                {
                    gaps.push(json!({"dataset":run["dataset"],"column":run["config"]["column"],"unexpected":run["id"]}));
                }
            }
        }
        report["members"] = Value::Array(expected);
        let missing = report["evidence_gaps"] != json!([]);
        if missing {
            report["done"] = json!(false);
            report["ranking"] = json!([]);
        }
        budget::attach(&self.conn, id, &mut report)?;
        if missing {
            report["status"] = json!("missing_evidence");
            if op == "workbench.experiment_save_finding" {
                return Err(ServiceError::new(
                    "missing_evidence",
                    "Cannot support a finding with missing runs",
                ));
            }
        }
        if op == "workbench.experiment_export"
            || op == "workbench.experiment_save_finding"
            || (op == "workbench.experiment" && args["include_report"] == true)
        {
            report["findings"] = super::report::findings(&self.conn, id)?;
            let markdown = super::report::markdown(&self.conn, &report, &runs)?;
            let digest = hex_digest(markdown.as_bytes());
            if op != "workbench.experiment" && args["report_digest"] != digest {
                return Err(ServiceError::new(
                    "stale_report",
                    "Results changed. Open the report again before saving.",
                ));
            }
            if op == "workbench.experiment_save_finding" {
                return super::report::save_finding(&self.conn, args, &report, &runs);
            }
            if op == "workbench.experiment_export" {
                use std::io::Write;
                let path = guards::write_markdown(
                    args["path"]
                        .as_str()
                        .ok_or_else(|| invalid_argument("path"))?,
                    self.service_dir().as_deref(),
                )?;
                let mut file = std::fs::File::create_new(&path)
                    .map_err(|e| ServiceError::new("export_failed", e.to_string()))?;
                if let Err(e) = file
                    .write_all(markdown.as_bytes())
                    .and_then(|_| file.sync_all())
                {
                    drop(file);
                    let _ = std::fs::remove_file(&path);
                    return Err(ServiceError::new("export_failed", e.to_string()));
                }
                return Ok(json!({"ok":true,"path":path,"report_digest":digest}));
            }
            return Ok(
                json!({"ok":true,"experiment":report,"markdown":markdown,"report_digest":digest}),
            );
        }
        Ok(json!({"ok":true,"experiment":report}))
    }
}

/// Keep the solve slot until the frozen judge has checked the output.
pub(super) fn judge(
    limits: &Allocation,
    store: &RunStore<'_>,
    id: &str,
) -> Result<(), ServiceError> {
    let Some((model,config,judge,digest))=store.conn.query_row("SELECT model,config,judge_config,plan_digest FROM wb_runs WHERE id=?1 AND status IN ('completed','incomplete') AND score IS NOT NULL AND judged_score IS NULL AND judge_config IS NOT NULL",[id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?))).optional()? else{return Ok(())};
    let parse = |bytes: &[u8]| {
        serde_json::from_slice::<Value>(bytes)
            .map_err(|e| ServiceError::new("storage", e.to_string()))
    };
    let config = parse(config.as_bytes())?;
    let judge = parse(judge.as_bytes())?;
    let bytes = store
        .artifacts
        .get_verified(&digest)
        .map_err(|e| ServiceError::new("storage", e.to_string()))?
        .ok_or_else(|| ServiceError::new("invalid_artifact", "Missing result plan"))?;
    let plan = parse(&bytes)?;
    let result = if let Some(binding) = judge.get("formulation") {
        projection::check_plan(limits, store, binding, &plan)?
    } else {
        evaluate_parent(limits, &model, &config, &judge, plan)?
    };
    persist_verdict(store, id, result)
}

fn evaluate_parent(
    limits: &Allocation,
    model: &str,
    config: &Value,
    judge: &Value,
    mut plan: Value,
) -> Result<Value, ServiceError> {
    settings::with_params(&mut plan, &judge["params"]);
    let mut request = json!({
        "command":"evaluate", "model":judge["model"].as_str().unwrap_or(model), "plan":plan,
        "weights":comparison_weights(&judge["weights"],&config["weights"]),
        "max_matches":0
    });
    if let Some(cache) = config["roads"]["cache_dir"].as_str() {
        request["roads"] = json!({"cache_dir":cache,"offline":true});
    }
    let exe = judge["engine"]
        .as_str()
        .or_else(|| config["engine"].as_str())
        .ok_or_else(engine_missing)?;
    if let Some(expected) = judge["expected_build"]
        .as_str()
        .or_else(|| config["build_digest"].as_str())
        && engine_digest(Path::new(exe))? != expected
    {
        return Err(ServiceError::new(
            "engine_changed",
            "The model engine changed. Run again to check the plan.",
        ));
    }
    let result = answer(
        limits,
        Path::new(exe),
        &request,
        "evaluated",
        EVALUATE_TIMEOUT,
    )?;
    Ok(
        json!({"score":result["score"],"feasible":result["feasible"],"unassigned":super::ranking::unassigned(&result["kpis"])}),
    )
}

fn persist_verdict(store: &RunStore<'_>, id: &str, result: Value) -> Result<(), ServiceError> {
    let (Some(score), Some(feasible)) = (result["score"].as_str(), result["feasible"].as_bool())
    else {
        return Err(ServiceError::new(
            "engine_failed",
            "No comparable evaluation",
        ));
    };
    // A replay replaces the saved verdict. Charge only additional output,
    // atomically with the verdict, even if the service dies during judging.
    let tx =
        rusqlite::Transaction::new_unchecked(store.conn, rusqlite::TransactionBehavior::Immediate)?;
    let prior: u64 = tx.query_row("SELECT judge_bytes FROM wb_runs WHERE id=?1", [id], |r| {
        r.get(0)
    })?;
    let report = result.get("report").map(Value::to_string);
    let open = result.get("unassigned").map(Value::to_string);
    let bytes = (score.len()
        + 1
        + report.as_ref().map_or(0, String::len)
        + open.as_ref().map_or(0, String::len)) as u64;
    if bytes > prior
        && let Err(error) = budget::charge(&tx, id, bytes - prior)
    {
        tx.commit()?;
        return Err(error);
    }
    tx.execute(
        "UPDATE wb_runs SET reserved_memory_mb=0,judged_score=?1,judged_feasible=?2,judge_bytes=max(judge_bytes,?4),
         config=CASE WHEN ?5 IS NULL THEN json_set(config,'$.judged_unassigned',json(?6)) ELSE json_set(config,'$.formulation_check',json(?5)) END WHERE id=?3",
        params![score, feasible, id, bytes, report, open],
    )?;
    tx.commit()?;
    Ok(())
}
