//! Study reports are derived from independently judged receipts, never chat history.
use super::*;
use rusqlite::{Connection, OpenFlags};

fn slots(frozen: &Value) -> impl Iterator<Item = (&Value, &Value)> {
    [
        (&frozen["study"], &frozen["coverage"]),
        (&frozen["reserved"], &frozen["reserved"]),
    ]
    .into_iter()
    .flat_map(|(phase, results)| {
        phase["matrix"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .map(move |(i, slot)| (slot, &results["rows"][i]))
    })
}

// Keep scales separate. Equal coordinates represent distinct seeds and plans.
fn frontier(frozen: &Value) -> Vec<Value> {
    let mut cases = BTreeMap::new();
    for (slot, row) in slots(frozen) {
        let contract = &frozen["study"]["contract"];
        if slot["arm"] != frozen["candidate"]
            && slot["arm"] != contract["baseline"]
            && slot["arm"] != contract["competitor"]
        {
            continue;
        }
        if row["state"] == "valid"
            && let (Some(time), Some(cost)) = (
                row.get("branch_us").unwrap_or(&row["elapsed_us"]).as_u64(),
                row["cost"].as_i64(),
            )
        {
            cases
                .entry(slot["case"].as_str().unwrap_or_default())
                .or_insert_with(Vec::new)
                .push((time, cost, slot, row));
        }
    }
    let mut result = Vec::new();
    for (case, mut points) in cases {
        points.sort_by_key(|p| (p.0, p.1));
        let mut best = None;
        for (elapsed, cost, slot, row) in points {
            if best.is_none_or(|(t, c)| cost < c || (t, c) == (elapsed, cost)) {
                result.push(json!({"case":case,"arm":slot["arm"],"seed":slot["seed"],"ordinal":row["ordinal"],"elapsed_us":elapsed,"cost":cost}));
                best = Some((elapsed, cost));
            }
        }
    }
    result
}

impl Service {
    pub(super) fn study_plan(&self, cmd: &Command, frozen: &Value) -> Result<Value> {
        let key = frozen["review"].as_str().ok_or_else(stale)?;
        if cmd.args["review"] != key {
            return Err(stale());
        }
        let ordinal = cmd.args["ordinal"]
            .as_u64()
            .filter(|n| (1..=10000).contains(n))
            .ok_or_else(stale)?;
        let (slot, row) = slots(frozen).nth(ordinal as usize - 1).ok_or_else(stale)?;
        if row["state"] != "valid" || row["ordinal"] != ordinal {
            return Err(bad("Only an independently checked plan can be opened"));
        }
        let db =
            Connection::open_with_flags(self.trial_path(key)?, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let raw:String=db.query_row("SELECT receipt FROM attempts JOIN verdict USING(ordinal) JOIN study ON study.id=1 WHERE review=?1 AND ordinal=?2 AND seed=?3 AND cost=?4",params![key,ordinal,slot["seed"].as_u64(),row["cost"].as_i64()],|r|r.get(0))?;
        let mut receipt: Value = serde_json::from_str(&raw).map_err(storage)?;
        let output = receipt["output"].take();
        let target = cmd.args["target"].as_i64();
        let checked = if output.get("snapshots").is_some()
            && db.query_row(
                "SELECT EXISTS(SELECT 1 FROM checks WHERE ordinal=?1 AND phase='check-trace' AND success=1)",
                [ordinal],
                |r| r.get::<_, bool>(0),
            )?
        {
            output["snapshots"].as_array().map_or(0, Vec::len)
        } else {
            0
        };
        let checked_target = target.and_then(|limit| {
            output["trace"]
                .as_array()?
                .iter()
                .filter(|s| s[1] == 0)
                .take(checked)
                .find(|s| s[2].as_i64().is_some_and(|cost| cost <= limit))?[0]
                .as_u64()
        });
        let reached = target
            .and_then(|limit| {
                output["trace"]
                    .as_array()?
                    .iter()
                    .find(|step| step[1] == 0 && step[2].as_i64().is_some_and(|cost| cost <= limit))
            })
            .and_then(|step| step[0].as_u64());
        let master = &receipt["master"];
        let pool_gap = master["restricted_bound"]
            .as_f64()
            .zip(master["plan"]["cost"].as_f64())
            .filter(|(_, cost)| *cost > 0.)
            .map(|(bound, cost)| ((cost - bound) / cost).max(0.));
        Ok(
            json!({"ok":true,"review":key,"trial":slot,"result":row,"output":output,"master":master,"restricted_start_gap":pool_gap,"reported_target_ms":reached,"target":target,"bound":null,"gap":null,
                "checked_snapshots":checked,"checked_target_reported_ms":checked_target,
                "verified":if checked > 0 {"final_and_saved_plans"} else {"final_plan_only"}}),
        )
    }

    pub(super) fn report(&self, cmd: &Command, frozen: &Value) -> Result<Value> {
        let mut report = comparison::compare(cmd, frozen)?;
        let study = &frozen["study"];
        let contract = &study["contract"];
        let key = frozen["review"].as_str().ok_or_else(stale)?;
        report["schema"] = json!("studio-report/1");
        report["study"] = study.clone();
        report["coverage"] = frozen["coverage"].clone();
        report["selection"] = frozen["selection"].clone();
        if report["scope"] == "open_and_reserved" {
            report["reserved"] = frozen["reserved"].clone();
        }
        report["observed_frontier"] = json!(frontier(&report));
        report["replay"] = json!({"operation":"solverforge_studio_study_compare","arguments":{"revision":cmd.expected_revision,"review":key,"candidate":cmd.args["candidate"]},"plan_operation":"solverforge_studio_study_plan"});
        let mut configs = BTreeMap::new();
        for file in contract["files"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|f| f.ends_with(".study.toml"))
        {
            let digest = study["inputs"][file].as_str().ok_or_else(stale)?;
            let bytes = self.verified_bytes(digest)?;
            configs.insert(file, String::from_utf8(bytes).map_err(storage)?);
        }
        report["configurations"] = json!(configs);
        report["usage"] = frozen["usage"].clone();
        let config = |arm: &Value| {
            report["configurations"][format!("{}.study.toml", arm.as_str().unwrap_or_default())]
                .as_str()
        };
        let diff = config(&contract["baseline"]).zip(config(&cmd.args["candidate"])).map(|(before,after)| {
            let a:Vec<_>=before.lines().collect();
            let b:Vec<_>=after.lines().collect();
            let prefix=a.iter().zip(&b).take_while(|(l,r)|l==r).count();
            let suffix=a[prefix..].iter().rev().zip(b[prefix..].iter().rev()).take_while(|(l,r)|l==r).count();
            json!({"kind":"solver_configuration","line":prefix+1,"removed":a[prefix..a.len()-suffix],"added":b[prefix..b.len()-suffix]})
        });
        report["code_diff"] = json!(diff);
        let digest = format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&report).map_err(storage)?)
        );
        report["evidence"] = json!(digest);
        Ok(report)
    }

    pub(super) fn export_report(&self, cmd: &Command, frozen: &Value) -> Result<Value> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let report = self.report(cmd, frozen)?;
        if report["evidence"] != cmd.args["evidence"] {
            return Err(stale());
        }
        let dir = std::path::Path::new(self.conn.path().ok_or_else(stale)?)
            .parent()
            .ok_or_else(stale)?
            .join("reports");
        std::fs::create_dir_all(&dir).map_err(storage)?;
        let bytes = serde_json::to_vec_pretty(&report).map_err(storage)?;
        let digest = format!("{:x}", Sha256::digest(&bytes));
        let path = dir.join(format!("{digest}.json"));
        if !path.try_exists().map_err(storage)? {
            let tmp = dir.join(format!(
                "{}.tmp",
                studio_project::RequestId::generate().as_str()
            ));
            let mut file = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(&tmp)
                .map_err(storage)?;
            let result = file
                .write_all(&bytes)
                .and_then(|_| file.sync_all())
                .and_then(|_| std::fs::rename(&tmp, &path));
            if result.is_err() {
                let _ = std::fs::remove_file(tmp);
            }
            result.map_err(storage)?;
        }
        if std::fs::read(&path).map_err(storage)? != bytes {
            return Err(bad("The exported report was modified"));
        }
        Ok(
            json!({"ok":true,"state":"report_exported","path":path,"sha256":digest,"evidence":report["evidence"]}),
        )
    }

    pub(super) fn findings(&self, cmd: &Command) -> Result<Value> {
        let project = cmd.project.as_ref().ok_or_else(stale)?.as_str();
        let mut query=self.conn.prepare("SELECT response FROM receipts WHERE project_id=?1 AND json_extract(response,'$.state')='finding_saved' ORDER BY rowid DESC")?;
        let mut records = Vec::new();
        for row in query.query_map([project], |r| r.get::<_, String>(0))? {
            records.push(serde_json::from_str::<Value>(&row?).map_err(storage)?);
        }
        Ok(json!({"ok":true,"findings":records}))
    }

    pub(super) fn save_finding(&self, cmd: &Command, frozen: &Value) -> Result<Value> {
        let report = self.report(cmd, frozen)?;
        if report["evidence"] != cmd.args["evidence"]
            || frozen["execution"]["state"] == "running"
            || report["attempted"] == 0
        {
            return Err(bad("Review the current results before saving a finding"));
        }
        let text = |field: &str| {
            cmd.args[field]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.len() <= 4096)
                .ok_or_else(|| bad(format!("Provide {field} (up to 4096 bytes)")))
        };
        let prior = cmd.args["supersedes"].as_str().unwrap_or_default();
        if !prior.is_empty() {
            let history = self.findings(cmd)?;
            let entries = history["findings"].as_array().ok_or_else(stale)?;
            if !entries.iter().any(|r| r["artifact"] == prior)
                || entries.iter().any(|r| r["supersedes"] == prior)
            {
                return Err(bad("Choose a current finding in this project"));
            }
        }
        let mut finding = json!({"ok":true,"state":"finding_saved","claim":text("claim")?,"conditions":text("conditions")?,"counterevidence":text("counterevidence")?,"supersedes":prior,"review":cmd.args["review"],"revision":cmd.expected_revision,"candidate":cmd.args["candidate"],"promotion":report["promotion"],"report":self.save_record(&report)?});
        finding["artifact"] = json!(self.save_record(&finding)?);
        Ok(finding)
    }
}
