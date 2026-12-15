use super::{Service, ServiceError, described, invalid_argument};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

impl Service {
    pub(super) fn trends(&mut self, args: &Value) -> Result<Value, ServiceError> {
        let model = args["model"]
            .as_str()
            .ok_or_else(|| invalid_argument("model"))?;
        let manifest = described(self, model)?;
        let mut query = self.conn.prepare("SELECT r.id,r.dataset,coalesce(d.name,r.dataset),r.profile,p.name,r.experiment,r.finished_at,r.score,r.feasible,r.kpis
            FROM wb_runs r LEFT JOIN wb_datasets d ON d.id=r.dataset LEFT JOIN wb_profiles p ON p.id=r.profile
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
                    let mut item=manifest["kpis"].as_array().into_iter().flatten().find(|m|m["id"]==id).cloned().unwrap_or_else(||json!({"id":id,"label":kpi["label"].as_str().unwrap_or(id),"unit":kpi["unit"].as_str().unwrap_or_default()}));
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
            solves.push(json!({"run_id":run,"dataset_id":row.get::<_,String>(1)?,"dataset":row.get::<_,String>(2)?,"profile_id":row.get::<_,String>(3)?,"profile":row.get::<_,Option<String>>(4)?,"experiment_id":row.get::<_,Option<String>>(5)?,"finished_at":time,"score":row.get::<_,String>(7)?,"feasible":valid,"kpis":values}));
        }
        let share = (!solves.is_empty())
            .then(|| (1000. * feasible as f64 / solves.len() as f64).round_ties_even() / 1000.);
        Ok(json!({"ok":true,"model_id":model,"solves":solves,"kpis":series,"feasible_share":share}))
    }
}
