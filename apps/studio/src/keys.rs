//! Keyboard bindings: every action Studio answers to,
//! its default sequences and the user's own, kept in the desktop settings.
//! A sequence is Qt's portable text ("Ctrl+P", "G, O"); Qt reads Ctrl as
//! Command on macOS. Defaults follow Unix, Hermes and coding-harness
//! conventions.

use serde_json::{Value, json};
use std::path::Path;

pub struct Action {
    pub id: &'static str,
    pub title: &'static str,
    pub group: &'static str,
    pub defaults: &'static [&'static str],
}

pub const ACTIONS: [Action; 25] = [
    Action {
        id: "projects.switch",
        title: "Directories",
        group: "Everywhere",
        defaults: &["Ctrl+E"],
    },
    Action {
        id: "nav.back",
        title: "Back",
        group: "Everywhere",
        defaults: &["Alt+Left"],
    },
    Action {
        id: "sessions.open",
        title: "Search Studio sessions",
        group: "Everywhere",
        defaults: &["Ctrl+Shift+F"],
    },
    Action {
        id: "sessions.new",
        title: "New session",
        group: "Everywhere",
        defaults: &["Ctrl+N"],
    },
    Action {
        id: "chat.toggle",
        title: "Show or hide the chat pane",
        group: "Everywhere",
        defaults: &["Ctrl+J"],
    },
    Action {
        id: "palette.open",
        title: "Open the command palette",
        group: "Everywhere",
        defaults: &["Ctrl+K", "Ctrl+P"],
    },
    Action {
        id: "sidebar.toggle",
        title: "Collapse or expand the sidebar",
        group: "Everywhere",
        defaults: &["Ctrl+B"],
    },
    Action {
        id: "settings.open",
        title: "Open Settings",
        group: "Everywhere",
        defaults: &["Ctrl+,"],
    },
    Action {
        id: "settings.keyboard",
        title: "Open keyboard settings",
        group: "Everywhere",
        defaults: &["Ctrl+/"],
    },
    Action {
        id: "project.open",
        title: "Open directory",
        group: "Everywhere",
        defaults: &["Ctrl+O"],
    },
    Action {
        id: "page.search",
        title: "Search the page",
        group: "Models, datasets and runs",
        defaults: &["Ctrl+F", "/"],
    },
    Action {
        id: "page.import",
        title: "New dataset",
        group: "Models, datasets and runs",
        defaults: &["N"],
    },
    Action {
        id: "page.solve",
        title: "Run the open dataset",
        group: "Models, datasets and runs",
        defaults: &["S"],
    },
    Action {
        id: "run.new",
        title: "New run",
        group: "Models, datasets and runs",
        defaults: &["Shift+N"],
    },
    Action {
        id: "run.repeat",
        title: "Repeat the run",
        group: "Models, datasets and runs",
        defaults: &["Ctrl+D"],
    },
    Action {
        id: "run.start",
        title: "Start the run",
        group: "Models, datasets and runs",
        defaults: &["Ctrl+Return"],
    },
    Action {
        id: "page.replan",
        title: "Replan the run",
        group: "Models, datasets and runs",
        defaults: &["R"],
    },
    Action {
        id: "page.trace",
        title: "Trace the run",
        group: "Models, datasets and runs",
        defaults: &["T"],
    },
    Action {
        id: "go.dataset",
        title: "Go to the open dataset",
        group: "Models, datasets and runs",
        defaults: &["G, O"],
    },
    Action {
        id: "go.datasets",
        title: "Go to datasets",
        group: "Models, datasets and runs",
        defaults: &["G, D"],
    },
    Action {
        id: "go.runs",
        title: "Go to runs",
        group: "Models, datasets and runs",
        defaults: &["G, R"],
    },
    Action {
        id: "go.profiles",
        title: "Go to profiles",
        group: "Models, datasets and runs",
        defaults: &["G, P"],
    },
    Action {
        id: "go.models",
        title: "Go to models",
        group: "Models, datasets and runs",
        defaults: &["G, H"],
    },
    Action {
        id: "go.experiments",
        title: "Go to experiments",
        group: "Models, datasets and runs",
        defaults: &["G, E"],
    },
    Action {
        id: "go.artifacts",
        title: "Go to artifacts",
        group: "Models, datasets and runs",
        defaults: &["G, A"],
    },
];

