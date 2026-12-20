//! Local JSON Lines service. One request at a time; EOF shuts down the worker.
use dispatch::{assignment, data, solver::SolverService};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    version: u32,
    id: String,
    operation: Operation,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Decision {
    id: String,
    value: String,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Operation {
    Solve { pin_c101: bool },
    Evaluate { c100: String, c101: String },
    Replay { assignments: Vec<Decision> },
}

async fn execute(op: Operation) -> Result<Value, String> {
    match op {
        Operation::Solve { pin_c101 } => {
            let mut plan = data::generate(data::default_demo_data());
            if pin_c101 {
                let item = plan
                    .crate_items
                    .iter_mut()
                    .find(|c| c.id == "C-101")
                    .ok_or("unknown pin")?;
                item.van_idx = Some(
                    plan.vans
                        .iter()
                        .position(|v| v.id == "van-2")
                        .ok_or("unknown van")?,
                );
                item.pinned = true;
            }
            let solution = SolverService::solve_once(plan).await?;
            Ok(json!({"plan": solution}))
        }
        Operation::Replay { assignments } => {
            let decisions: Vec<_> = assignments
                .iter()
                .map(|item| (item.id.as_str(), item.value.as_str()))
                .collect();
            let score = assignment::evaluate(&decisions)?;
            Ok(json!({"score":score,"seeded":cfg!(feature = "seed-capacity-fault")}))
        }
        Operation::Evaluate { c100, c101 } => {
            let score = assignment::evaluate(&[("C-100", &c100), ("C-101", &c101)])?;
            Ok(json!({"score":{"hard":score.hard(),"soft":score.soft()}}))
        }
    }
}

async fn reply(line: &[u8]) -> Value {
    let request = match serde_json::from_slice::<Request>(line) {
        Ok(request) => request,
        Err(error) => return json!({"version":1,"id":null,"error":error.to_string()}),
    };
    let id = request.id;
    if request.version != 1 || id.trim().is_empty() {
        return json!({"version":1,"id":id,"error":"expected version 1 and a nonempty id"});
    }
    match execute(request.operation).await {
        Ok(result) => json!({"version":1,"id":id,"result":result}),
        Err(error) => json!({"version":1,"id":id,"error":error}),
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut line = Vec::new();
    loop {
        line.clear();
        if input.by_ref().take(65537).read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        let response = if line.len() > 65536 {
            if !line.ends_with(b"\n") {
                input.skip_until(b'\n')?;
            }
            json!({"version":1,"id":null,"error":"request exceeds 64 KiB"})
        } else {
            reply(&line).await
        };
        writeln!(output, "{response}")?;
        output.flush()?;
    }
}
