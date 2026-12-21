//! The desktop's own preferences, one JSON object per user in the data
//! directory. Writing one key keeps every other.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Interface size in percent: Qt scales every window by it, read at launch.
pub const INTERFACE_SCALE: &str = "interface_scale";
/// Text size in percent: every font follows it, live.
pub const TEXT_SCALE: &str = "text_scale";

/// A size setting's lowest, highest and default percent.
pub fn scale_range(key: &str) -> (i64, i64, i64) {
    match key {
        INTERFACE_SCALE => (75, 200, 100),
        TEXT_SCALE => (80, 160, 100),
        _ => (100, 100, 100),
    }
}

/// A size setting as stored, held inside its range and to whole 5% steps.
pub fn scale(settings: &Value, key: &str) -> i32 {
    held(key, settings[key].as_i64().unwrap_or(scale_range(key).2))
}

/// A requested size, held inside the key's range and to whole 5% steps.
pub fn held(key: &str, percent: i64) -> i32 {
    let (low, high, _) = scale_range(key);
    (((percent.clamp(low, high) + 2) / 5) * 5) as i32
}

static LAUNCH_SCALE: OnceLock<i32> = OnceLock::new();

/// Hands the stored interface size to Qt before the application exists.
/// An explicit `QT_SCALE_FACTOR` wins; the launch scale then reads 0.
pub fn apply_interface_scale(data_dir: &Path) {
    let applied = if std::env::var_os("QT_SCALE_FACTOR").is_some() {
        0
    } else {
        let percent = scale(&read(data_dir), INTERFACE_SCALE);
        if percent != 100 {
            // SAFETY: called first thing in main, before Qt or any other thread starts.
            unsafe {
                std::env::set_var("QT_SCALE_FACTOR", format!("{}", f64::from(percent) / 100.0))
            };
        }
        percent
    };
    let _ = LAUNCH_SCALE.set(applied);
}

/// The interface size this process started with, 0 when the environment set it.
pub fn launch_scale() -> i32 {
    LAUNCH_SCALE.get().copied().unwrap_or(100)
}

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

    #[test]
    fn sizes_stay_in_range_on_five_percent_steps() {
        assert_eq!(scale(&json!({}), INTERFACE_SCALE), 100);
        assert_eq!(
            scale(&json!({"interface_scale": 500}), INTERFACE_SCALE),
            200
        );
        assert_eq!(scale(&json!({"interface_scale": 10}), INTERFACE_SCALE), 75);
        assert_eq!(scale(&json!({"text_scale": 123}), TEXT_SCALE), 125);
        assert_eq!(scale(&json!({"text_scale": "big"}), TEXT_SCALE), 100);
        assert_eq!(scale(&json!({"text_scale": 40}), TEXT_SCALE), 80);
    }
}