const MODIFIERS: [&str; 4] = ["Ctrl", "Alt", "Shift", "Meta"];
/// Keys the interface itself answers to: a binding needs a modifier on them.
const PLAIN_RESERVED: [&str; 10] = [
    "Esc",
    "Tab",
    "Return",
    "Enter",
    "Space",
    "Left",
    "Right",
    "Up",
    "Down",
    "Backspace",
];
const MAX_STROKES: usize = 4;

/// One stroke in canonical form: modifiers in Ctrl, Alt, Shift, Meta order,
/// then one key, a letter upper-case.
fn stroke(text: &str) -> Result<String, String> {
    let mut modifiers = [false; 4];
    let mut key: Option<String> = None;
    // "Ctrl++" names the plus key.
    let text = text.trim();
    let parts: Vec<&str> = match text.strip_suffix("++") {
        _ if text == "+" => vec!["+"],
        Some(head) => head.split('+').chain(["+"]).collect(),
        None => text.split('+').collect(),
    };
    for part in parts {
        let part = part.trim();
        let modifier = MODIFIERS
            .iter()
            .position(|m| m.eq_ignore_ascii_case(part))
            .or_else(|| {
                ["Control", "Option", "Super", "Cmd"]
                    .iter()
                    .position(|m| m.eq_ignore_ascii_case(part))
                    .map(|i| [0, 1, 3, 0][i])
            });
        match modifier {
            Some(i) => modifiers[i] = true,
            None if part.is_empty() => return Err(format!("\"{text}\" has an empty key")),
            None if key.is_some() => return Err(format!("\"{text}\" names two keys")),
            None => {
                key = Some(if part.chars().count() == 1 {
                    part.to_uppercase()
                } else {
                    let mut chars = part.chars();
                    let first = chars.next().map(|c| c.to_ascii_uppercase());
                    first.into_iter().chain(chars).collect()
                })
            }
        }
    }
    let key = key.ok_or_else(|| format!("\"{text}\" has no key besides its modifiers"))?;
    if !modifiers.iter().any(|m| *m) && PLAIN_RESERVED.contains(&key.as_str()) {
        return Err(format!(
            "{key} alone moves through the interface; add a modifier"
        ));
    }
    let mut out: Vec<&str> = MODIFIERS
        .iter()
        .zip(modifiers)
        .filter_map(|(name, on)| on.then_some(*name))
        .collect();
    out.push(&key);
    Ok(out.join("+"))
}

/// A sequence in canonical form: up to four strokes joined by ", ", Qt's
/// separator (a comma alone is the comma key: "Ctrl+,").
pub fn normalize(sequence: &str) -> Result<String, String> {
    let strokes: Vec<String> = sequence
        .split(", ")
        .filter(|s| !s.trim().is_empty())
        .map(stroke)
        .collect::<Result<_, _>>()?;
    match strokes.len() {
        0 => Err("an empty sequence".to_string()),
        n if n > MAX_STROKES => Err(format!("a sequence has at most {MAX_STROKES} strokes")),
        _ => Ok(strokes.join(", ")),
    }
}

/// Two sequences collide when one starts the other: Qt would wait for
/// the longer one, or never reach it.
fn collides(a: &str, b: &str) -> bool {
    let a: Vec<&str> = a.split(", ").collect();
    let b: Vec<&str> = b.split(", ").collect();
    a.iter().zip(&b).all(|(x, y)| x == y)
}

fn find(id: &str) -> Option<&'static Action> {
    ACTIONS.iter().find(|a| a.id == id)
}

/// The user's sequences for an action, when they set any that still parse.
fn user(settings: &Value, id: &str) -> Option<Vec<String>> {
    let list = settings["keys"][id].as_array()?;
    Some(
        list.iter()
            .filter_map(Value::as_str)
            .filter_map(|s| normalize(s).ok())
            .collect(),
    )
}

