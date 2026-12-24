//! Disk inventory is authoritative. Never take a deletion path from the caller.
use super::{
    ROADS_TIMEOUT, Service, ServiceError, answer, demo_roads, described, engine_for, hex_digest,
    road_network_block, roads_due, tables, travel_modes,
};
use rusqlite::params;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

type Result<T> = std::result::Result<T, ServiceError>;
fn storage(error: std::io::Error) -> ServiceError {
    ServiceError::new("storage", error.to_string())
}
fn invalid() -> ServiceError {
    ServiceError::new(
        "invalid_argument",
        "Choose a current map area or street tiles",
    )
}

pub(super) fn bounds(name: &str) -> Option<([f64; 4], &str)> {
    let key = name.strip_suffix(".json")?;
    let (area, mode) = key.split_once('~').unwrap_or((key, "car"));
    let [s, w, n, e]: [f64; 4] = area
        .split('_')
        .map(str::parse)
        .collect::<std::result::Result<Vec<_>, _>>()
        .ok()?
        .try_into()
        .ok()?;
    (s < n && w < e && s >= -90. && n <= 90. && w >= -180. && e <= 180. && !mode.is_empty())
        .then_some(([s, w, n, e], mode))
}

struct Entry {
    path: PathBuf,
    name: String,
    kind: &'static str,
    size: u64,
    modified: u128,
    kept: bool,
}
fn scan(root: &Path, dir: &Path, files: &mut Vec<Entry>) -> Result<()> {
    if dir.is_symlink() {
        return Err(invalid());
    }
    if !dir.try_exists().map_err(storage)? {
        return Ok(());
    }
    for item in fs::read_dir(dir).map_err(storage)? {
        let item = item.map_err(storage)?;
        let path = item.path();
        let ty = item.file_type().map_err(storage)?;
        if ty.is_dir() {
            scan(root, &path, files)?;
            continue;
        }
        if !ty.is_file() {
            continue;
        }
        let name = path
            .strip_prefix(root)
            .map_err(|_| invalid())?
            .to_str()
            .ok_or_else(invalid)?
            .replace(std::path::MAIN_SEPARATOR, "/");
        let info = item.metadata().map_err(storage)?;
        if name.ends_with(".lock") && info.len() == 0 {
            continue;
        }
        let kind = if dir == root && bounds(&name).is_some() {
            "network"
        } else if dir == root.join("tiles") && name.ends_with(".png") {
            "tiles"
        } else {
            "leftovers"
        };
        let modified = info
            .modified()
            .map_err(storage)?
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        files.push(Entry {
            path,
            name,
            kind,
            size: info.len(),
            modified,
            kept: false,
        });
    }
    Ok(())
}

impl Service {
    fn map_files(&self) -> Result<Vec<Entry>> {
        let root = self.roads_cache().ok_or_else(invalid)?;
        let mut files = vec![];
        scan(&root, &root, &mut files)?;
        files.sort_by_key(|f| (f.modified, f.name.clone()));
        let mut stmt = self
            .conn
            .prepare("SELECT EXISTS(SELECT 1 FROM map_kept WHERE name=?1)")?;
        for f in files.iter_mut().filter(|f| f.kind == "network") {
            f.kept = stmt.query_row([&f.name], |r| r.get(0))?;
        }
        Ok(files)
    }

