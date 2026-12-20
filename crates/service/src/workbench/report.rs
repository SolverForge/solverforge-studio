//! Render a single experiment snapshot. Never read a live optimizer checkout.
use super::*;
use std::fmt::Write as _;

fn text(value: &Value) -> String {
    match value {
        Value::Null => "not measured".into(),
        Value::String(s) => s.clone(),
        _ => value.to_string(),
    }
}

fn field(value: &Value) -> String {
    let mut out = String::new();
    for c in text(value).chars() {
        if c.is_ascii_punctuation() && !matches!(c, '-' | '.' | '/' | ':' | '_') {
            out.push('\\');
        }
        out.push(if c.is_control() { ' ' } else { c });
    }
    out
}

fn block(out: &mut String, body: &str) {
    out.push('\n');
    for line in body.lines() {
        writeln!(out, "    {line}").unwrap();
    }
    out.push('\n');
}

fn results(out: &mut String, section: &Value, title: &str) {
    writeln!(out, "\n## {title}\n\n| Dataset | Version | Feasible / attempts | Best | Median | Worst | Matched / planned | Delta range vs first |\n|---|---|---|---|---|---|---|---|").unwrap();
    for cell in section["cells"].as_array().into_iter().flatten() {
        let col = cell["column"].as_u64().unwrap_or_default() + 1;
        let pair = &cell["paired"];
        let (count, range) = if col == 1 {
            ("baseline".into(), "—".into())
        } else {
            (
                format!("{} / {}", pair["matched"], pair["planned"]),
                format!("{} to {}", field(&pair["minimum"]), field(&pair["maximum"])),
            )
        };
        let id = cell["dataset_id"].as_str().unwrap_or_default();
        writeln!(
            out,
            "| {} ({}) | {col} | {} / {} | {} | {} | {} | {count} | {range} |",
            field(&section["dataset_names"][id]),
            field(&cell["dataset_id"]),
            cell["feasible"],
            cell["runs"],
            field(&cell["best"]["score"]),
            field(&cell["median"]),
            field(&cell["worst"])
        )
        .unwrap();
    }
    out.push_str("\n| Dataset | Run | Version | Repeat | Status | Checked result | Unassigned | Delta | Checked plan first saved (ms) | Elapsed ms |\n|---|---|---|---|---|---|---|---|---|---|\n");
    for cell in section["cells"].as_array().into_iter().flatten() {
        let col = cell["column"].as_u64().unwrap_or_default() + 1;
        for row in cell["samples"].as_array().into_iter().flatten() {
            let verdict = match row["feasible"].as_bool() {
                Some(true) => "feasible",
                Some(false) => "infeasible",
                None => "unknown",
            };
            let delta = if col == 1 {
                "—".into()
            } else if row["matched_budget"] == false {
                "different budgets".into()
            } else {
                field(&row["delta"])
            };
            writeln!(
                out,
                "| {} | {} | {col} | {} | {} | {verdict} {} | {} | {delta} | {} | {} |",
                field(&cell["dataset_id"]),
                field(&row["run_id"]),
                field(&row["repeat"]),
                field(&row["status"]),
                field(&row["score"]),
                field(&row["unassigned"]),
                field(&row["checked_plan_ms"]),
                field(&row["elapsed_ms"])
            )
            .unwrap();
        }
    }
}

fn reproduce(out: &mut String, report: &Value, runs: &[Value]) {
    out.push_str("\n## Reproduce with Studio MCP\n\nCheck the saved inputs, profile settings and build identities before rerunning. Use a fresh request ID for each new experiment.\n");
    let mut datasets = report["datasets"].as_array().cloned().unwrap_or_default();
    datasets.extend(
        report["held_out_datasets"]
            .as_array()
            .into_iter()
            .flatten()
            .cloned(),
    );
    let mut args = json!({"datasets":datasets,"versions":report["versions"],"repeats":report["repeats"],"overrides":report["overrides"]});
    if report["judge"].is_string() {
        args["judge"] = report["judge"].clone();
    }
    for key in [
        "budget_cpu_s",
        "budget_wall_s",
        "disk_mb",
        "memory_mb_per_run",
    ] {
        if !report["budget"][key].is_number() {
            out.push_str("\nNo recorded budget for this historical experiment. Set a budget before replay.\n");
            return;
        }
        args[key] = report["budget"][key].clone();
    }
    block(out, &format!("solverforge_studio_experiment_plan {args}"));
    args["request_id"] = json!(format!("repeat-{}", text(&report["id"])));
    if let Some(first) = runs.last() {
        args["priority"] = first["priority"].clone();
    }
    block(out, &format!("solverforge_studio_experiment_create {args}"));
    out.push_str("Replace NEW_ID with the returned experiment ID.\n");
    block(
        out,
        r#"solverforge_studio_experiment {"experiment":"NEW_ID"}"#,
    );
    if !report["final_run_at"].is_null() {
        out.push_str("Only after the working runs finish, explicitly request the held-out run:\n");
        block(
            out,
            r#"solverforge_studio_experiment_final {"experiment":"NEW_ID","request_id":"final-NEW_ID"}"#,
        );
    }
}