/// Every action's sequences in effect: `{id: [sequence…]}`.
pub fn keymap(data_dir: &Path) -> Value {
    let settings = crate::settings::read(data_dir);
    // A user binding from an earlier version takes precedence over a new default.
    let claimed: Vec<_> = ACTIONS
        .iter()
        .filter_map(|a| user(&settings, a.id))
        .flatten()
        .collect();
    let map: serde_json::Map<String, Value> = ACTIONS
        .iter()
        .map(|a| {
            let sequences = user(&settings, a.id).unwrap_or_else(|| {
                a.defaults
                    .iter()
                    .filter(|s| !claimed.iter().any(|key| collides(s, key)))
                    .map(|s| (*s).to_string())
                    .collect()
            });
            (a.id.to_string(), json!(sequences))
        })
        .collect();
    Value::Object(map)
}

/// The actions as Settings lists them, with defaults and whether the user
/// changed them.
pub fn actions(data_dir: &Path) -> Value {
    let settings = crate::settings::read(data_dir);
    let map = keymap(data_dir);
    json!(
        ACTIONS
            .iter()
            .map(|a| json!({
                "id": a.id,
                "title": a.title,
                "group": a.group,
                "defaults": a.defaults,
                "sequences": map[a.id],
                "changed": user(&settings, a.id).is_some(),
            }))
            .collect::<Vec<_>>()
    )
}

/// Binds `sequences` to `id`, refusing a malformed sequence or one another
/// action already answers to. Binding the defaults again forgets the
/// user's own.
pub fn bind(data_dir: &Path, id: &str, sequences: &[String]) -> Result<(), String> {
    let action = find(id).ok_or_else(|| format!("no action named {id}"))?;
    let mut wanted: Vec<String> = Vec::new();
    for sequence in sequences {
        let sequence = normalize(sequence)?;
        if let Some(clash) = wanted.iter().find(|w| collides(w, &sequence)) {
            return Err(format!("{sequence} and {clash} overlap"));
        }
        wanted.push(sequence);
    }
    let map = keymap(data_dir);
    for other in ACTIONS.iter().filter(|a| a.id != id) {
        let taken = map[other.id]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str);
        for theirs in taken {
            if let Some(mine) = wanted.iter().find(|w| collides(w, theirs)) {
                return Err(format!(
                    "{mine} is taken by \u{201c}{}\u{201d}",
                    other.title
                ));
            }
        }
    }
    let mut keys = crate::settings::read(data_dir)["keys"].take();
    if !keys.is_object() {
        keys = json!({});
    }
    let defaults: Vec<&str> = action.defaults.to_vec();
    if wanted == defaults {
        keys.as_object_mut().map(|k| k.remove(id));
    } else {
        keys[id] = json!(wanted);
    }
    crate::settings::write(data_dir, "keys", keys).map_err(|e| e.to_string())
}

/// Restores one action's defaults, or every action's when `id` is empty.
/// A default another action now uses is refused, so no two collide.
pub fn reset(data_dir: &Path, id: &str) -> Result<(), String> {
    if id.is_empty() {
        return crate::settings::remove(data_dir, "keys").map_err(|e| e.to_string());
    }
    let action = find(id).ok_or_else(|| format!("no action named {id}"))?;
    let defaults: Vec<String> = action.defaults.iter().map(|s| (*s).to_string()).collect();
    bind(data_dir, id, &defaults)
}

