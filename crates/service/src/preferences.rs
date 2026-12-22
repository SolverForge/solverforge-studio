//! Network preferences and local cache management.

use crate::dispatch::{Service, ServiceError, now};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::path::Path;

struct Preference {
    key: &'static str,
    default: bool,
}

const PREFERENCES: [Preference; 2] = [
    Preference {
        key: "network.offline",
        default: false,
    },
    Preference {
        key: "network.openstreetmap",
        default: true,
    },
];

fn find(key: &str) -> Result<&'static Preference, ServiceError> {
    PREFERENCES
        .iter()
        .find(|p| p.key == key)
        .ok_or_else(|| ServiceError::new("unknown_setting", format!("no setting named {key}")))
}

/// Bytes and files under `dir`, following no links.
fn usage(dir: &Path) -> (u64, u64) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (0, 0);
    };
    entries
        .flatten()
        .fold((0, 0), |(bytes, files), entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => {
                let (b, f) = usage(&entry.path());
                (bytes + b, files + f)
            }
            Ok(kind) if kind.is_file() => {
                (bytes + entry.metadata().map_or(0, |m| m.len()), files + 1)
            }
            _ => (bytes, files),
        })
}

fn preference_value(conn: &rusqlite::Connection, key: &str) -> Result<Value, ServiceError> {
    let preference = find(key)?;
    let stored: Option<String> = conn
        .query_row(
            "SELECT value FROM preferences WHERE key=?1",
            params![key],
            |r| r.get(0),
        )
        .optional()?;
    Ok(stored
        .and_then(|v| serde_json::from_str(&v).ok())
        .filter(Value::is_boolean)
        .unwrap_or_else(|| json!(preference.default)))
}
pub(crate) fn road_network_block(
    conn: &rusqlite::Connection,
) -> Result<Option<&'static str>, ServiceError> {
    Ok(if preference_value(conn, "network.offline")? == true {
        Some("offline")
    } else if preference_value(conn, "network.openstreetmap")? != true {
        Some("openstreetmap_off")
    } else {
        None
    })
}

