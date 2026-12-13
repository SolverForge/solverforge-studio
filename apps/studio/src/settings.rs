//! The desktop's own preferences, one JSON object per user in the data
//! directory. Writing one key keeps every other.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};

fn path(data_dir: &Path) -> PathBuf {
    data_dir.join("settings.json")
}

pub fn read(data_dir: &Path) -> Value {
    std::fs::read(path(data_dir))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

pub fn write(data_dir: &Path, key: &str, value: Value) -> std::io::Result<()> {
    let mut settings = read(data_dir);
    settings[key] = value;
    std::fs::create_dir_all(data_dir)?;
    let path = path(data_dir);
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, serde_json::to_vec_pretty(&settings)?)?;
    std::fs::rename(temp, path)
}

/// Forgets one key: its default applies again.
pub fn remove(data_dir: &Path, key: &str) -> std::io::Result<()> {
    let mut settings = read(data_dir);
    if settings
        .as_object_mut()
        .and_then(|s| s.remove(key))
        .is_none()
    {
        return Ok(());
    }
    let path = path(data_dir);
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, serde_json::to_vec_pretty(&settings)?)?;
    std::fs::rename(temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_round_trips_and_keeps_the_others() {
        let dir = std::env::temp_dir().join(format!("studio-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(path(&dir), br#"{"other":1}"#).unwrap();
        write(&dir, "rail_collapsed", json!(true)).unwrap();
        assert_eq!(read(&dir)["rail_collapsed"], true);
        assert_eq!(read(&dir)["other"], 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
