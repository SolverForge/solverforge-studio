//! Stage only checked construction trials for this case. Never pool across splits.
use super::*;
use rusqlite::{Connection, OpenFlags};

pub(super) struct Pool {
    files: Vec<PathBuf>,
    sources: Vec<Value>,
    lp: PathBuf,
    reserved: u64,
}

impl Pool {
    pub(super) fn prepare(
        budget: &mut TrialBudget,
        ordinal: usize,
        study: &Value,
        path: &Path,
        command: &mut std::process::Command,
    ) -> Result<Self> {
        let dir = path.with_extension("work");
        let lp = dir.join("restricted.lp");
        let mut files = Vec::new();
        let mut sources = Vec::new();
        let mut left = budget.disk_left();
        budget.stage(ordinal, "pool_sources", |check| -> Result<()> {
            let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            let mut query = db.prepare("SELECT json_extract(receipt,'$.output.routes'),cost FROM attempts JOIN verdict USING(ordinal) WHERE ordinal=?1 AND seed=?2 AND cost IS NOT NULL")?;
            let matrix = study["matrix"].as_array().ok_or_else(stale)?;
            let target = &matrix[ordinal-1];
            for (i, row) in matrix[..ordinal-1].iter().enumerate() {
                if row["case"] != target["case"] || row["pool_start"] != false || row["arm"] != study["contract"]["baseline"] { continue; }
                check().map_err(storage)?;
                let (routes,cost):(String,i64) = query.query_row(params![i+1,row["seed"].as_u64()], |r| Ok((r.get(0)?,r.get(1)?))).map_err(|_|bad("Pooling requires checked baseline trials for every seed"))?;
                let file = dir.join(format!("parent-{i}"));
                let data=format!("{{\"routes\":{routes},\"cost\":{cost},\"hard\":0}}");
                write_scratch(&file,data.as_bytes(),&mut left)?;
                sources.push(json!({"ordinal":i+1,"seed":row["seed"],"cost":cost,"build":study["contract"]["versions"][row["arm"].as_str().ok_or_else(stale)?]}));
                files.push(file);
            }
            if files.len()<2 {return Err(bad("At least two checked parents are required"));}
            Ok(())
        }).map_err(storage)??;
        // LP and stdout each have the judge's per-file limit. Leave room for both.
        let reserved = budget.disk_left() - left + left.div_ceil(2).min(16 << 20);
        budget.reserve_scratch(reserved).map_err(storage)?;
        command
            .args(["routes", "pool-input"])
            .arg(&lp)
            .arg("1")
            .args(&files);
        Ok(Self {
            files,
            sources,
            lp,
            reserved,
        })
    }

    pub(super) fn finish(
        self,
        budget: &mut TrialBudget,
        ordinal: usize,
        input: &Path,
    ) -> Result<Value> {
        let master = budget
            .stage(ordinal, "pool_decode", |_| -> Result<Value> {
                let mut data: Value = serde_json::from_reader(File::open(input).map_err(storage)?)
                    .map_err(storage)?;
                let mut master = data["master"].take();
                if master["scope"] != "restricted_pool"
                    || master["plan"]["routes"] != data["routes"]
                {
                    return Err(stale());
                }
                master["sources"] = json!(self.sources);
                for file in self.files.into_iter().chain([self.lp]) {
                    std::fs::remove_file(file).map_err(storage)?;
                }
                Ok(master)
            })
            .map_err(storage)??;
        budget.release_scratch(self.reserved);
        Ok(master)
    }
}

pub(super) fn consumed(master: &Value, output: &Value) -> bool {
    let initial = &master["plan"];
    output["initial"] == *initial
        && output["trace"][0][1] == 0
        && output["trace"][0][2] == initial["cost"]
        && output["cost"]
            .as_i64()
            .zip(initial["cost"].as_i64())
            .is_some_and(|(after, before)| after <= before)
}