pub(super) fn markdown(
    conn: &rusqlite::Connection,
    report: &Value,
    runs: &[Value],
) -> Result<String, ServiceError> {
    let b = &report["budget"];
    let mut out = format!(
        "# {}\n\nExperiment {} · {}\n\n## Budget\n\nCPU: {} / {} s charged, {} s reserved. Wall limit: {} s. Memory: {} MiB per run. Disk: {} bytes used of {} MiB.\n\n## Versions and changes\n\n",
        field(&report["name"]),
        field(&report["id"]),
        field(&report["status"]),
        field(&b["spent_cpu_s"]),
        field(&b["budget_cpu_s"]),
        field(&b["reserved_cpu_s"]),
        field(&b["budget_wall_s"]),
        field(&b["memory_mb_per_run"]),
        field(&b["disk_used_bytes"]),
        field(&b["disk_mb"])
    );
    let mut seen = std::collections::BTreeSet::new();
    for (col, v) in report["versions"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        writeln!(
            out,
            "### Version {} · {} · {}\n\nBuild: {}\n",
            col + 1,
            field(&v["model"]),
            field(&v["profile"]),
            field(&v["build"])
        )
        .unwrap();
        let Some(run) = runs.iter().find(|r| r["config"]["column"] == col) else {
            continue;
        };
        let config = &run["config"];

        let Some(id) = config["build_record"].as_str() else {
            if v["model"] != report["model_id"] {
                out.push_str("Variant diff unavailable for this historical build.\n");
            }
            continue;
        };
        if !seen.insert(id) {
            continue;
        }
        if let Some((parent,revision,patch)) = conn.query_row("SELECT parent_model,parent_revision,variant_patch FROM wb_builds WHERE id=?1 AND model=?2 AND build_digest=?3 AND parent_model IS NOT NULL",params![id,v["model"].as_str(),v["build"].as_str()],|r|Ok((r.get::<_,String>(0)?,r.get::<_,Option<String>>(1)?,r.get::<_,Option<String>>(2)?))).optional()? {
            writeln!(out,"Variant of {} at {}",field(&json!(parent)),field(&json!(revision))).unwrap();
            block(&mut out,patch.as_deref().unwrap_or("Diff unavailable for this historical build."));
        }
    }
    writeln!(out,"\nJudge: {}. Mapped plans use the saved formulation. Other plans are scored by the original model. Deltas are version minus baseline at equal time and core limits.",field(&report["judge"])).unwrap();
    results(&mut out, report, "Working datasets");
    if report["final"].is_object() {
        results(&mut out, &report["final"], "Held-out datasets");
    } else if report["held_out_datasets"]
        .as_array()
        .is_some_and(|a| !a.is_empty())
    {
        out.push_str("\nHeld-out datasets have not been run.\n");
    }
    out.push_str("\n## Exceptions and failed attempts\n\n");
    let mut exceptions = 0;
    for run in runs.iter().rev() {
        if run["status"] == "completed" && run["judged_feasible"] == true {
            continue;
        }
        exceptions += 1;
        let reason = ["judge_error", "error", "termination"]
            .iter()
            .map(|k| &run[*k])
            .find(|v| !v.is_null())
            .map(field)
            .unwrap_or_default();
        writeln!(
            out,
            "- {} · {} · {} · checked feasible: {}",
            field(&run["id"]),
            field(&run["status"]),
            reason,
            field(&run["judged_feasible"])
        )
        .unwrap();
    }
    if exceptions == 0 {
        out.push_str("None.\n");
    }
    out.push_str("\n## Run evidence\n\n");
    for run in runs.iter().rev() {
        let cfg = &run["config"];
        writeln!(
            out,
            "- {} · dataset {} · input {} · plan {}",
            field(&run["id"]),
            field(&run["dataset"]),
            field(&cfg["input_digest"]),
            field(&run["plan_digest"])
        )
        .unwrap();
        block(&mut out,&json!({"weights":cfg["weights"],"params":cfg["params"],"solve":cfg["solve"],"formulation_check":cfg["formulation_check"]}).to_string());
    }
    reproduce(&mut out, report, runs);
    Ok(out)
}
