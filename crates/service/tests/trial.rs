#![cfg(target_os = "linux")]
#[path = "support/worker.rs"]
mod worker;
use std::{
    fs::File,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use studio_service::trial::TrialBudget;

#[test]
#[ignore = "requires ci/prepare-routing.sh, STUDIO_TEST_CPU, systemd user manager and bwrap"]
fn bounded_generated_worker() {
    let work = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/studio-bc");
    let core = std::env::var("STUDIO_TEST_CPU").unwrap().parse().unwrap();
    let cancel = AtomicBool::new(false);
    let judge = worker::dispatch();
    let case = work.join("../../../solverforge-bench/list-variable/cvrp/data/X/X-n101-k25.vrp");
    let input = work.join(studio_project::RequestId::generate().as_str());
    let prepared = std::process::Command::new(&judge)
        .arg(&case)
        .args(["routes", "input"])
        .stdout(File::create_new(&input).unwrap())
        .status()
        .unwrap();
    assert!(prepared.success());
    let run = |budget: &mut TrialBudget, seconds| {
        budget.run(
            &work.join("model/target/release/route-trial"),
            &work.join("lean.toml"),
            File::open(&input).unwrap(),
            4,
            seconds,
            &cancel,
        )
    };
    let open = |ms, bytes| {
        TrialBudget::open(
            &input.with_extension(format!("{ms}-{bytes}.db")),
            Duration::from_secs(8),
            Duration::from_secs(2),
            Duration::from_millis(ms),
            512 << 20,
            bytes,
            core,
        )
    };
    let budget = |ms, bytes| open(ms, bytes).unwrap();
    let probe = input.with_extension("affinity");
    assert!(
        std::process::Command::new("rustc")
            .env("UNSELECTED_CASE", case.canonicalize().unwrap())
            .args(["--edition=2024", "tests/fixtures/affinity.rs", "-o"])
            .arg(&probe)
            .status()
            .unwrap()
            .success()
    );
    let affinity = budget(1500, 8192)
        .run(
            &probe,
            &work.join("lean.toml"),
            File::open(&input).unwrap(),
            4,
            1,
            &cancel,
        )
        .unwrap();
    std::fs::remove_file(probe).unwrap();
    std::fs::remove_file(input.with_extension("1500-8192.db")).unwrap();
    assert_eq!(
        affinity.output,
        Some(
            serde_json::json!({"denied":true,"parallelism":1,"bounded":true,"single":true,"scoped":true})
        )
    );
    let mut pending = budget(1500, 4096);
    let path = input.with_extension("1500-4096.db");
    let lock = rusqlite::Connection::open(&path).unwrap();
    lock.execute_batch("BEGIN IMMEDIATE").unwrap();
    let row = std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_millis(100));
            cancel.store(true, Ordering::Release);
        });
        let release = scope.spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            lock.execute_batch("ROLLBACK").unwrap();
        });
        let result = run(&mut pending, 1);
        release.join().unwrap();
        result.unwrap()
    });
    assert_eq!(row.state, "cancelled");
    assert_eq!(row.cpu_us, Some(0));
    assert_eq!(row.exit, None);
    cancel.store(false, Ordering::Release);
    drop(pending);
    let mut reopened = budget(1500, 4096);
    assert!(run(&mut reopened, 1).is_err());
    assert_eq!(reopened.receipts().unwrap().len(), 1);
    drop(reopened);
    std::fs::remove_file(path).unwrap();
    let mut batch = budget(1800, 1 << 20);
    assert!(open(1800, 1 << 20).is_err());
    let first = run(&mut batch, 1).unwrap();
    println!("{}", serde_json::to_string(&first).unwrap());
    assert_eq!(first.state, "unjudged");
    assert!(first.cpu_us.unwrap() > 200_000);
    let result = work.join(format!(
        "{}.json",
        studio_project::RequestId::generate().as_str()
    ));
    std::fs::write(&result, serde_json::to_vec(&first.output).unwrap()).unwrap();
    let checked = std::process::Command::new(&judge)
        .arg(&case)
        .args(["routes", "check"])
        .arg(&result)
        .output()
        .unwrap();
    std::fs::remove_file(result).unwrap();
    assert!(
        checked.status.success(),
        "{}",
        String::from_utf8_lossy(&checked.stderr)
    );
    assert!(run(&mut batch, 1).is_err());
    let receipts = batch.receipts().unwrap();
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0]["output"], first.output.unwrap());
    drop(batch);
    let mut resumed = budget(1800, 1 << 20);
    assert_eq!(resumed.receipts().unwrap(), receipts);
    assert!(run(&mut resumed, 1).is_err());
    drop(resumed);
    std::fs::remove_file(input.with_extension("1800-1048576.db")).unwrap();
    for (mut limits, expected) in [
        (budget(300, 1 << 20), "timeout"),
        (budget(1800, 32), "output_limit"),
        (budget(1800, 1 << 20), "cancelled"),
    ] {
        let row = std::thread::scope(|scope| {
            if expected == "cancelled" {
                scope.spawn(|| {
                    std::thread::sleep(Duration::from_millis(250));
                    cancel.store(true, Ordering::Release);
                });
            }
            run(&mut limits, if expected == "output_limit" { 1 } else { 10 }).unwrap()
        });
        println!("{}", serde_json::to_string(&row).unwrap());
        assert_eq!(row.state, expected);
        assert!(row.output.is_none());
        assert!(row.cpu_us.unwrap() > 0);
        if expected == "cancelled" {
            assert!(row.elapsed_us < 1_800_000);
        }
    }
    for key in ["300-1048576.db", "1800-32.db", "1800-1048576.db"] {
        std::fs::remove_file(input.with_extension(key)).unwrap();
    }
    std::fs::remove_file(input).unwrap();
}