impl Service {
    fn map_project<'a>(&self, args: &'a Value) -> Result<&'a str, ServiceError> {
        let project = args["project"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| ServiceError::new("invalid_argument", "name a project"))?;
        if project == "catalog" {
            return Ok(project);
        }
        let exists: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM projects WHERE id=?1)",
            [project],
            |row| row.get(0),
        )?;
        if !exists {
            return Err(ServiceError::new("unknown_project", "No such project"));
        }
        Ok(project)
    }

    fn preferences_view(&self) -> Result<Value, ServiceError> {
        let mut values = Vec::new();
        for preference in &PREFERENCES {
            let stored: bool = self.conn.query_row(
                "SELECT count(*) > 0 FROM preferences WHERE key=?1",
                params![preference.key],
                |r| r.get(0),
            )?;
            values.push(json!({
                "key": preference.key,
                "value": preference_value(&self.conn, preference.key)?,
                "default": json!(preference.default),
                "source": if stored { "user" } else { "default" },
                "expected": "true or false",
            }));
        }
        let database = self.conn.path().map(Path::new);
        let data = database.and_then(Path::parent);
        let place = |dir: Option<&Path>| {
            dir.map_or(Value::Null, |dir| {
                let (bytes, files) = usage(dir);
                json!({"path": dir.display().to_string(), "bytes": bytes, "files": files})
            })
        };
        let database_bytes = database.map_or(0, |db| {
            ["", "-wal", "-shm"]
                .iter()
                .filter_map(|suffix| std::fs::metadata(format!("{}{suffix}", db.display())).ok())
                .map(|m| m.len())
                .sum::<u64>()
        });
        Ok(json!({
            "ok": true,
            "values": values,
            "parallel_solves": self.queue.slots(),
            "storage": {
                "data": place(data),
                "database_bytes": database_bytes,
                "artifacts": place(data.map(|d| d.join("artifacts")).as_deref()),
                "roads": place(data.map(|d| d.join("roads")).as_deref()),
            },
        }))
    }

    /// `settings.*`: read, change and reset preferences, revoke road
    /// downloads and clear the road cache.
    pub(crate) fn preferences_op(&mut self, op: &str, args: &Value) -> Result<Value, ServiceError> {
        match op {
            "settings.get" => self.preferences_view(),
            "settings.dismiss_archive" => {
                self.conn.execute(
                    "DELETE FROM meta WHERE key='comparison_archive' AND value=?1",
                    [args["path"].as_str()],
                )?;
                Ok(json!({"ok":true}))
            }
            "settings.set" => {
                let key = args["key"].as_str().unwrap_or_default();
                let preference = find(key)?;
                let value = &args["value"];
                if !value.is_boolean() {
                    return Err(ServiceError::new(
                        "invalid_setting",
                        format!("{key} takes true or false"),
                    ));
                }
                if *value == json!(preference.default) {
                    self.conn
                        .execute("DELETE FROM preferences WHERE key=?1", params![key])?;
                } else {
                    self.conn.execute(
                        "INSERT INTO preferences (key, value, updated_at) VALUES (?1, ?2, ?3)
                         ON CONFLICT(key) DO UPDATE SET value=excluded.value,
                                                        updated_at=excluded.updated_at",
                        params![key, value.to_string(), now()],
                    )?;
                }
                self.preferences_view()
            }
            "settings.map_style" | "settings.set_map_style" => {
                const STYLES: [&str; 4] = ["original", "schematic", "hacker", "grid"];
                let project = self.map_project(args)?;
                let key = format!("map_style.{project}");
                let style = if op == "settings.map_style" {
                    let stored: Option<String> = self
                        .conn
                        .query_row("SELECT value FROM preferences WHERE key=?1", [&key], |r| {
                            r.get(0)
                        })
                        .optional()?;
                    stored
                        .and_then(|s| serde_json::from_str::<String>(&s).ok())
                        .filter(|s| STYLES.contains(&s.as_str()))
                        .unwrap_or_else(|| STYLES[0].to_owned())
                } else {
                    let style = args["style"]
                        .as_str()
                        .filter(|s| STYLES.contains(s))
                        .ok_or_else(|| {
                            ServiceError::new(
                                "invalid_setting",
                                "map style is one of original, schematic, hacker, grid",
                            )
                        })?;
                    if style == STYLES[0] {
                        self.conn
                            .execute("DELETE FROM preferences WHERE key=?1", [&key])?;
                    } else {
                        self.conn.execute(
                            "INSERT INTO preferences (key, value, updated_at) VALUES (?1, ?2, ?3)
                             ON CONFLICT(key) DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at",
                            params![key, json!(style).to_string(), now()])?;
                    }
                    style.to_owned()
                };
                Ok(json!({"ok": true, "project": project, "style": style}))
            }
            // One key, one section ("network"), or everything.
            "settings.reset" => {
                match (args["key"].as_str(), args["section"].as_str()) {
                    (Some(key), _) => {
                        find(key)?;
                        self.conn
                            .execute("DELETE FROM preferences WHERE key=?1", params![key])?;
                    }
                    (None, Some(section)) => {
                        let prefix = format!("{section}.");
                        if !PREFERENCES.iter().any(|p| p.key.starts_with(&prefix)) {
                            return Err(ServiceError::new(
                                "unknown_setting",
                                format!("no settings section named {section}"),
                            ));
                        }
                        self.conn.execute(
                            "DELETE FROM preferences WHERE substr(key, 1, length(?1)) = ?1",
                            params![prefix],
                        )?;
                    }
                    (None, None) => {
                        self.conn.execute("DELETE FROM preferences", [])?;
                    }
                }
                self.preferences_view()
            }
            // Clearing the cache cannot interrupt a running solve.
            "settings.roads_clear" => {
                let solving: i64 = self.conn.query_row(
                    "SELECT count(*) FROM wb_runs WHERE status IN ('queued','solving')",
                    [],
                    |r| r.get(0),
                )?;
                if solving > 0 {
                    return Err(ServiceError::new(
                        "busy",
                        "solves are queued or running; clear the road cache when they finish",
                    ));
                }
                let roads = self
                    .conn
                    .path()
                    .and_then(|db| Path::new(db).parent())
                    .map(|data| data.join("roads"))
                    .ok_or_else(|| ServiceError::new("storage", "no service database"))?;
                if roads.is_dir() {
                    std::fs::remove_dir_all(&roads)
                        .map_err(|e| ServiceError::new("storage", e.to_string()))?;
                }
                self.preferences_view()
            }
            _ => Err(ServiceError::new("unknown_op", format!("unknown op {op}"))),
        }
    }
}
