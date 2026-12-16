//! JSON Lines exchange for an independently executed mathematical solver.
use super::{Result, audit, certified};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{io::BufRead, path::Path};
use worker_highs::HighsJob;

const VERSION: &str = "studio-solver/1";
const MAX: u64 = 16 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Event {
    version: String,
    request: String,
    elapsed_ms: u64,
    data: Data,
}

#[derive(Deserialize)]
#[serde(tag = "event", rename_all = "snake_case", deny_unknown_fields)]
enum Data {
    Progress { message: String },
    Candidate { values: Vec<f64>, objective: f64 },
    Complete { selected: Option<usize> },
    Failure { code: String, message: String },
}

pub fn request(path: &Path, settings: &Value) -> Result<Value> {
    if !settings.is_object() || std::fs::metadata(path)?.len() > MAX {
        return Err("expected settings object and source up to 16 MiB".into());
    }
    let source = std::fs::read_to_string(path)?;
    let digest = format!("{:x}", Sha256::digest(source.as_bytes()));
    let model = super::review(path, &json!({"mode":"inspect"}))?;
    if model["supported"] != true {
        return Err("unsupported formulation".into());
    }
    let columns: Vec<_> = model["columns"]
        .as_array()
        .ok_or("missing columns")?
        .iter()
        .map(|c| &c["name"])
        .collect();
    let mut req = json!({"version":VERSION,"digest":digest,"format":path.extension().and_then(|s|s.to_str()),"source":source,"settings":settings,"columns":columns,"sense":model["sense"]});
    req["request"] = json!(format!("{:x}", Sha256::digest(serde_json::to_vec(&req)?)));
    Ok(req)
}

pub fn validate(path: &Path, settings: &Value, input: impl BufRead) -> Result<Value> {
    let req = request(path, settings)?;
    let h = HighsJob::new()?;
    h.read_model(path)?;
    let model = h.formulation()?;
    if !model.hessian.is_empty() && !certified(&model) {
        return Err("unsupported quadratic model".into());
    }
    let mut stream = input.take(MAX + 1);
    let mut elapsed = 0;
    let mut terminal = None;
    let mut candidates = Vec::new();
    let mut progress = Vec::new();
    let mut line = Vec::new();
    let mut count = 0;
    loop {
        line.clear();
        if stream.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        count += 1;
        if terminal.is_some() || stream.limit() == 0 || count > 4096 || line.last() != Some(&b'\n')
        {
            return Err("trailing, excessive or truncated solver output".into());
        }
        let event: Event = serde_json::from_slice(&line)?;
        if event.version != VERSION || req["request"] != event.request || event.elapsed_ms < elapsed
        {
            return Err("wrong solver version, request identity or event order".into());
        }
        elapsed = event.elapsed_ms;
        match event.data {
            Data::Progress { message } if !message.trim().is_empty() && message.len() <= 4096 => {
                progress.push(json!({"elapsed_ms":elapsed,"message":message}));
            }
            Data::Candidate { values, objective } if candidates.len() < 256 => {
                let (check, _) = audit(&model, &values, Some(objective), false)?;
                if check["consistent"] != true {
                    return Err(format!(
                        "invalid candidate at event {count}: {}",
                        check["violations"]
                    )
                    .into());
                }
                candidates.push(json!({"elapsed_ms":elapsed,"values":values,"objective":check["reconstructed"],"claimed":objective}));
            }
            Data::Complete { selected } => {
                let status = match selected {
                    Some(i) if i < candidates.len() => "completed",
                    None if candidates.is_empty() => "no_incumbent",
                    _ => return Err("invalid candidate selection".into()),
                };
                terminal = Some(json!({"status":status,"selected":selected}));
            }
            Data::Failure { code, message }
                if !code.trim().is_empty()
                    && code.len() <= 128
                    && !message.trim().is_empty()
                    && message.len() <= 4096 =>
            {
                terminal = Some(json!({"status":"failed","code":code,"message":message}));
            }
            _ => return Err("invalid solver event or candidate limit exceeded".into()),
        }
    }
    let outcome = terminal.ok_or("missing solver completion or failure")?;
    if std::fs::read(path)? != req["source"].as_str().ok_or("missing source")?.as_bytes() {
        return Err("source changed during validation".into());
    }
    Ok(
        json!({"version":VERSION,"request":req["request"],"digest":req["digest"],"outcome":outcome,"reported_ms":elapsed,"candidates":candidates,"progress":progress,"domain_verdict":"unknown"}),
    )
}
