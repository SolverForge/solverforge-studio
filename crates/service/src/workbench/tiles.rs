//! One visible OpenStreetMap tile per request. No prefetch or offline downloads.
use super::{Service, ServiceError};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{fs, path::PathBuf, sync::LazyLock, time::Duration};

pub(crate) struct Tile {
    _reader: std::sync::Arc<()>,
    file: PathBuf,
    url: String,
    online: bool,
}
impl Service {
    pub(crate) fn tile_request(&self, args: &Value) -> Result<Tile, ServiceError> {
        let invalid = || ServiceError::new("invalid_tile", "Expected a visible XYZ tile");
        let z = args["z"]
            .as_u64()
            .filter(|z| *z <= 19)
            .ok_or_else(invalid)?;
        let axis = |key: &str| {
            args[key]
                .as_u64()
                .filter(|v| *v < (1u64 << z))
                .ok_or_else(invalid)
        };
        let (x, y) = (axis("x")?, axis("y")?);
        let online = args["allow_download"] == true
            && crate::preferences::road_network_block(&self.conn)?.is_none();
        let file = self
            .roads_cache()
            .ok_or_else(|| ServiceError::new("storage", "No map cache"))?
            .join("tiles")
            .join(format!("{z}-{x}-{y}.png"));
        Ok(Tile {
            _reader: self.queue.tile_readers.clone(),
            file,
            online,
            url: format!("https://tile.openstreetmap.org/{z}/{x}/{y}.png"),
        })
    }
}
static HTTP: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .user_agent(concat!(
            "SolverForge-Studio/",
            env!("CARGO_PKG_VERSION"),
            " (+https://github.com/SolverForge/solverforge-studio)"
        ))
        .timeout_global(Some(Duration::from_secs(12)))
        .build()
        .into()
});

fn valid(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.get(16..24) == Some(&[0, 0, 1, 0, 0, 0, 1, 0])
}

pub(crate) fn fetch(tile: Tile) -> Result<Value, ServiceError> {
    let reply = |bytes: Vec<u8>| json!({"ok":true,"image":format!("data:image/png;base64,{}",STANDARD.encode(bytes))});
    let unavailable = || ServiceError::new("tile_unavailable", "Street tile unavailable");
    let dir = tile.file.parent().ok_or_else(unavailable)?;
    if dir.is_symlink() || dir.parent().is_some_and(|p| p.is_symlink()) || tile.file.is_symlink() {
        return Err(unavailable());
    }
    let cached = fs::metadata(&tile.file)
        .ok()
        .filter(|m| m.is_file() && m.len() <= 1024 * 1024)
        .and_then(|m| Some((m.modified().ok()?, fs::read(&tile.file).ok()?)))
        .filter(|(_, b)| valid(b));
    if let Some((modified, bytes)) = &cached
        && (!tile.online
            || modified
                .elapsed()
                .is_ok_and(|d| d < Duration::from_secs(7 * 86400)))
    {
        return Ok(reply(bytes.to_owned()));
    }
    if !tile.online {
        return Err(unavailable());
    }
    let result = HTTP.get(&tile.url).call().and_then(|mut response| {
        response
            .body_mut()
            .with_config()
            .limit(1024 * 1024)
            .read_to_vec()
    });
    let Some(bytes) = result.ok().filter(|b| valid(b)) else {
        return cached.map(|(_, b)| reply(b)).ok_or_else(unavailable);
    };
    let temp = tile
        .file
        .with_extension(format!("{}.tmp", studio_project::RequestId::generate()));
    fs::create_dir_all(dir)
        .and_then(|_| fs::write(&temp, &bytes))
        .and_then(|_| fs::rename(&temp, &tile.file))
        .map_err(|e| ServiceError::new("storage", e.to_string()))?;
    Ok(reply(bytes))
}
