//! Typography, bundled: Mona Sans for the interface and headings, JetBrains
//! Mono for source and aligned numbers. A family the user picks replaces
//! Mona Sans; code stays mono.

use crate::native::ffi;
use std::path::{Path, PathBuf};

pub const BODY: &str = "Mona Sans";
pub const MONO: &str = "JetBrains Mono";

/// The faces in use: the user's family replaces the interface face only.
pub struct Faces {
    pub chosen: String,
    pub body: String,
}

impl Faces {
    pub fn new(chosen: String) -> Self {
        let body = if chosen.is_empty() {
            BODY.to_owned()
        } else {
            chosen.clone()
        };
        Self { chosen, body }
    }
}

/// Register the bundled faces and apply the saved choice. Call once, after
/// the application object exists and before QML loads.
pub fn install(data_dir: &Path) -> Faces {
    let failed = ffi::register_bundled_fonts();
    if failed > 0 {
        eprintln!("studio: {failed} bundled font files failed to register");
    }
    let faces = Faces::new(saved_family(data_dir));
    ffi::apply_application_font(&cxx_qt_lib::QString::from(faces.body.as_str()));
    faces
}

/// Persist and apply a new choice. Empty restores the bundled faces.
pub fn choose(data_dir: &Path, family: &str) -> std::io::Result<Faces> {
    let family = family.trim();
    save_family(data_dir, family)?;
    let faces = Faces::new(family.to_owned());
    ffi::apply_application_font(&cxx_qt_lib::QString::from(faces.body.as_str()));
    Ok(faces)
}

pub fn families() -> cxx_qt_lib::QStringList {
    ffi::font_families()
}

fn settings_path(data_dir: &Path) -> PathBuf {
    data_dir.join("settings.json")
}

fn read_settings(data_dir: &Path) -> serde_json::Value {
    std::fs::read(settings_path(data_dir))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}))
}

pub fn saved_family(data_dir: &Path) -> String {
    read_settings(data_dir)["font_family"]
        .as_str()
        .map(str::trim)
        .unwrap_or_default()
        .to_owned()
}

fn save_family(data_dir: &Path, family: &str) -> std::io::Result<()> {
    let mut settings = read_settings(data_dir);
    settings["font_family"] = family.into();
    std::fs::create_dir_all(data_dir)?;
    let path = settings_path(data_dir);
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, serde_json::to_vec_pretty(&settings)?)?;
    std::fs::rename(temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chosen_family_replaces_the_interface_face() {
        assert_eq!(Faces::new(String::new()).body, BODY);
        assert_eq!(Faces::new("Noto Sans".into()).body, "Noto Sans");
    }

    #[test]
    fn the_choice_round_trips_and_keeps_other_settings() {
        let dir = std::env::temp_dir().join(format!("studio-fonts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(settings_path(&dir), br#"{"other":1}"#).unwrap();
        save_family(&dir, " Noto Sans ".trim()).unwrap();
        assert_eq!(saved_family(&dir), "Noto Sans");
        assert_eq!(read_settings(&dir)["other"], 1);
        save_family(&dir, "").unwrap();
        assert_eq!(saved_family(&dir), "");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
