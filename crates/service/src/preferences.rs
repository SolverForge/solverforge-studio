//! The user's preferences the service applies (PLAN §8 Settings): how many
//! solves run at once, the solve limits every model starts from, and what
//! the network may be used for. Each key has a default; a stored value wins
//! and a reset removes it, so every answer says where its value came from.

use crate::dispatch::{Service, ServiceError, now};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::path::Path;

enum Kind {
    /// A whole number from `min` to `max`.
    Count {
        min: u64,
        max: u64,
    },
    Flag,
}

struct Preference {
    key: &'static str,
    kind: Kind,
    /// The default: a count, or 0/1 for a flag.
    default: u64,
}

const PREFERENCES: [Preference; 5] = [
    // 0 is upstream's automatic policy: a quarter of the logical CPUs.
    Preference {
        key: "solving.parallel_solves",
        kind: Kind::Count { min: 0, max: 256 },
        default: 0,
    },
    Preference {
        key: "solving.seconds",
        kind: Kind::Count {
            min: 1,
            max: 86_400,
        },
        default: 60,
    },
    Preference {
        key: "solving.unimproved_seconds",
        kind: Kind::Count {
            min: 0,
            max: 86_400,
        },
        default: 20,
    },
    // Offline: no road network is downloaded; cached ones still measure.
    Preference {
        key: "network.offline",
        kind: Kind::Flag,
        default: 0,
    },
    // OpenStreetMap's Overpass service may be asked for roads.
    Preference {
        key: "network.openstreetmap",
        kind: Kind::Flag,
        default: 1,
    },
];

impl Preference {
    fn default_value(&self) -> Value {
        match self.kind {
            Kind::Count { .. } => json!(self.default),
            Kind::Flag => json!(self.default == 1),
        }
    }

    fn accepts(&self, value: &Value) -> bool {
        match self.kind {
            Kind::Count { min, max } => value.as_u64().is_some_and(|n| (min..=max).contains(&n)),
            Kind::Flag => value.is_boolean(),
        }
    }

    fn expected(&self) -> String {
        match self.kind {
            Kind::Count { min, max } => format!("a whole number from {min} to {max}"),
            Kind::Flag => "true or false".to_string(),
        }
    }
}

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

impl Service {
    /// A preference's value: the user's, or the default.
    pub(crate) fn preference(&self, key: &str) -> Result<Value, ServiceError> {
        let preference = find(key)?;
        let stored: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM preferences WHERE key=?1",
                params![key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(stored
            .and_then(|v| serde_json::from_str(&v).ok())
            .filter(|v| preference.accepts(v))
            .unwrap_or_else(|| preference.default_value()))
    }

    /// Applies the preferences the service holds in memory: the queue's
    /// parallel solves.
    pub(crate) fn apply_preferences(&self) -> Result<(), ServiceError> {
        let parallel = self.preference("solving.parallel_solves")?;
        self.queue
            .set_parallel(parallel.as_u64().unwrap_or_default() as usize);
        Ok(())
    }

    /// The solve limits every model starts from, the user's where set.
    pub(crate) fn solve_defaults(&self) -> Result<Value, ServiceError> {
        Ok(json!({"solve": {
            "seconds": self.preference("solving.seconds")?,
            "unimproved_seconds": self.preference("solving.unimproved_seconds")?,
        }}))
    }

    /// Whether a road download the user allowed may happen now: offline
    /// allows none, and OpenStreetMap off allows no area around a dataset.
    pub(crate) fn road_download_allowed(&self, grant: &str) -> Result<bool, ServiceError> {
        if self.preference("network.offline")? == true {
            return Ok(false);
        }
        if grant.starts_with("openstreetmap:") && self.preference("network.openstreetmap")? != true
        {
            return Ok(false);
        }
        Ok(self.conn.query_row(
            "SELECT count(*) > 0 FROM wb_road_grants WHERE key=?1",
            params![grant],
            |r| r.get(0),
        )?)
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
                "value": self.preference(preference.key)?,
                "default": preference.default_value(),
                "source": if stored { "user" } else { "default" },
                "expected": preference.expected(),
            }));
        }
        let mut grants = self.conn.prepare(
            "SELECT g.key, g.dataset, coalesce(d.name, ''), g.granted_at
             FROM wb_road_grants g LEFT JOIN wb_datasets d ON d.id = g.dataset
             ORDER BY g.granted_at DESC",
        )?;
        let grants: Vec<Value> = grants
            .query_map([], |r| {
                Ok(
                    json!({"key": r.get::<_, String>(0)?, "dataset": r.get::<_, String>(1)?,
                          "dataset_name": r.get::<_, String>(2)?,
                          "granted_at": r.get::<_, String>(3)?}),
                )
            })?
            .collect::<Result<_, _>>()?;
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
            "road_grants": grants,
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
            "settings.set" => {
                let key = args["key"].as_str().unwrap_or_default();
                let preference = find(key)?;
                let value = &args["value"];
                if !preference.accepts(value) {
                    return Err(ServiceError::new(
                        "invalid_setting",
                        format!("{key} takes {}", preference.expected()),
                    ));
                }
                if *value == preference.default_value() {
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
                self.apply_preferences()?;
                self.preferences_view()
            }
            // One key, one section ("solving"), or everything.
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
                self.apply_preferences()?;
                self.preferences_view()
            }
            "settings.road_revoke" => {
                let key = args["key"].as_str().unwrap_or_default();
                let removed = self
                    .conn
                    .execute("DELETE FROM wb_road_grants WHERE key=?1", params![key])?;
                if removed == 0 {
                    return Err(ServiceError::new(
                        "not_found",
                        format!("no road download allowed as {key}"),
                    ));
                }
                self.preferences_view()
            }
            // Downloaded networks are fetched again, with permission, when a
            // run needs them; a solve reading them now keeps them.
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
