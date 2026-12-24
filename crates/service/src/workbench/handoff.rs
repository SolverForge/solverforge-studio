//! Export the pinned stock workspace or reviewed inputs for a registered model.
use super::*;
pub(super) mod source;
mod variant;

const STOCK: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/stock.rs"));

impl Service {
    pub(super) fn optimizer_preview(&self, args: &Value) -> Result<Value, ServiceError> {
        let run = run_record(
            self,
            args["run"]
                .as_str()
                .ok_or_else(|| invalid_argument("a run"))?,
        )?;
        let (_, review) = source::reviewed(self, &run)?;
        Ok(json!({"ok":true,"review":review}))
    }

    pub(super) fn export_optimizer(&mut self, args: &Value) -> Result<Value, ServiceError> {
        let path = args["path"]
            .as_str()
            .filter(|p| Path::new(p).is_absolute())
            .ok_or_else(|| invalid_argument("the full path to a new folder"))?;
        let id = args["run"]
            .as_str()
            .ok_or_else(|| invalid_argument("a run"))?;
        let run = run_record(self, id)?;
        let model = run["model"].as_str().unwrap_or_default();
        let stock = matches!(
            model,
            "employee-scheduling"
                | "task-scheduling"
                | "pickup-delivery-routing"
                | "field-service-routing"
        );
        if run["status"] != "completed"
            || !run["plan_digest"].is_string()
            || !run["score"].is_string()
        {
            return Err(ServiceError::new(
                "not_completed",
                "Choose a completed run with a saved plan.",
            ));
        }
        let include = args["include_data"] == true;
        let mut custom_files;
        let mut files: Vec<(&str, &[u8])> = if stock {
            STOCK.to_vec()
        } else {
            let (sources, review) = source::reviewed(self, &run)?;
            if args["review"] != review {
                return Err(ServiceError::new(
                    "stale",
                    "Review the source files before exporting.",
                ));
            }
            custom_files = sources;
            for &(name, bytes) in STOCK {
                if name.starts_with("host/") {
                    custom_files.insert(format!("runtime/{name}"), bytes.to_vec());
                }
            }

            custom_files
                .iter()
                .map(|(name, data)| (name.as_str(), data.as_slice()))
                .collect()
        };
        let description = if stock {
            described(self, model)?
        } else {
            let manifest: String = self.conn.query_row(
                "SELECT manifest FROM wb_models WHERE id=?1",
                [model],
                |r| r.get(0),
            )?;
            serde_json::from_str(&manifest).map_err(|_| {
                ServiceError::new(
                    "invalid_model",
                    "Cannot read the registered model description.",
                )
            })?
        };
        let mut mapping = json!({
            "schema": 1, "model": model,
            "tables": description["tables"], "constraints": description["constraints"]
        });
        if !stock {
            mapping["variables"] = json!("model/solverforge.app.toml");
        }
        let mapping = mapping.to_string();
        files.extend_from_slice(&[
            ("mapping.json", mapping.as_bytes()),
            ("README.md", include_bytes!("../../export/README.md")),
            (
                "check-plan.sh",
                include_bytes!("../../export/check-plan.sh"),
            ),
            (
                "input.v1.schema.json",
                include_bytes!("../../export/input.v1.schema.json"),
            ),
            (
                "output.v1.schema.json",
                include_bytes!("../../export/output.v1.schema.json"),
            ),
            ("LICENSE", include_bytes!("../../../../LICENSE")),
            ("ORIGIN.md", include_bytes!("../../../../engine/ORIGIN.md")),
            (
                "MODEL.md",
                if stock {
                    include_bytes!("../../export/STOCK.md")
                } else {
                    include_bytes!("../../export/CUSTOM.md")
                },
            ),
            ("replay.sh", include_bytes!("../../export/stock-replay.sh")),
            ("solve.sh", include_bytes!("../../export/stock-solve.sh")),
        ]);
        let mut card = json!({"schema":1,"model":model,"include_data":include});
        if !stock {
            card["package"] = json!(format!("solverforge-workbench-custom-{model}"));
            card["source_digest"] = args["review"]["digest"].clone();
        }
        let (input, known, invalid);
        if include {
            let dataset = self.dataset_record(run["dataset"].as_str().unwrap_or_default())?;
            let config = &run["config"];
            // Experiment columns share the parent's input, even when the solver is a variant.
            let compatible = dataset.model == model || self.conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM wb_experiments e JOIN wb_builds b ON b.parent_model=e.model
                 WHERE e.id=?1 AND e.model=?2 AND b.id=?3 AND b.model=?4
                 AND b.status='done' AND b.build_digest=?5 AND b.domain_digest IS NOT NULL)",
                params![run["experiment_id"].as_str(),dataset.model,config["build_record"].as_str(),model,config["build_digest"].as_str()],
                |r| r.get::<_, bool>(0),
            )?;
            if !compatible || args["expected_plan"] != run["plan_digest"] {
                return Err(ServiceError::new(
                    "stale",
                    "Review the saved plan before exporting.",
                ));
            }
            if !stock {
                let identity = self
                    .conn
                    .query_row(
                        "SELECT identity_json FROM wb_builds WHERE model=?1 AND build_digest=?2
                     AND status='done' AND (?3 IS NULL OR id=?3) ORDER BY rowid DESC LIMIT 1",
                        params![
                            model,
                            config["build_digest"].as_str(),
                            config["build_record"].as_str()
                        ],
                        |r| r.get::<_, Option<String>>(0),
                    )
                    .optional()?
                    .flatten();
                card["build_identity"] = datasets::parse(identity, Value::Null);
            }
            let pinned = run["prepared_digest"].as_str().ok_or_else(|| {
                ServiceError::new(
                    "missing_evidence",
                    "The original prepared input was not retained",
                )
            })?;
            let mut plan = self.dataset_plan(Some(pinned))?;
            settings::with_params(&mut plan, &config["params"]);
            let mut request = json!({"model":model,"command":"solve","plan":plan,"weights":config["weights"],"max_matches":100});
            settings::apply_solve(&mut request, &config["solve"], true);
            input = request.to_string();
            request["command"] = json!("evaluate");
            request.as_object_mut().unwrap().remove("termination");
            request["plan"] = self.dataset_plan(run["plan_digest"].as_str())?;
            settings::with_params(&mut request["plan"], &config["params"]);
            known = request.to_string();
            request["plan"] = json!("invalid plan");
            invalid = request.to_string();
            card["run"] = json!({"kind":run["kind"],"profile":run["profile"],"score":run["score"],"feasible":run["feasible"],"params":config["params"],"weights":config["weights"],"solve":config["solve"]});
            card["run"]["judged_score"] = run["judged_score"].clone();
            card["run"]["judged_feasible"] = run["judged_feasible"].clone();
            files.extend_from_slice(&[
                ("solve.json", input.as_bytes()),
                ("evaluate.json", known.as_bytes()),
                ("invalid.json", invalid.as_bytes()),
            ]);
        }
        let metadata = card.to_string();
        files.push(("model.json", metadata.as_bytes()));
        let destination =
            crate::optimizer::export_files(path, self.service_dir().as_deref(), &files)?;
        Ok(
            json!({"ok":true,"status":"exported","path":destination,"model":model,"include_data":include}),
        )
    }
}