    fn map_scope(&mut self, files: &[Entry]) -> Result<(Vec<Value>, Vec<Value>)> {
        let mut areas = vec![];
        for file in files.iter().filter(|f| f.kind == "network") {
            let (bbox, mode) = bounds(&file.name).ok_or_else(invalid)?;
            let source = demo_roads::named(&file.name).map(|p| p.source());
            areas.push(json!({"name":file.name,"bbox":bbox,"mode":mode,"bytes":file.size,"kept":file.kept,"modified":(file.modified/1_000_000) as u64,"source":source,"datasets":[]}));
        }
        let rows=self.conn.prepare("SELECT d.id,d.name,d.model,a.plan FROM wb_datasets d JOIN active_input a ON a.dataset=d.id WHERE a.plan IS NOT NULL ORDER BY d.name,d.id")?.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut datasets = vec![];
        for (id, name, model, digest) in rows {
            let Ok(card) = described(self, &model) else {
                continue;
            };
            if card["roads"] != true {
                continue;
            }
            let plan = self.dataset_plan(Some(&digest))?;
            let places = tables::plan_places(&card, &plan);
            let mut modes = travel_modes(&plan);
            modes.push("car".into());
            let mut covered = vec![];
            for area in &mut areas {
                let (bbox, mode) =
                    bounds(area["name"].as_str().ok_or_else(invalid)?).ok_or_else(invalid)?;
                let [s, w, n, e] = bbox;
                if !places.is_empty()
                    && modes.iter().any(|m| m == mode)
                    && places
                        .iter()
                        .all(|[lat, lon]| (s..=n).contains(lat) && (w..=e).contains(lon))
                {
                    covered.push(mode.to_string());
                    area["datasets"].as_array_mut().unwrap().push(json!(name));
                }
            }
            let missing: Vec<_> = modes.iter().filter(|m| !covered.contains(m)).collect();
            datasets.push(json!({"id":id,"name":name,"saved":!roads_due(&plan),"modes":modes,"missing":missing,"source":demo_roads::covering(&places).map(|p|p.source())}));
        }
        Ok((areas, datasets))
    }

