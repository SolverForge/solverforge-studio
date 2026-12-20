use serde_json::{Value, json};
use std::path::Path;
use studio_validation::formulation::external::{request, validate};

#[test]
fn external_trace_is_bound_to_the_source_and_settings_and_checks_every_candidate() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples/van-loading/load.lp");
    let settings = json!({"seconds":1});
    let req = request(&path, &settings).unwrap();
    let values: Vec<_> = req["columns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| u8::from(name == "a3" || name == "b2"))
        .collect();
    let event = |ms: u64, data: Value| {
        format!(
            "{}\n",
            json!({"version":req["version"],"request":req["request"],"elapsed_ms":ms,"data":data})
        )
    };
    let good = event(
        2,
        json!({"event":"candidate","values":values,"objective":6}),
    );
    let done = event(3, json!({"event":"complete","selected":0}));
    let check = |s: &str| validate(&path, &settings, s.as_bytes());
    let trace = format!("{good}{done}");
    let result = check(&trace).unwrap();
    assert_eq!(result["candidates"][0]["objective"], 6.0);
    assert_eq!(result["domain_verdict"], "unknown");
    assert!(validate(&path, &json!({"seconds":2}), trace.as_bytes()).is_err());
    for invalid in [
        json!({"values":values,"objective":5}),
        json!({"values":[0,0,1,1],"objective":0}),
        json!({"values":[0],"objective":0}),
    ] {
        let mut bad = invalid;
        bad["event"] = json!("candidate");
        assert!(check(&format!("{}{trace}", event(1, bad))).is_err());
    }
    let empty = event(4, json!({"event":"complete","selected":null}));
    let failed = event(
        4,
        json!({"event":"failure","code":"timeout","message":"Deadline reached"}),
    );
    assert_eq!(check(&empty).unwrap()["outcome"]["status"], "no_incumbent");
    assert_eq!(check(&failed).unwrap()["outcome"]["status"], "failed");
    for bad in [
        &good,
        &done,
        &format!("{trace}{failed}"),
        &format!("{good}{empty}"),
        &format!(
            "{}{trace}",
            event(5, json!({"event":"progress","message":"late"}))
        ),
        &trace.replace("studio-solver/1", "studio-solver/2"),
        &trace.trim_end().to_owned(),
    ] {
        assert!(check(bad).is_err(), "{bad}");
    }
}