/// The stroke a key press makes, from Qt's key code and modifiers; empty
/// for a bare modifier.
pub fn stroke_of(key: i32, modifiers: i32) -> String {
    const SHIFT: i32 = 0x0200_0000;
    const CONTROL: i32 = 0x0400_0000;
    const ALT: i32 = 0x0800_0000;
    const META: i32 = 0x1000_0000;
    let named = match key {
        0x0100_0000 => "Esc",
        0x0100_0001 | 0x0100_0002 => "Tab",
        0x0100_0003 => "Backspace",
        0x0100_0004 => "Return",
        0x0100_0005 => "Enter",
        0x0100_0006 => "Ins",
        0x0100_0007 => "Del",
        0x0100_0010 => "Home",
        0x0100_0011 => "End",
        0x0100_0012 => "Left",
        0x0100_0013 => "Up",
        0x0100_0014 => "Right",
        0x0100_0015 => "Down",
        0x0100_0016 => "PgUp",
        0x0100_0017 => "PgDown",
        0x20 => "Space",
        _ => "",
    };
    let key = if !named.is_empty() {
        named.to_string()
    } else if (0x0100_0030..0x0100_0053).contains(&key) {
        format!("F{}", key - 0x0100_0030 + 1)
    } else if (0x21..0x7f).contains(&key) {
        char::from(key as u8).to_ascii_uppercase().to_string()
    } else {
        return String::new();
    };
    let mut parts: Vec<&str> = [
        (CONTROL, "Ctrl"),
        (ALT, "Alt"),
        (SHIFT, "Shift"),
        (META, "Meta"),
    ]
    .iter()
    .filter(|(bit, _)| modifiers & bit != 0)
    .map(|(_, name)| *name)
    .collect();
    parts.push(&key);
    parts.join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("studio-keys-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sequences_normalize_to_qt_text() {
        assert_eq!(normalize("shift+ctrl+p").unwrap(), "Ctrl+Shift+P");
        assert_eq!(normalize("g, o").unwrap(), "G, O");
        assert_eq!(normalize("Ctrl++").unwrap(), "Ctrl++");
        assert_eq!(normalize("cmd+,").unwrap(), "Ctrl+,");
        assert_eq!(normalize("Ctrl+,, G").unwrap(), "Ctrl+,, G");
        assert!(normalize("Esc").is_err());
        assert!(normalize("Ctrl+Shift").is_err());
        assert!(normalize("A, B, C, D, E").is_err());
    }

    #[test]
    fn the_defaults_do_not_collide() {
        for (i, a) in ACTIONS.iter().enumerate() {
            for b in &ACTIONS[i + 1..] {
                for x in a.defaults {
                    for y in b.defaults {
                        assert!(!collides(x, y), "{} {x} vs {} {y}", a.id, b.id);
                    }
                }
            }
        }
    }

    #[test]
    fn a_binding_is_kept_refused_on_conflict_and_reset() {
        let dir = dir("bind");
        bind(&dir, "palette.open", &["Ctrl+Space".into()]).unwrap();
        assert_eq!(keymap(&dir)["palette.open"], json!(["Ctrl+Space"]));
        let taken = bind(&dir, "settings.open", &["Ctrl+Space".into()]).unwrap_err();
        assert!(taken.contains("command palette"), "{taken}");
        // A prefix of a chord collides with it.
        let prefix = bind(&dir, "settings.open", &["G".into()]).unwrap_err();
        assert!(prefix.contains("Go to"), "{prefix}");
        reset(&dir, "palette.open").unwrap();
        assert_eq!(keymap(&dir)["palette.open"], json!(["Ctrl+K", "Ctrl+P"]));
        assert_eq!(crate::settings::read(&dir)["keys"], json!({}));
        bind(&dir, "page.solve", &["Backspace".into()]).unwrap_err();
        bind(&dir, "page.solve", &["Ctrl+Backspace".into()]).unwrap();
        reset(&dir, "").unwrap();
        assert_eq!(keymap(&dir)["page.solve"], json!(["S"]));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn hermes_defaults_respect_existing_custom_shortcuts() {
        let dir = dir("hermes");
        let map = keymap(&dir);
        assert_eq!(map["sessions.new"], json!(["Ctrl+N"]));
        assert_eq!(map["sessions.open"], json!(["Ctrl+Shift+F"]));
        assert_eq!(map["sidebar.toggle"], json!(["Ctrl+B"]));
        assert_eq!(map["chat.toggle"], json!(["Ctrl+J"]));
        assert_eq!(map["page.search"], json!(["Ctrl+F", "/"]));
        crate::settings::write(&dir, "keys", json!({"page.import":["Ctrl+N"]})).unwrap();
        let map = keymap(&dir);
        assert_eq!(map["sessions.new"], json!([]));
        assert_eq!(map["page.import"], json!(["Ctrl+N"]));
        reset(&dir, "page.import").unwrap();
        assert_eq!(keymap(&dir)["sessions.new"], json!(["Ctrl+N"]));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn key_presses_become_strokes() {
        assert_eq!(stroke_of(0x50, 0x0400_0000), "Ctrl+P");
        assert_eq!(stroke_of(0x2f, 0), "/");
        assert_eq!(stroke_of(0x0100_0031, 0x0200_0000), "Shift+F2");
        assert_eq!(stroke_of(0x0100_0021, 0x0400_0000), "");
    }
}
