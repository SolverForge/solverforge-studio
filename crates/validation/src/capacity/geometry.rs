//! Exact axis-aligned checks of declared placements. Only explicit positions are checked.
use super::Contract;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Geometry {
    unit: String,
    bins: BTreeMap<String, [u32; 3]>,
    boxes: BTreeMap<String, Placement>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Placement {
    size: [u32; 3],
    origin: [i32; 3],
    orientation: String,
}

impl Placement {
    fn extent(&self) -> Result<[u32; 3], &'static str> {
        let [x, y, z] = self.size;
        match self.orientation.as_str() {
            "xyz" => Ok([x, y, z]),
            "xzy" => Ok([x, z, y]),
            "yxz" => Ok([y, x, z]),
            "yzx" => Ok([y, z, x]),
            "zxy" => Ok([z, x, y]),
            "zyx" => Ok([z, y, x]),
            _ => Err("Expected an xyz axis permutation"),
        }
    }
}

impl Geometry {
    pub(super) fn validate(&self, contract: &Contract) -> Result<(), &'static str> {
        if !matches!(self.unit.as_str(), "mm" | "cm" | "m" | "in" | "ft") {
            return Err("Expected a length unit: mm, cm, m, in or ft");
        }
        if self.bins.len() != contract.resources.len()
            || contract.resources.iter().any(|r| {
                r.initial != 0 || !self.bins.get(&r.id).is_some_and(|size| !size.contains(&0))
            })
        {
            return Err("Geometry requires positive bin dimensions and no anonymous initial loads");
        }
        if self.boxes.len() != contract.demands.len() || self.boxes.len() > 1000 {
            return Err("Expected one box per decision, up to 1000 boxes");
        }
        for demand in &contract.demands {
            let item = self.boxes.get(&demand.id).ok_or("Missing box")?;
            if item.extent()?.contains(&0) {
                return Err("Box dimensions must be positive");
            }
        }
        Ok(())
    }

    pub(super) fn inspect(&self, rows: &mut [Value]) -> Result<Value, &'static str> {
        let mut issues = Vec::new();
        let mut pairs = 0;
        for row in rows {
            let bin = row["id"].as_str().ok_or("Missing bin")?;
            let size = self.bins.get(bin).ok_or("Unknown bin")?;
            let mut placed = Vec::new();
            for contributor in row["contributors"]
                .as_array()
                .ok_or("Missing contributors")?
            {
                let id = contributor.as_str().ok_or("Missing contributor")?;
                let item = self.boxes.get(id).ok_or("Missing placement")?;
                let extent = item.extent()?;
                let lo = item.origin.map(i64::from);
                let hi: [i64; 3] = std::array::from_fn(|i| lo[i] + i64::from(extent[i]));
                let outside = (0..3).any(|i| lo[i] < 0 || hi[i] > i64::from(size[i]));
                if outside {
                    issues.push(json!({"bin":bin,"outside":id}));
                }
                placed.push((id, lo, hi, outside));
            }
            for i in 0..placed.len() {
                let (id, lo, hi, _) = placed[i];
                for j in 0..i {
                    let (other, a, b, _) = placed[j];
                    if (0..3).all(|k| lo[k] < b[k] && a[k] < hi[k]) {
                        placed[i].3 = true;
                        placed[j].3 = true;
                        pairs += 1;
                        if pairs <= 64 {
                            issues.push(json!({"bin":bin,"overlap":[other,id]}));
                        }
                    }
                }
            }
            let boxes: Vec<_> = placed.into_iter().map(|(id,origin,hi,failed)| {
                let extent: [i64;3] = std::array::from_fn(|i|hi[i]-origin[i]);
                json!({"id":id,"origin":origin,"extent":extent,"orientation":self.boxes[id].orientation,"failed":failed})
            }).collect();
            row["geometry"] = json!({"size":size,"boxes":boxes});
        }
        Ok(
            json!({"unit":self.unit,"verdict":if issues.is_empty(){"pass"}else{"fail"},"issues":issues,"overlap_count":pairs}),
        )
    }
}
