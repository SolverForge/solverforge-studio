//! A same-host custodian needs the exact selected builds, never a project copy.
use super::*;
use std::os::unix::fs::MetadataExt;

impl Service {
    pub(crate) fn study_handoff(&mut self, cmd: &Command) -> Result<Value> {
        let id = cmd.args["selection"]
            .as_str()
            .filter(|id| sha(id))
            .ok_or_else(stale)?;
        let worker = cmd.args["worker"]
            .as_str()
            .filter(|id| sha(id))
            .ok_or_else(stale)?;
        let review: String = self
            .conn
            .query_row(
                "SELECT json_extract(response,'$.review') FROM receipts
             WHERE json_extract(response,'$.state')='candidate_frozen'
             AND json_extract(response,'$.artifact')=?1 LIMIT 1",
                [id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or_else(stale)?;
        let record = self.record(&review)?;
        let mut sources = cmd.clone();
        sources.op = "study.sources".into();
        sources.project = serde_json::from_value(record["project"].clone()).map_err(storage)?;
        sources.expected_revision =
            serde_json::from_value(record["revision"].clone()).map_err(storage)?;
        let current = self.investigate(&sources)?;
        let frozen = &current["frozen"];
        if frozen["review"] != review || frozen["selection"]["artifact"] != id {
            return Err(stale());
        }
        if frozen["holdout_exposed"] != false {
            return Err(bad("A holdout was imported into Studio"));
        }
        let plan = self.record(id)?;
        let evidence = self.record(plan["evidence"].as_str().ok_or_else(stale)?)?;
        if plan["schema"] != "studio-selection/1"
            || plan["review"] != review
            || evidence != frozen["coverage"]
            || frozen["execution"]["state"] == "running"
        {
            return Err(stale());
        }
        let remaining = &frozen["holdout_budget"];
        if !remaining.is_object()
            || (cmd.op == "study.handoff" && !remaining["exhausted"].is_null())
        {
            return Err(bad(
                "The remaining study budget cannot admit a holdout trial",
            ));
        }
        let c: Contract = serde_json::from_value(record["contract"].clone()).map_err(storage)?;
        let mut configs = BTreeMap::new();
        for arm in [
            c.baseline.as_str(),
            plan["candidate"].as_str().ok_or_else(stale)?,
        ] {
            let digest = execution::configuration(
                &c.files,
                &record,
                worker,
                c.versions.get(arm).ok_or_else(stale)?,
            )?;
            let text = String::from_utf8(self.verified_bytes(digest)?).map_err(storage)?;
            configs.insert(arm, text);
        }
        let boot = std::fs::read("/proc/sys/kernel/random/boot_id").map_err(storage)?;
        let owner = std::fs::metadata("/proc/self").map_err(storage)?.uid();
        Ok(
            json!({"ok":true,"packet":{"schema":"studio-handoff/1","selection":id,
            "plan":plan,"baseline":c.baseline,"competitor":c.competitor,"worker":worker,
            "configs":configs,"studio_uid":owner,"boot":format!("{:x}",Sha256::digest(boot)),
            "deadline_us":remaining["deadline_us"],"cpu_us":remaining["cpu_us"],
            "payload_bytes":remaining["payload_bytes"]}}),
        )
    }
}