    pub(crate) fn maps(&mut self, op: &str, args: &Value) -> Result<Value> {
        if matches!(
            op,
            "settings.map_progress" | "settings.map_download" | "settings.map_cancel"
        ) {
            return self.map_transfer(op, args);
        }
        let root = self.roads_cache().ok_or_else(invalid)?;
        let files = self.map_files()?;
        let name = args["name"].as_str().unwrap_or_default();
        if op == "settings.map_area" {
            let file = files
                .iter()
                .find(|f| f.name == name && f.kind == "network" && f.size <= super::MAX_ROADS_BYTES)
                .ok_or_else(invalid)?;
            let (bbox, _) = bounds(name).ok_or_else(invalid)?;
            let image =
                super::streets::render::<768>(&fs::read(&file.path).map_err(storage)?, bbox)
                    .ok_or_else(|| {
                        ServiceError::new(
                            "roads_unavailable",
                            "Cannot draw this network. Refresh the roads for its dataset.",
                        )
                    })?;
            return Ok(json!({"ok":true,"image":image,"name":name}));
        }
        if op == "settings.map_keep" {
            if !files.iter().any(|f| f.name == name && f.kind == "network") {
                return Err(invalid());
            }
            if args["keep"].as_bool().ok_or_else(invalid)? {
                self.conn
                    .execute("INSERT OR IGNORE INTO map_kept(name) VALUES (?1)", [name])?;
            } else {
                self.conn
                    .execute("DELETE FROM map_kept WHERE name=?1", [name])?;
            }
            return Ok(json!({"ok":true}));
        }
        if op == "settings.map_validate" {
            let dataset = args["dataset"].as_str().ok_or_else(invalid)?;
            let (model, _, _, digest) = self.wb_dataset(dataset)?;
            let mut plan = self.dataset_plan(digest.as_deref())?;
            if described(self, &model)?["roads"] != true {
                return Err(invalid());
            }
            plan.as_object_mut()
                .ok_or_else(invalid)?
                .remove("travelMatrix");
            let exe = engine_for(&self.conn, &model)?;
            // The maps reader unlinks invalid graphs even offline. Give it a
            // private directory so a read never deletes the user's cache.
            let stage = super::map_transfer::Stage::create(&root)?;
            for file in files.iter().filter(|file| file.kind == "network") {
                let dest = stage.0.join(&file.name);
                if fs::hard_link(&file.path, &dest).is_err() {
                    fs::copy(&file.path, dest).map_err(storage)?;
                }
            }
            let request = json!({"command":"roads","model":model,"plan":plan,"roads":{"cache_dir":stage.0,"offline":true}});
            answer(
                &self.queue.immediate(&Value::Null)?,
                &exe,
                &request,
                "roads",
                ROADS_TIMEOUT,
            )?;
            return Ok(json!({"ok":true,"dataset":dataset}));
        }
        let (areas, datasets) = self.map_scope(&files)?;
        let total = files.iter().map(|f| f.size).sum::<u64>();
        let sum = |kind: &str| {
            files
                .iter()
                .filter(|f| f.kind == kind)
                .map(|f| f.size)
                .sum::<u64>()
        };
        let limit: u64 = self
            .conn
            .query_row(
                "SELECT coalesce((SELECT value FROM meta WHERE key='map_limit'), '0')",
                [],
                |r| r.get::<_, String>(0),
            )?
            .parse()
            .map_err(|_| invalid())?;
        let free = root.parent().and_then(crate::receipts::available);
        if op == "settings.maps" {
            return Ok(
                json!({"ok":true,"path":root,"free":free,"bytes":total,"files":files.len(),"networks":sum("network"),"tiles":sum("tiles"),"leftovers":sum("leftovers"),"reclaimable":files.iter().filter(|f| !f.kept && f.kind!="leftovers").map(|f|f.size).sum::<u64>(),"areas":areas,"datasets":datasets,"limit":limit,"online":road_network_block(&self.conn)?.is_none(),"job":self.queue.maps.status()}),
            );
        }
        if op == "settings.map_limit" {
            let bytes = args["bytes"].as_u64().ok_or_else(invalid)?;
            self.conn.execute(
                "INSERT OR REPLACE INTO meta(key,value) VALUES ('map_limit',?1)",
                params![bytes.to_string()],
            )?;
            return Ok(json!({"ok":true}));
        }
        if !matches!(op, "settings.map_preview" | "settings.roads_clear") {
            return Err(invalid());
        }
        let mut chosen = vec![];
        let mut bytes = 0;
        let mut affected = vec![];
        for file in &files {
            if file.kept || file.kind == "leftovers" {
                continue;
            }
            let select = match name {
                "tiles" => file.kind == "tiles",
                "limit" => limit > 0 && total - bytes > limit,
                _ => file.name == name && file.kind == "network",
            };
            if select {
                bytes += file.size;
                chosen.push(file);
                if let Some(area) = areas.iter().find(|a| a["name"] == file.name) {
                    affected.extend(area["datasets"].as_array().unwrap().iter().cloned());
                }
            }
        }
        affected.sort_by(|a, b| a.as_str().cmp(&b.as_str()));
        affected.dedup();
        if chosen.is_empty() {
            return Err(ServiceError::new(
                "nothing_to_clear",
                "No removable files match this choice",
            ));
        }
        let keys: Vec<_> = chosen
            .iter()
            .map(|f| (&f.name, f.size, f.modified))
            .collect();
        let token =
            hex_digest(&serde_json::to_vec(&(name, keys, &affected)).map_err(|_| invalid())?);
        if op == "settings.map_preview" {
            return Ok(
                json!({"ok":true,"name":name,"bytes":bytes,"datasets":affected,"token":token,"count":chosen.len()}),
            );
        }
        if args["confirm"] != token {
            return Err(ServiceError::new(
                "stale",
                "Review the current files before removing them",
            ));
        }
        self.queue.maps.idle()?;
        super::map_transfer::idle(&self.conn)?;
        if std::sync::Arc::strong_count(&self.queue.tile_readers) > 1 {
            return Err(ServiceError::new(
                "busy",
                "Wait for the visible tiles to finish loading",
            ));
        }
        for file in chosen {
            fs::remove_file(&file.path).map_err(storage)?;
        }
        Ok(json!({"ok":true,"bytes":bytes}))
    }
}
