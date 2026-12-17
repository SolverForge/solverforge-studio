#![cfg(target_os = "linux")]
#[path = "support/worker.rs"]
mod worker;
use std::{
    fs::File,
    path::PathBuf,
    process::Command,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};
use studio_service::trial::TrialBudget;

#[test]
#[ignore = "requires ci/prepare-routing.sh, STUDIO_TEST_CPU, systemd user manager and bwrap"]
fn recover_active_worker() {
    let work = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/studio-bc");
    let core = std::env::var("STUDIO_TEST_CPU").unwrap().parse().unwrap();
    let child_root = std::env::var_os("STUDIO_TRIAL_CHILD_ROOT");
    let root = child_root
        .clone()
        .map(PathBuf::from)
        .unwrap_or_else(|| work.join(studio_project::RequestId::generate().as_str()));
    let path = root.join("trial.db");
    let input = root.join("input");
    let open = |seconds| {
        TrialBudget::open(
            &path,
            Duration::from_secs(30),
            Duration::from_secs(seconds),
            Duration::from_secs(8),
            512 << 20,
            1 << 20,
            core,
        )
    };
    let launch = |budget: &mut TrialBudget| {
        budget.run(
            &work.join("model/target/release/route-trial"),
            &work.join("lean.toml"),
            File::open(&input).unwrap(),
            17,
            7,
            &AtomicBool::new(false),
        )
    };
    if child_root.is_some() {
        let mut budget = open(20).unwrap();
        let result = launch(&mut budget).unwrap();
        panic!("expected forced interruption, got {}", result.state);
    }
    std::fs::create_dir(&root).unwrap();
    assert!(
        Command::new(worker::dispatch())
            .arg(work.join("../../../solverforge-bench/list-variable/cvrp/data/X/X-n101-k25.vrp"))
            .args(["routes", "input"])
            .stdout(File::create_new(&input).unwrap())
            .status()
            .unwrap()
            .success()
    );
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "recover_active_worker"])
        .env("STUDIO_TRIAL_CHILD_ROOT", &root)
        .spawn()
        .unwrap();
    let start = Instant::now();
    let unit = loop {
        assert!(start.elapsed() < Duration::from_secs(4));
        std::thread::sleep(Duration::from_millis(25));
        if let Ok(db) =
            rusqlite::Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            && let Ok(unit) =
                db.query_row("SELECT unit FROM attempts WHERE receipt IS NULL", [], |r| {
                    r.get::<_, String>(0)
                })
            && Command::new("/usr/bin/systemctl")
                .args(["--user", "is-active", "--quiet", &unit])
                .status()
                .unwrap()
                .success()
        {
            break unit;
        }
    };
    std::thread::sleep(Duration::from_millis(250));
    child.kill().unwrap();
    assert!(!child.wait().unwrap().success());
    assert!(
        Command::new("/usr/bin/systemctl")
            .args(["--user", "is-active", "--quiet", &unit])
            .status()
            .unwrap()
            .success()
    );
    let mut recovered = open(20).unwrap();
    let rows = recovered.receipts().unwrap();
    println!("{}", serde_json::json!(rows));
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["state"], "interrupted");
    assert_eq!(rows[0]["unit"], unit);
    assert!(rows[0]["cpu_us"].as_u64().unwrap() > 0);
    assert!(launch(&mut recovered).is_err());
    drop(recovered);
    assert!(open(21).is_err());
    assert_eq!(open(20).unwrap().receipts().unwrap(), rows);
    let state = Command::new("/usr/bin/systemctl")
        .args(["--user", "show", &unit, "-p", "ActiveState", "--value"])
        .output()
        .unwrap();
    assert!(state.status.success());
    assert_eq!(state.stdout, b"inactive\n");
    std::fs::remove_dir_all(root).unwrap();
}
