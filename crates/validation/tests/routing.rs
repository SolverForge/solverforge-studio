use serde_json::json;
use studio_project::RequestId;
use studio_validation::routing::{Instance, Tours, full, pool};

#[test]
fn exact_cover_requires_both_incumbents_and_cannot_claim_a_global_bound() {
    let instance = Instance {
        nodes: vec![(0, 0, 0), (1, 0, 1), (2, 0, 1), (-1, 0, 1), (-2, 0, 1)],
        capacity: 2,
    };
    let sources = [
        Tours {
            routes: vec![vec![1, 2], vec![3], vec![4]],
            cost: 10,
            hard: 0,
        },
        Tours {
            routes: vec![vec![1], vec![2], vec![3, 4]],
            cost: 10,
            hard: 0,
        },
    ];
    let root = std::env::temp_dir().join(RequestId::generate().as_str());
    std::fs::create_dir(&root).unwrap();
    let evidence = pool::select(&instance, &sources, 3, &root.join("pool.lp"), 2.).unwrap();
    assert_eq!(evidence["mixed"], true);
    assert_eq!(evidence["restricted_bound"], 8.0);
    assert_eq!(
        pool::verify_selection(&instance, &sources, 3, &evidence)
            .unwrap()
            .cost,
        8
    );
    for (field, lie) in [
        ("scope", json!("full_instance")),
        ("bound", json!(8)),
        ("mixed", json!(false)),
        ("origins", json!([[1], [0]])),
        ("fallback_cost", json!(11)),
    ] {
        let mut bad = evidence.clone();
        bad[field] = lie;
        assert!(
            pool::verify_selection(&instance, &sources, 3, &bad).is_err(),
            "{field}"
        );
    }
    let slots = [pool::Occupancy {
        slot: "dock A, 09:00".into(),
        available: 1,
        tours: vec![vec![1, 2], vec![3, 4]],
    }];
    let limited =
        pool::select_with_slots(&instance, &sources, 3, &slots, &root.join("limited.lp"), 2.)
            .unwrap();
    assert_eq!(limited["restricted_bound"], 10.0);
    assert_eq!(
        pool::verify_with_slots(&instance, &sources, 3, &slots, &limited)
            .unwrap()
            .cost,
        10
    );
    assert!(pool::verify_selection(&instance, &sources, 3, &limited).is_err());
    let mut overbooked = evidence.clone();
    overbooked["occupancy"] = json!(slots);
    assert!(pool::verify_with_slots(&instance, &sources, 3, &slots, &overbooked).is_err());
    let result = full::solve(&instance, &root.join("full.lp"), 2.).unwrap();
    assert_eq!(result["scope"], "full_instance");
    assert_eq!(result["bound"], 8.0);
    assert_eq!(result["plan"]["cost"], 8);
    let missing = Tours {
        routes: vec![vec![1, 2], vec![3]],
        cost: 6,
        hard: 0,
    };
    let path = root.join("incomplete.lp");
    assert!(
        pool::select(&instance, &[missing], 3, &path, 2.)
            .unwrap_err()
            .to_string()
            .contains("unserved customer 4")
    );
    assert!(!path.exists());
    std::fs::remove_dir_all(root).unwrap();
}
