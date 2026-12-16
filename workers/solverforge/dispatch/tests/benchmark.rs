use serde_json::Value;
use std::process::Command;

#[test]
fn benchmark_hides_the_capacity_error_until_unpinned() {
    for pinned in [true, false] {
        let mut cli = Command::new(env!("CARGO_BIN_EXE_dispatch"));
        cli.arg("solve");
        if pinned {
            cli.arg("--pin-c101");
        }
        let output = cli.output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let plan: Value = serde_json::from_slice(&output.stdout).unwrap();
        let mut decisions = Vec::new();
        for item in plan["crate_items"].as_array().unwrap() {
            let id = item["id"].as_str().unwrap();
            let van = &plan["vans"][item["van_idx"].as_u64().unwrap() as usize];
            decisions.push((id, van["id"].as_str().unwrap()));
            assert_eq!(item["pinned"], pinned && id == "C-101");
        }
        let fresh = dispatch::assignment::evaluate(&decisions).unwrap();
        assert_eq!(serde_json::to_value(fresh).unwrap(), plan["score"]);
        let fault = cfg!(feature = "seed-capacity-fault") && !pinned;
        assert_eq!(
            (fresh.hard(), fresh.soft()),
            (0, if fault { 0 } else { -6 })
        );
        assert!(decisions.contains(&("C-100", "van-3")));
        assert!(decisions.contains(&("C-101", if fault { "van-3" } else { "van-2" })));
    }
}

#[test]
fn malformed_assignments_never_reach_the_engine() {
    use dispatch::assignment::fixed_plan;
    assert!(fixed_plan(&[("C-100", "van-2")]).is_err());
    assert!(fixed_plan(&[("C-100", "van-3"), ("C-100", "van-2")]).is_err());
    assert!(fixed_plan(&[("C-100", "van-2"), ("C-101", "van-5")]).is_err());
}

#[test]
fn retained_scores_survive_rejected_moves_and_replay() {
    use dispatch::{assignment::fixed_plan, constraints::create_constraints};
    use solverforge::{ScoreDirector, analyze};

    let plan = fixed_plan(&[("C-100", "van-3"), ("C-101", "van-2")]).unwrap();
    let mut director = ScoreDirector::new(plan, create_constraints());
    director.calculate_score();
    let mut seed = 0x4ab9_8531_u32;
    let mut seen = [false; 4];
    for step in 0..512 {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let i = (seed & 1) as usize;
        let previous = director.working_solution().crate_items[i].van_idx;
        let original = analyze(director.working_solution()).score;
        assert_eq!(director.get_score(), original);
        let target = if step % 7 == 0 {
            None
        } else {
            Some(((seed >> 1) & 1) as usize)
        };
        let mut applied = None;
        for (phase, value) in [target, previous, target].into_iter().enumerate() {
            let retained = director.do_change(0, i, |p| p.crate_items[i].van_idx = value);
            let current = director.working_solution();
            assert_eq!(
                retained,
                analyze(current).score,
                "step {step} phase {phase}"
            );
            match phase {
                0 => applied = Some(retained),
                1 => assert_eq!(retained, original),
                _ => assert_eq!(Some(retained), applied),
            }
            if let (Some(a), Some(b)) = (
                current.crate_items[0].van_idx,
                current.crate_items[1].van_idx,
            ) {
                seen[2 * a + b] = true;
            }
        }
    }
    assert_eq!(seen, [true; 4]);
}
