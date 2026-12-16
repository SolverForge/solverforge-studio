mod dispatch;
use std::io::Read;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let pinned = match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => false,
        [flag] if flag == "--pin-c101" => true,
        _ => return Err("usage: dispatch-check [--pin-c101] < plan.json".into()),
    };
    let mut bytes = Vec::new();
    std::io::stdin().take(65537).read_to_end(&mut bytes)?;
    let result = dispatch::solution::check(&bytes, pinned, include_bytes!("../load.lp"))?;
    println!("{result}");
    if result["valid"] != true {
        return Err("business rules or claimed result failed".into());
    }
    Ok(())
}
