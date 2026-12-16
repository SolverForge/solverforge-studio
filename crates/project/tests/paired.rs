use studio_project::paired::{Observation, contrast};

#[test]
fn credit_is_paired_and_censored_attempts_stay_in_the_denominator() {
    let mut rows = Vec::new();
    for (case, scale) in [("small", 1), ("large", 1000)] {
        for seed in 1..=5 {
            for (arm, price) in [("before", 100), ("after", 90)] {
                rows.push(Observation {
                    case: case.into(),
                    split: "protected".into(),
                    seed,
                    arm: arm.into(),
                    cost: Some(price * scale),
                    credit: true,
                    state: "valid".into(),
                    elapsed_s: 5.,
                    cpu_s: 5.,
                });
            }
        }
    }
    let compare = |data: &[Observation]| contrast(data, "protected", "before", "after");
    let all = compare(&rows).unwrap();
    assert_eq!(all["median_percent"], -10.0);
    assert_eq!(
        all["instance_bootstrap_95"],
        serde_json::json!([-10.0, -10.0])
    );
    rows[1].credit = false;
    rows[1].elapsed_s = 6.;
    let partial = compare(&rows).unwrap();
    assert_eq!(partial["planned_pairs"], 10);
    assert_eq!(partial["wins"], 9);
    assert_eq!(partial["lost_eligible"], 1);
    assert_eq!(partial["complete_instances"], 1);
    assert!(partial["instance_bootstrap_95"].is_null());
    assert!(compare(&rows[1..]).is_err());
    rows[1].seed = 2;
    assert!(compare(&rows).is_err());
}
