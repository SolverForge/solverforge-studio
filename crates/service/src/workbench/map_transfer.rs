//! Prepare replacements away from the live cache. The engine is the final offline reader.
use super::{
    Queue, ROADS_TIMEOUT, Service, ServiceError, answer, demo_roads, described, engine_for,
    maps::bounds, road_network_block, tables, travel_modes,
};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

type Result<T> = std::result::Result<T, ServiceError>;
#[derive(Default)]
pub(super) struct State(Mutex<Value>);
fn busy() -> ServiceError {
    ServiceError::new("busy", "Wait for the current map operation to finish")
}
fn storage(e: std::io::Error) -> ServiceError {
    ServiceError::new("storage", e.to_string())
}
fn online(db: &Connection) -> Result<()> {
    if road_network_block(db)?.is_some() {
        return Err(ServiceError::new(
            "offline",
            "Road downloads are disabled in Network",
        ));
    }
    Ok(())
}
pub(super) fn idle(db: &Connection) -> Result<()> {
    if db.query_row(
        "SELECT EXISTS(SELECT 1 FROM wb_runs WHERE status IN ('queued','solving'))",
        [],
        |r| r.get::<_, bool>(0),
    )? {
        return Err(ServiceError::new(
            "busy",
            "Wait for queued and active solves to finish",
        ));
    }
    Ok(())
}
impl State {
    pub(super) fn status(&self) -> Value {
        self.0.lock().unwrap().clone()
    }
    pub(super) fn idle(&self) -> Result<()> {
        if self.status()["active"] == true {
            Err(busy())
        } else {
            Ok(())
        }
    }
    fn phase(&self, phase: &str) -> Result<()> {
        let mut state = self.0.lock().unwrap();
        if state["cancel"] == true {
            return Err(ServiceError::new("cancelled", "Download cancelled"));
        }
        state["phase"] = json!(phase);
        Ok(())
    }
}
struct Transfer {
    db: PathBuf,
    root: PathBuf,
    exe: PathBuf,
    dataset: String,
    digest: String,
    request: Value,
    pinned: Option<&'static demo_roads::Pinned>,
    other_modes: bool,
}
pub(super) struct Stage(pub(super) PathBuf);
impl Stage {
    pub(super) fn create(root: &Path) -> Result<Self> {
        let path = root.with_file_name(format!(
            "roads-{}",
            studio_project::RequestId::generate().as_str()
        ));
        fs::create_dir(&path).map_err(storage)?;
        Ok(Self(path))
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
impl Transfer {
    fn run(mut self, queue: &Queue) -> Result<()> {
        let mut db = Connection::open(&self.db)?;
        online(&db)?;
        let stage = Stage::create(&self.root)?;
        let state = &queue.maps;
        state.phase("Downloading roads")?;
        if let Some(p) = self.pinned {
            let installed = demo_roads::install(&stage.0, p);
            state.phase("Verifying download")?;
            installed?;
        }
        self.request["roads"] = json!({"cache_dir":stage.0,"offline":false});
        let limits = queue.immediate(&Value::Null)?;
        if self.pinned.is_none() || self.other_modes {
            state.phase("Fetching travel modes")?;
            online(&db)?;
            answer(&limits, &self.exe, &self.request, "roads", ROADS_TIMEOUT)?;
        }
        state.phase("Checking roads offline")?;
        self.request["roads"]["offline"] = json!(true);
        answer(&limits, &self.exe, &self.request, "roads", ROADS_TIMEOUT)?;
        let mut files = vec![];
        for entry in fs::read_dir(&stage.0).map_err(storage)? {
            let entry = entry.map_err(storage)?;
            if entry.file_type().map_err(storage)?.is_file()
                && bounds(&entry.file_name().to_string_lossy()).is_some()
            {
                fs::File::options()
                    .write(true)
                    .open(entry.path())
                    .and_then(|f| f.sync_all())
                    .map_err(storage)?;
                files.push(entry);
            }
        }
        if files.is_empty() {
            return Err(ServiceError::new(
                "roads_unavailable",
                "No routing networks were downloaded",
            ));
        }
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        online(&tx)?;
        idle(&tx)?;
        if !tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM wb_datasets WHERE id=?1 AND plan_digest=?2)",
            [&self.dataset, &self.digest],
            |r| r.get::<_, bool>(0),
        )? || self.root.is_symlink()
        {
            return Err(ServiceError::new(
                "stale",
                "Dataset or map location changed",
            ));
        }
        state.phase("Installing verified roads")?;
        fs::create_dir_all(&self.root).map_err(storage)?;
        for entry in files {
            fs::rename(entry.path(), self.root.join(entry.file_name())).map_err(storage)?;
        }
        tx.commit()?;
        Ok(())
    }
}
impl Service {
    pub(super) fn map_transfer(&mut self, op: &str, args: &Value) -> Result<Value> {
        let queue = self.queue.clone();
        if op == "settings.map_progress" {
            return Ok(json!({"ok":true,"job":queue.maps.status()}));
        }
        if op == "settings.map_cancel" {
            let mut state = queue.maps.0.lock().unwrap();
            if state["active"] != true
                || state["id"] != args["id"]
                || state["phase"] == "Installing verified roads"
            {
                return Err(ServiceError::new("stale", "This download has finished"));
            }
            state["cancel"] = json!(true);
            return Ok(json!({"ok":true}));
        }
        queue.maps.idle()?;
        online(&self.conn)?;
        idle(&self.conn)?;
        let dataset = args["dataset"].as_str().unwrap_or_default().to_owned();
        let (model, _, _, digest) = self.wb_dataset(&dataset)?;
        let mut plan = self.dataset_plan(digest.as_deref())?;
        let card = described(self, &model)?;
        if card["roads"] != true {
            return Err(ServiceError::new(
                "invalid_argument",
                "Choose a routing dataset",
            ));
        }
        let pinned = demo_roads::covering(&tables::plan_places(&card, &plan));
        let other_modes = !travel_modes(&plan).is_empty();
        plan.as_object_mut()
            .ok_or_else(busy)?
            .remove("travelMatrix");
        let root = self.roads_cache().ok_or_else(busy)?;
        let transfer = Transfer {
            db: Path::new(self.conn.path().ok_or_else(busy)?).to_owned(),
            root,
            exe: engine_for(&self.conn, &model)?,
            dataset: dataset.clone(),
            digest: digest.unwrap_or_default(),
            request: json!({"model":model,"plan":plan,"command":"roads"}),
            pinned,
            other_modes,
        };
        let id = studio_project::RequestId::generate().0;
        let job = json!({"active":true,"id":id,"dataset":dataset,"phase":"Starting download"});
        self.map_start = Some(Box::new(move || {
            *queue.maps.0.lock().unwrap() = job;
            std::thread::spawn(move || {
                let result = transfer.run(&queue);
                let mut state = queue.maps.0.lock().unwrap();
                state["active"] = json!(false);
                state["phase"] = json!(match result {
                    Ok(()) => "Roads installed".to_string(),
                    Err(e) => e.message,
                });
            });
        }));
        Ok(json!({"ok":true,"id":id}))
    }
}
