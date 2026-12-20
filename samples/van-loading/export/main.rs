use dispatch_check::capacity;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::Read;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let pinned = match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => false,
        [flag] if flag == "--pin-c101" => true,
        _ => return Err("usage: dispatch-check [--pin-c101] < plan.json".into()),
    };
    let mut bytes = Vec::new();
    std::io::stdin().take(65537).read_to_end(&mut bytes)?;
    if bytes.len() > 65536 {
        return Err("Plan exceeds 64 KiB".into());
    }
    let input: Value = serde_json::from_slice(&bytes)?;
    let known: Value = serde_json::from_slice(include_bytes!("../known.json"))?;
    let mut table: Value = serde_json::from_slice(include_bytes!("../load.lp.mapping.json"))?;
    if table["source_sha256"] != format!("{:x}", Sha256::digest(include_bytes!("../load.lp")))
        || input["vans"] != known["vans"]
        || input["crate_items"].as_array().map(Vec::len)
            != known["crate_items"].as_array().map(Vec::len)
    {
        return Err("Source or input facts differ".into());
    }
    table["unmapped"] = json!([]);
    let mut minutes = 0;
    let mut assignments = Vec::new();
    let mut pins = json!({});
    for decision in table["decisions"].as_array_mut().ok_or("Missing mapping")? {
        let find = |plan: &Value| {
            plan["crate_items"]
                .as_array()
                .and_then(|items| items.iter().find(|i| i["id"] == decision["id"]))
                .cloned()
                .ok_or("Missing item")
        };
        let item = find(&input)?;
        let fact = find(&known)?;
        let locked = pinned && item["id"] == "C-101";
        let slot = item["van_idx"].as_u64().ok_or("Missing assignment")?;
        let value = input["vans"]
            .get(usize::try_from(slot)?)
            .ok_or("Unknown slot")?["id"]
            .as_str()
            .ok_or("Missing resource")?;
        if item["minutes"] != fact["minutes"] || item["pinned"] != locked || (locked && slot != 0) {
            return Err("Changed cost or pin".into());
        }
        if slot == 0 {
            minutes += fact["minutes"].as_i64().ok_or("Missing cost")?;
        }
        if locked {
            pins[item["id"].as_str().ok_or("Missing ID")?] = json!(value);
        }
        decision["decoded"] = json!(value);
        decision["round_trip"] = json!(true);
        assignments.push(json!({"id":item["id"],"value":value}));
    }
    let report = capacity::recount(&table, true)?;
    let valid = report["verdict"] == "pass" && input["score"] == json!({"hard":0,"soft":-minutes});
    let failures: Vec<_> = report["resources"]
        .as_array()
        .ok_or("Missing resources")?
        .iter()
        .filter(|r| r["load"].as_u64() > r["capacity"].as_u64())
        .map(|r| {
            format!(
                "{}: {} > {} {}",
                r["id"].as_str().unwrap(),
                r["load"],
                r["capacity"],
                report["unit"].as_str().unwrap()
            )
        })
        .collect();
    let result = json!({"valid":valid,"report":report,"failures":failures,"minutes":minutes,"request":{"assignments":assignments,"pins":pins}});
    println!("{result}");
    if result["valid"] != true {
        return Err("business rules or claimed result failed".into());
    }
    Ok(())
}
