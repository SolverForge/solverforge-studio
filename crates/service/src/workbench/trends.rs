use super::{Service, ServiceError, described, invalid_argument};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

impl Service {
    pub(super) fn trends(&mut self, args: &Value) -> Result<Value, ServiceError> {
        let model = args["model"]
            .as_str()
            .ok_or_else(|| invalid_argument("model"))?;
        // KPI labels and units belong to the recorded execution. Only consult
        // the catalog for an empty history, to distinguish an unknown model.
        let mut query = self.conn.prepare("SELECT r.id,r.dataset,coalesce(d.name,r.dataset),r.profile,p.name,r.experiment,r.finished_at,r.score,r.feasible,r.kpis,
                i.revision,v.ordinal,i.prepared,r.config->>'profile_revision',r.config->>'build_digest',
                r.config->>'weights',r.judge_config->>'$.formulation.mapping'
            FROM wb_runs r LEFT JOIN wb_datasets d ON d.id=r.dataset LEFT JOIN wb_profiles p ON p.id=r.profile
            LEFT JOIN execution_input i ON i.run=r.id LEFT JOIN dataset_revision v ON v.id=i.revision
            WHERE r.model=?1 AND r.kind='solve' AND r.status IN ('completed','incomplete') AND r.score IS NOT NULL
            ORDER BY CAST(r.finished_at AS REAL),r.finished_at,r.rowid")?;
        let mut rows = query.query([model])?;
        let mut solves = Vec::new();
        let mut series: Vec<Value> = Vec::new();
        let mut indexes = HashMap::new();
        let mut feasible = 0usize;
        while let Some(row) = rows.next()? {
            let run: String = row.get(0)?;
            let time: Option<String> = row.get(6)?;
            let valid = row.get::<_, Option<bool>>(8)?.unwrap_or(false);
            feasible += usize::from(valid);
            let metrics: Value = serde_json::from_str(
                row.get::<_, Option<String>>(9)?.as_deref().unwrap_or("[]"),
            )
            .map_err(|_| ServiceError::new("storage", format!("Invalid KPI data for {run}")))?;
            let mut values = Map::new();
            for kpi in metrics.as_array().into_iter().flatten() {
                let Some(id) = kpi["id"].as_str() else {
                    continue;
                };
                indexes.entry(id.to_owned()).or_insert_with(||{
                    let mut item=json!({"id":id,"label":kpi["label"].as_str().unwrap_or(id),"unit":kpi["unit"].as_str().unwrap_or_default()});
                    item["points"]=json!([]);
                    series.push(item);
                    series.len()-1
                });
                if kpi["value"].is_number() {
                    values.insert(id.to_owned(), kpi["value"].clone());
                }
            }
            for (id, value) in &values {
                series[indexes[id]]["points"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!([time, value, run]));
            }
            solves.push(json!({"run_id":run,"dataset_id":row.get::<_,String>(1)?,"dataset":row.get::<_,String>(2)?,"profile_id":row.get::<_,String>(3)?,"profile":row.get::<_,Option<String>>(4)?,"experiment_id":row.get::<_,Option<String>>(5)?,"finished_at":time,"score":row.get::<_,String>(7)?,"feasible":valid,"kpis":values,
                "dataset_revision":row.get::<_,Option<String>>(10)?,"revision_number":row.get::<_,Option<i64>>(11)?,
                "prepared_digest":row.get::<_,Option<String>>(12)?,"profile_revision":row.get::<_,Option<i64>>(13)?,
                "build_digest":row.get::<_,Option<String>>(14)?,"weights":row.get::<_,Option<String>>(15)?,"mapping":row.get::<_,Option<String>>(16)?}));
        }
        drop(rows);
        drop(query);
        if solves.is_empty() {
            described(self, model)?;
        }
        let same_basis = solves.first().is_some_and(|first| {
            first["prepared_digest"].is_string()
                && first["build_digest"].is_string()
                && solves.iter().all(|s| {
                    [
                        "dataset_revision",
                        "prepared_digest",
                        "build_digest",
                        "mapping",
                        "weights",
                    ]
                    .iter()
                    .all(|key| s[*key] == first[*key])
                })
        });
        let share = (!solves.is_empty())
            .then(|| (1000. * feasible as f64 / solves.len() as f64).round_ties_even() / 1000.);
        Ok(
            json!({"ok":true,"model_id":model,"solves":solves,"kpis":series,"feasible_share":share,"same_basis":same_basis}),
        )
    }
}
