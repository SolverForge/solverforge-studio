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

    pub(super) fn export_optimizer(&self, args: &Value) -> Result<Value, ServiceError> {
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
        files.extend_from_slice(&[
            ("LICENSE", include_bytes!("../../../../LICENSE")),
            (
                "PROVENANCE",
                include_bytes!("../../../../workers/workbench/PROVENANCE"),
            ),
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
            if dataset.model != model || args["expected_plan"] != run["plan_digest"] {
                return Err(ServiceError::new(
                    "stale",
                    "Review the saved plan before exporting.",
                ));
            }
            let config = &run["config"];
            let mut plan = self.dataset_plan(dataset.plan_digest.as_deref())?;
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
