//! Native side of Studio's investigation view. Slow sample comparisons run
//! between two IPC reads, never inside the service writer or the Qt thread.
use serde_json::{Value, json};
use std::{io, path::Path};
use studio_project::RequestId;

pub fn is_investigation(op: &str) -> bool {
    matches!(
        op,
        "formulation.review"
            | "formulation.current"
            | "formulation.save_candidate"
            | "formulation.source"
            | "formulation.capture"
            | "formulation.replay"
            | "formulation.compare"
            | "check.inspect"
            | "check.import"
            | "check.current"
            | "check.preview"
            | "check.apply"
            | "check.discard"
            | "check.capture"
            | "check.correct_sample"
    )
}

/// The supplied key belongs to the primary operation. Follow-up reads always
/// query current state. The fallback review is the only write for a missing
/// formulation, so it inherits the caller's key.
pub fn investigate(
    socket: &Path,
    id: &RequestId,
    project: &str,
    revision: &str,
    op: &str,
    args: &Value,
) -> io::Result<Value> {
    if !is_investigation(op) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Unknown investigation operation",
        ));
    }
    let send = |id: &RequestId, name: &str, body: &Value| {
        super::ui_call(socket, id, name, Some(project), Some(revision), body)
    };
    let read_current = |body: &Value| send(&RequestId::generate(), "check.current", body);
    let context = args
        .get("file")
        .map_or_else(|| json!({}), |file| json!({"file":file}));
    if op == "check.correct_sample" {
        let current = read_current(&context)?;
        if current["ok"] != true || current["regression"] != args["regression"] {
            return Ok(current);
        }
        let result = crate::optimizer::replay::compare(&current);
        let mut now = read_current(&context)?;
        if now["ok"] == true
            && now["regression"] == current["regression"]
            && now["revision"] == current["revision"]
        {
            match result {
                Ok(report) => now["comparison"] = report,
                Err(error) => now["comparison_error"] = json!(error.to_string()),
            }
        }
        return Ok(now);
    }
    let reply = send(id, op, args)?;
    if op == "check.import" && reply["ok"] != true {
        let mut now = read_current(&context)?;
        if let Some(violations) = reply["error"]
            .as_str()
            .and_then(|text| serde_json::from_str::<Vec<Value>>(text).ok())
            .filter(|rows| {
                rows.iter()
                    .all(|row| row["contributors"].is_array() && row["constraint"].is_string())
            })
        {
            now["import_violations"] = Value::Array(violations);
        } else {
            now["import_error"] = reply["error"].clone();
        }
        return Ok(now);
    }
    if op == "formulation.current" && reply["restored"] == false {
        return send(
            id,
            "formulation.review",
            &json!({"file":args["file"],"mode":"inspect"}),
        );
    }
    if op.starts_with("formulation.")
        || reply["ok"] != true
        || matches!(op, "check.inspect" | "check.current")
    {
        return Ok(reply);
    }
    let mut now = read_current(&context)?;
    if op == "check.preview" && reply["diff"]["parent"] == now["active"] {
        now["proposal"] = reply;
    }
    Ok(now)
}
