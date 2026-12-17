#![cfg(target_os = "linux")]
#[path = "support/worker.rs"]
mod worker;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf, sync::atomic::AtomicBool};
use studio_project::{ProjectId, RequestId, RevisionId};
use studio_service::dispatch::{Command, Service};

#[test]
#[ignore = "requires ci/prepare-routing.sh, STUDIO_TEST_CPU, systemd user manager and bwrap"]
fn frozen_open_matrix_is_checked_once() {
    exercise(false, false, false);
}

#[test]
#[ignore = "requires ci/prepare-routing.sh, STUDIO_TEST_CPU, systemd user manager and bwrap"]
fn daemon_recovers_frozen_trial_before_first_read() {
    exercise(true, false, false);
}

#[test]
#[ignore = "requires ci/prepare-routing.sh, STUDIO_TEST_CPU, systemd user manager and bwrap"]
fn daemon_runs_and_cancels_frozen_trials() {
    exercise(false, true, false);
}

#[test]
#[ignore = "requires ci/prepare-routing.sh, STUDIO_TEST_CPU, systemd user manager and bwrap"]
fn checked_parents_are_charged_and_reinjected_after_reopen() {
    exercise(false, false, true);
}

fn exercise(interrupt: bool, ipc: bool, hybrid: bool) {
    let work = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/studio-bc");
    let child_root = std::env::var_os("STUDIO_TEST_STUDY_ROOT");
    let root = child_root
        .clone()
        .map(PathBuf::from)
        .unwrap_or_else(|| work.join(RequestId::generate().as_str()));
    let mut service = Service::open(&root).unwrap();
    let core = std::env::var("STUDIO_TEST_CPU").unwrap().parse().unwrap();
    let worker = work.join("model/target/release/route-trial");
    let judge = root.join("dispatch");
    if child_root.is_some() {
        let cmd: Command =
            serde_json::from_slice(&fs::read(root.join("request.json")).unwrap()).unwrap();
        let result = service.run_route_trial(&cmd, &worker, &judge, core, &AtomicBool::new(false));
        panic!("expected interruption: {result:?}");
    }
    if cfg!(debug_assertions) {
        // Debug symbols alone exceed the fixture's disk allowance.
        assert!(
            std::process::Command::new("strip")
                .arg("-o")
                .arg(&judge)
                .arg(worker::dispatch())
                .status()
                .unwrap()
                .success()
        );
    } else {
        fs::copy(worker::dispatch(), &judge).unwrap();
    }
    let hash = |data: &[u8]| format!("{:x}", Sha256::digest(data));
    let binary = hash(&fs::read(&worker).unwrap());
    let config =
        fs::read_to_string(work.join(if hybrid { "lean.toml" } else { "baseline.toml" })).unwrap();
    let pin = hash(format!("{binary}:{}", hash(config.as_bytes())).as_bytes());
    let x = work.join("../../../solverforge-bench/list-variable/cvrp/data/X");
    let hgs = work.join("hgs/hgs");
    let lean = if hybrid {
        include_str!("../../../docs/studio/case/routing/improve.toml").to_owned()
    } else {
        fs::read_to_string(work.join("lean.toml")).unwrap()
    };
    let variant = hash(format!("{binary}:{}", hash(lean.as_bytes())).as_bytes());
    let reserved = fs::read_to_string(x.join("X-n106-k14.vrp")).unwrap();
    let draft = json!({"hypothesis":"Measure removing ruin","family":"X","baseline":"stock","competitor":"HGS","judge":"check","variants":["lean"],
        "versions":{"stock":pin,"HGS":hash(&fs::read(&hgs).unwrap()),"check":hash(&fs::read(&judge).unwrap()),"lean":variant},
        "seeds":[17,29,43,61,83],"training":["train.study.vrp"],"protected":["guard.study.vrp"],"files":["stock.study.toml","lean.study.toml"],
        "holdout":[hash(reserved.as_bytes())],
        "budget":{"wall_ms":90000,"cpu_ms":65000,"trial_ms":1000,"watchdog_ms":2000,"threads":1,"memory_mib":512,"disk_mib":100}});
    let short = lean.replace("late_acceptance_size = 200", "late_acceptance_size = 50");
    let mut files = json!({"stock.study.toml":config,"lean.study.toml":lean,"train.study.vrp":fs::read_to_string(x.join("X-n101-k25.vrp")).unwrap(),"guard.study.vrp":fs::read_to_string(x.join("X-n167-k10.vrp")).unwrap()});
    if hybrid {
        files["short.study.toml"] = json!(short);
    }
    let opened = service.dispatch(&Command {
        v: 1,
        id: "open".into(),
        actor: "ui".into(),
        op: "project.open".into(),
        project: None,
        expected_revision: None,
        args: json!({"path":root.join("routing"),"files":files}),
    });
    let request = |op: &str, args: Value| Command {
        v: 1,
        id: RequestId::generate().0,
        actor: "ui".into(),
        op: op.into(),
        project: Some(ProjectId(opened["project"]["id"].as_str().unwrap().into())),
        expected_revision: Some(RevisionId(
            opened["revision"]["id"].as_str().unwrap().into(),
        )),
        args,
    };
    let mut draft = draft;
    if hybrid {
        draft["hybrid"] = json!(true);
        draft["versions"].as_object_mut().unwrap().remove("HGS");
        draft.as_object_mut().unwrap().remove("competitor");
        draft["seeds"] = json!([1, 2, 3, 4, 5]);
        draft["versions"]["short"] = json!(hash(
            format!("{binary}:{}", hash(short.as_bytes())).as_bytes()
        ));
        draft["variants"] = json!(["lean", "short"]);
        draft["files"]
            .as_array_mut()
            .unwrap()
            .push(json!("short.study.toml"));
        draft["budget"]["wall_ms"] = json!(180000);
        draft["budget"]["cpu_ms"] = json!(120000);
    }
    if interrupt {
        draft["budget"]["trial_ms"] = json!(7_000);
        draft["budget"]["watchdog_ms"] = json!(8_000);
    }
    let preview = service.dispatch(&request("study.preview", json!({"contract":draft})));
    assert_eq!(preview["ok"], true, "{preview}");
    let trial = |ordinal| {
        request(
            "study.trial",
            json!({"review":preview["review"],"ordinal":ordinal}),
        )
    };
    let cancel = AtomicBool::new(false);
    if hybrid {
        assert_eq!(preview["study"]["nominal_ms"], 65000);
        let review = &preview["review"];
        let frozen = service.dispatch(&request(
            "study.freeze",
            json!({"contract":draft,"review":review}),
        ));
        assert_eq!(frozen["ok"], true, "{frozen}");
        for i in 1..=5 {
            let result = service
                .run_route_trial(&trial(i), &worker, &judge, core, &cancel)
                .unwrap();
            assert_eq!(result["valid"], i);
        }
        drop(service);
        let mut service = Service::open(&root).unwrap();
        let result = service
            .run_route_trial(&trial(6), &worker, &judge, core, &cancel)
            .unwrap();
        assert_eq!(result["valid"], 6, "{result}");
        let rows = result["rows"].as_array().unwrap();
        let generation = rows[..5]
            .iter()
            .map(|r| r["branch_us"].as_u64().unwrap())
            .sum::<u64>();
        assert_eq!(rows[5]["generation_us"], generation);
        assert!(rows[5]["phases"]["master"]["elapsed_us"].as_u64().unwrap() > 0);
        assert!(
            rows[5]["branch_us"].as_u64().unwrap()
                > generation + rows[5]["elapsed_us"].as_u64().unwrap()
        );
        let plan = service.dispatch(&request("study.plan", json!({"review":review,"ordinal":6})));
        assert_eq!(plan["master"]["scope"], "restricted_pool");
        assert_eq!(plan["master"]["sources"].as_array().unwrap().len(), 5);
        assert_eq!(plan["master"]["plan"], plan["output"]["initial"]);
        let replay = service.dispatch(&request(
            "study.plan",
            json!({"review":review,"ordinal":1,"target":100000}),
        ));
        let saved = replay["output"]["snapshots"].as_array().unwrap();
        assert!(!saved.is_empty());
        assert_eq!(replay["checked_snapshots"], saved.len());
        assert_eq!(replay["verified"], "final_and_saved_plans");
        assert_eq!(
            replay["checked_target_reported_ms"],
            replay["output"]["trace"][saved[0][0].as_u64().unwrap() as usize][0]
        );
        assert_eq!(
            plan["output"]["trace"][0][2],
            plan["master"]["plan"]["cost"]
        );
        for i in 7..=30 {
            let open = service
                .run_route_trial(&trial(i), &worker, &judge, core, &cancel)
                .unwrap();
            assert_eq!(open["valid"], i);
        }
        let choice = service.dispatch(&request(
            "study.select",
            json!({"review":review,"candidate":"short"}),
        ));
        assert_eq!(choice["trials"], 10, "{choice}");
        drop(service);
        let evaluate = request(
            "study.evaluate",
            json!({"review":review,"selection":choice["artifact"],"ordinal":31}),
        );
        let source = request("study.sources", json!({}));
        run_ipc(&root, &work, &source, &evaluate, Some(&reserved));
        let mut service = Service::open(&root).unwrap();
        assert_eq!(service.dispatch(&source)["frozen"]["reserved"]["valid"], 10);
        let held = service.dispatch(&request(
            "study.plan",
            json!({"review":review,"ordinal":36}),
        ));
        assert_eq!(held["trial"]["arm"], "short");
        assert_eq!(held["master"]["sources"][0]["ordinal"], 31);
        assert_eq!(held["master"]["plan"], held["output"]["initial"]);
        drop(service);
        fs::remove_dir_all(root).unwrap();
        return;
    }
    assert!(
        service
            .run_route_trial(&trial(1), &worker, &judge, core, &cancel)
            .is_err()
    );
    if ipc {
        let mut small = draft.clone();
        small["budget"]["disk_mib"] = json!(1);
        let review =
            service.dispatch(&request("study.preview", json!({"contract":small})))["review"]
                .clone();
        let frozen = service.dispatch(&request(
            "study.freeze",
            json!({"contract":small,"review":review}),
        ));
        assert_eq!(frozen["ok"], true, "{frozen}");
        let cmd = request("study.trial", json!({"review":review,"ordinal":1}));
        let result = service.run_route_trial(&cmd, &worker, &judge, core, &cancel);
        assert!(
            matches!(&result, Err(e) if e.message.contains("disk limit")),
            "{result:?}"
        );
        let state = service.dispatch(&request("study.sources", json!({})));
        assert_eq!(state["frozen"]["coverage"]["attempted"], 0);
        assert!(
            !root
                .join("investigations")
                .join(review.as_str().unwrap())
                .with_extension("work")
                .exists()
        );
    }
    let saved = service.dispatch(&request(
        "study.freeze",
        json!({"contract":draft,"review":preview["review"]}),
    ));
    assert_eq!(saved["artifact"], preview["review"], "{saved}");
    for ordinal in [0, 2, 4, 31] {
        assert!(
            service
                .run_route_trial(&trial(ordinal), &worker, &judge, core, &cancel)
                .is_err()
        );
    }
    assert!(
        service
            .run_route_trial(&trial(1), &judge, &judge, core, &cancel)
            .is_err()
    );
    assert!(
        service
            .run_route_trial(&trial(1), &worker, &worker, core, &cancel)
            .is_err()
    );
    let source = request("study.sources", json!({}));
    let setup = service.dispatch(&source)["frozen"]["coverage"].clone();
    assert!(setup["staging_cpu_us"].as_u64().unwrap() > 0);
    assert_eq!(setup["attempted"], 0);
    assert_eq!(setup["pending_stage"], false);
    if ipc {
        drop(service);
        run_ipc(&root, &work, &source, &trial(1), None);
        fs::remove_dir_all(root).unwrap();
        return;
    }
    if interrupt {
        drop(service);
        recover(&root, &trial(1), &source);
        fs::remove_dir_all(root).unwrap();
        return;
    }
    assert_eq!(
        service.dispatch(&source)["frozen"]["coverage"]["attempted"],
        0
    );
    let coverage = service
        .run_route_trial(&trial(1), &worker, &judge, core, &cancel)
        .unwrap();
    println!("{coverage}");
    assert_eq!(coverage["planned"], 45);
    assert_eq!(coverage["sealed"], 15);
    assert_eq!(coverage["remaining_open"], 29);
    assert_eq!(coverage["valid"], 1);
    assert!(coverage["rows"][0]["cost"].as_i64().unwrap() > 0);
    drop(service);
    let mut reopened = Service::open(&root).unwrap();
    assert!(
        reopened
            .run_route_trial(&trial(1), &worker, &judge, core, &cancel)
            .is_err()
    );
    assert_eq!(reopened.dispatch(&source)["frozen"]["coverage"], coverage);
    assert!(
        reopened
            .run_route_trial(&trial(2), &worker, &judge, core, &cancel)
            .is_err()
    );
    let compare = request(
        "study.compare",
        json!({"review":preview["review"],"candidate":"lean"}),
    );
    let partial = reopened.dispatch(&compare);
    assert_eq!(partial["remaining_open"], 29, "{partial}");
    assert_eq!(partial["comparisons"][0]["planned_pairs"], 5);
    assert!(partial["comparisons"][0]["instances"][0]["pairs"][0]["difference"].is_null());
    let mut last = coverage;
    let mut seen = std::collections::BTreeSet::new();
    for (index, row) in preview["study"]["matrix"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let arm = row["arm"].as_str().unwrap();
        let seed = row["seed"].as_u64().unwrap();
        let split = row["split"].as_str().unwrap();
        assert!(seen.insert((split, seed, arm)));
        assert_eq!(
            arm,
            ["stock", "HGS", "lean"][(index + (index % 15) / 3) % 3]
        );
        if index > 0 {
            let exe = if arm == "HGS" { &hgs } else { &worker };
            last = reopened
                .run_route_trial(&trial(index + 1), exe, &judge, core, &cancel)
                .unwrap();
        }
        let result = &last["rows"][index];
        println!("{split} {seed} {arm} {result}");
        assert_eq!(result["state"], "valid");
        assert!(result["cost"].as_i64().unwrap() > 0);
        assert!(result["cpu_us"].as_u64().unwrap() > 0);
    }
    let db = root
        .join("investigations")
        .join(preview["review"].as_str().unwrap())
        .with_extension("db");
    let used = db.metadata().unwrap().len();
    let reserve = preview["capacity"]["journal_reserve_bytes"]
        .as_u64()
        .unwrap();
    assert!(
        used > 0 && used * 3 <= reserve,
        "journal {used}, reserve {reserve}"
    );
    assert!(!db.with_extension("db-journal").exists());
    assert_eq!(seen.len(), 30);
    assert_eq!(last["valid"], 30);
    assert_eq!(last["remaining_open"], 0);
    assert_eq!(last["sealed"], 15);
    let remaining = &reopened.dispatch(&source)["frozen"]["holdout_budget"];
    let spent: u64 = ["measured_cpu_us", "judge_cpu_us", "staging_cpu_us"]
        .iter()
        .map(|field| last[*field].as_u64().unwrap())
        .sum();
    assert_eq!(remaining["cpu_us"], 65_000_000u64.saturating_sub(spent));
    assert!(remaining["wall_us"].as_u64().unwrap() < 90_000_000);
    assert!(
        remaining["payload_bytes"].as_u64().unwrap()
            < preview["capacity"]["remaining_disk_bytes"]
                .as_u64()
                .unwrap()
    );
    let report = reopened.dispatch(&compare);
    assert_eq!(report["attempted"], 30);
    let protected = &report["comparisons"][2]["instances"][0];
    let worse = protected["candidate_median"].as_f64().unwrap()
        > protected["baseline_median"].as_f64().unwrap();
    assert_eq!(
        report["promotion"],
        if worse { "rejected" } else { "inconclusive" }
    );
    assert_eq!(report["comparisons"].as_array().unwrap().len(), 4);
    for (i, effect) in report["comparisons"].as_array().unwrap().iter().enumerate() {
        assert_eq!(effect["baseline"], ["stock", "HGS"][i % 2]);
        assert_eq!(effect["split"], ["training", "protected"][i / 2]);
        assert_eq!(effect["complete_instances"], 1);
        assert!(effect["instance_bootstrap_95"].is_null());
        let pair = &effect["instances"][0]["pairs"][0];
        let offset = i / 2 * 15;
        assert_eq!(pair["seed"], 17);
        assert_eq!(
            pair["difference"],
            last["rows"][offset + 2]["cost"].as_i64().unwrap()
                - last["rows"][offset + i % 2]["cost"].as_i64().unwrap()
        );
    }
    let select = |name| {
        request(
            "study.select",
            json!({"review":preview["review"],"candidate":name}),
        )
    };
    assert_eq!(reopened.dispatch(&select("stock"))["code"], "invalid_study");
    let selection = reopened.dispatch(&select("lean"));
    assert_eq!(selection["state"], "candidate_frozen", "{selection}");
    assert_eq!(selection["build"], variant);
    assert_eq!(selection["trials"], 15);
    let read = |key: &Value| {
        let bytes = fs::read(root.join("artifacts").join(key.as_str().unwrap())).unwrap();
        assert_eq!(hash(&bytes), *key);
        serde_json::from_slice::<Value>(&bytes).unwrap()
    };
    let plan = read(&selection["artifact"]);
    assert_eq!(read(&plan["evidence"]), last);
    assert_eq!(plan["judge"], draft["versions"]["check"]);
    let matrix = plan["matrix"].as_array().unwrap();
    assert_eq!(matrix.len(), 15);
    for (index, row) in matrix.iter().enumerate() {
        let arm = ["stock", "HGS", "lean"][(index + index / 3) % 3];
        assert_eq!(row["case"], draft["holdout"][0]);
        assert_eq!(row["seed"], draft["seeds"][index / 3]);
        assert_eq!(row["arm"], arm);
        assert_eq!(row["build"], draft["versions"][arm]);
    }
    assert_eq!(reopened.dispatch(&select("lean")), selection);
    assert_eq!(reopened.dispatch(&source)["frozen"]["selection"], selection);
    assert!(
        reopened
            .run_route_trial(&trial(31), &worker, &judge, core, &cancel)
            .is_err()
    );
    drop(reopened);
    let evaluate = request(
        "study.evaluate",
        json!({"review":preview["review"],"selection":selection["artifact"],"ordinal":31}),
    );
    run_ipc(&root, &work, &source, &evaluate, Some(&reserved));
    let mut reopened = Service::open(&root).unwrap();
    let state = reopened.dispatch(&source);
    assert_eq!(state["frozen"]["coverage"], last);
    assert_eq!(state["frozen"]["reserved"]["valid"], 15);
    assert!(
        state["frozen"]["holdout_budget"]["cpu_us"]
            .as_u64()
            .unwrap()
            < remaining["cpu_us"].as_u64().unwrap()
    );
    let report = reopened.dispatch(&compare);
    assert_eq!(report["scope"], "open_and_reserved");
    assert_eq!(report["comparisons"][4]["complete_instances"], 1);
    assert_eq!(report["comparisons"][5]["baseline"], "HGS");
    let winner = &report["observed_frontier"][0];
    let inspect = request(
        "study.plan",
        json!({"review":preview["review"],"ordinal":winner["ordinal"],"target":winner["cost"]}),
    );
    let checked = reopened.dispatch(&inspect);
    assert_eq!(checked["result"]["cost"], winner["cost"]);
    assert!(checked["output"].is_object() || checked["output"].is_string());
    assert_eq!(report["usage"]["valid"], 45);
    let checks = &report["promotion_checks"];
    assert_eq!(
        checks["family_median_percent"],
        report["comparisons"][0]["median_percent"]
    );
    assert_eq!(checks["protected_complete"], true);
    assert_eq!(checks["local_criteria_met"], false);
    assert_eq!(checks["independence_verified"], false);
    assert!(checks["reserved_upper_95_percent"].is_null());
    let export = |digest: &Value| {
        request(
            "study.export",
            json!({"review":preview["review"],"candidate":"lean","evidence":digest}),
        )
    };
    assert_eq!(reopened.dispatch(&export(&json!("stale")))["ok"], false);
    let saved = reopened.dispatch(&export(&report["evidence"]));
    assert_eq!(saved["state"], "report_exported", "{saved}");
    let bytes = fs::read(saved["path"].as_str().unwrap()).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), saved["sha256"]);
    assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), report);
    let mut args = json!({"review":preview["review"],"candidate":"lean","claim":"Measured local result","conditions":"X routing, one second","counterevidence":"One reserved case cannot establish a family effect","evidence":"stale"});
    assert_eq!(
        reopened.dispatch(&request("study.save_finding", args.clone()))["ok"],
        false
    );
    args["evidence"] = report["evidence"].clone();
    let save = request("study.save_finding", args.clone());
    let first = reopened.dispatch(&save);
    assert_eq!(first["state"], "finding_saved", "{first}");
    assert_eq!(reopened.dispatch(&save), first);
    assert_eq!(read(&first["report"]), report);
    args["supersedes"] = first["artifact"].clone();
    args["claim"] = json!("Public rehearsal only");
    let next = reopened.dispatch(&request("study.save_finding", args.clone()));
    assert_eq!(next["supersedes"], first["artifact"]);
    assert_eq!(
        reopened.dispatch(&request("study.save_finding", args))["ok"],
        false
    );
    drop(reopened);
    let mut reopened = Service::open(&root).unwrap();
    assert_eq!(
        reopened.dispatch(&request("study.findings", json!({})))["findings"],
        json!([next, first])
    );
    // Expiry after selection must not change its evidence or renew the clock.
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute("UPDATE budget SET deadline=0", [])
        .unwrap();
    let expired = reopened.dispatch(&source);
    assert_eq!(expired["frozen"]["holdout_budget"]["wall_us"], 0);
    assert_eq!(expired["frozen"]["holdout_budget"]["exhausted"], "wall");
    assert_eq!(expired["frozen"]["selection"], selection);
    let exposed = reopened.dispatch(&request("artifact.put", json!({"bytes":reserved})));
    assert_eq!(exposed["sha256"], draft["holdout"][0]);
    assert_eq!(reopened.dispatch(&compare)["holdout_exposed"], true);
    assert_eq!(reopened.dispatch(&select("lean"))["code"], "invalid_study");
    drop(reopened);
    assert_eq!(
        Service::open(&root).unwrap().dispatch(&source)["frozen"]["selection"],
        selection
    );
    assert_eq!(
        Service::open(&root).unwrap().dispatch(&source)["frozen"]["coverage"],
        last
    );
    fs::remove_dir_all(root).unwrap();
}

fn recover(root: &std::path::Path, trial: &Command, source: &Command) {
    use std::{
        process::Command as Process,
        time::{Duration, Instant},
    };
    use studio_service::{client, ipc, server};
    fs::write(
        root.join("request.json"),
        serde_json::to_vec(trial).unwrap(),
    )
    .unwrap();
    let path = root
        .join("investigations")
        .join(format!("{}.db", trial.args["review"].as_str().unwrap()));
    let mut child = Process::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "daemon_recovers_frozen_trial_before_first_read",
        ])
        .env("STUDIO_TEST_STUDY_ROOT", root)
        .spawn()
        .unwrap();
    let active = |unit: &str| {
        Process::new("/usr/bin/systemctl")
            .args(["--user", "is-active", "--quiet", unit])
            .status()
            .unwrap()
            .success()
    };
    let start = Instant::now();
    let unit = loop {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(25));
        if let Ok(db) =
            rusqlite::Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            && let Ok(unit) =
                db.query_row("SELECT unit FROM attempts WHERE receipt IS NULL", [], |r| {
                    r.get::<_, String>(0)
                })
            && active(&unit)
        {
            break unit;
        }
    };
    std::thread::sleep(Duration::from_millis(220));
    let live = Service::open(root).unwrap().dispatch(source);
    assert_eq!(live["frozen"]["coverage"]["rows"][0]["state"], "reserved");
    assert!(active(&unit));
    assert!(path.with_extension("work").join("worker").is_file());
    child.kill().unwrap();
    assert!(!child.wait().unwrap().success());
    assert!(active(&unit));
    assert!(path.with_extension("work").join("worker").is_file());
    let socket = ipc::endpoint(root);
    let read = || {
        let mut daemon = Process::new(env!("CARGO_BIN_EXE_studio-service"))
            .env_clear()
            .env("HOME", std::env::var_os("HOME").unwrap())
            .env("PATH", "/usr/bin:/bin")
            .arg("--data-dir")
            .arg(root)
            .arg("--socket")
            .arg(&socket)
            .spawn()
            .unwrap();
        let started = Instant::now();
        while server::probe(&socket).is_none() {
            assert!(daemon.try_wait().unwrap().is_none());
            assert!(started.elapsed() < Duration::from_secs(3));
            std::thread::sleep(Duration::from_millis(25));
        }
        let reply = client::call(&socket, &json!(source)).unwrap();
        client::call(
            &socket,
            &json!({"v":1,"actor":"ui","op":"service.shutdown","id":"stop","args":{}}),
        )
        .unwrap();
        assert!(daemon.wait().unwrap().success());
        assert_eq!(reply["ok"], true, "{reply}");
        reply["frozen"]["coverage"].clone()
    };
    let coverage = read();
    println!("{coverage}");
    if active(&unit) {
        Process::new("/usr/bin/systemctl")
            .args(["--user", "stop", &unit])
            .status()
            .unwrap();
        panic!("orphan still running after daemon restart");
    }
    assert_eq!(coverage["attempted"], 1);
    assert_eq!(coverage["rows"][0]["state"], "interrupted");
    assert!(coverage["measured_cpu_us"].as_u64().unwrap() > 0);
    assert_eq!(coverage["valid"], 0);
    assert!(!path.with_extension("work").exists());
    assert_eq!(read(), coverage);
}

fn run_ipc(
    root: &std::path::Path,
    work: &std::path::Path,
    source: &Command,
    trial: &Command,
    evaluation: Option<&str>,
) {
    use std::time::{Duration, Instant};
    use studio_service::{client, ipc, server};
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    fs::copy(
        env!("CARGO_BIN_EXE_studio-service"),
        bin.join("studio-service"),
    )
    .unwrap();
    fs::copy(root.join("dispatch"), bin.join("studio-dispatch")).unwrap();
    for (from, to) in [
        ("model/target/release/route-trial", "route-trial"),
        ("hgs/hgs", "hgs"),
        ("../highs/lib/libhighs.so.1", "libhighs.so.1"),
    ] {
        fs::copy(work.join(from), bin.join(to)).unwrap();
    }
    let socket = ipc::endpoint(root);
    let mut daemon = std::process::Command::new("/usr/bin/taskset")
        .arg("--cpu-list")
        .arg(std::env::var("STUDIO_TEST_CPU").unwrap())
        .arg(bin.join("studio-service"))
        .env_clear()
        .env("HOME", root)
        .env("PATH", "/usr/bin:/bin")
        .arg("--data-dir")
        .arg(root)
        .arg("--socket")
        .arg(&socket)
        .spawn()
        .unwrap();
    let call = |v: &Value| client::call(&socket, v).unwrap();
    let result = std::panic::catch_unwind(|| {
        let started = Instant::now();
        while server::probe(&socket).is_none() {
            assert!(started.elapsed() < Duration::from_secs(4));
            std::thread::sleep(Duration::from_millis(25));
        }
        let mut start = json!(trial);
        if let Some(data) = evaluation {
            let folder = root.join("reserved");
            fs::create_dir(&folder).unwrap();
            let file = folder.join(format!("{:x}.vrp", Sha256::digest(data.as_bytes())));
            let mut wrong = start.clone();
            wrong["args"]["selection"] = json!("stale");
            wrong["id"] = json!(RequestId::generate().0);
            assert_eq!(call(&wrong)["code"], "invalid_study");
            for (bytes, expected) in [("wrong bytes", "failed"), (data, "complete")] {
                fs::write(&file, bytes).unwrap();
                start["id"] = json!(RequestId::generate().0);
                let ack = call(&start);
                assert_eq!(ack["state"], "accepted", "{ack}");
                let deadline = Instant::now() + Duration::from_secs(40);
                loop {
                    std::thread::sleep(Duration::from_millis(100));
                    let reply = call(&json!(source));
                    let frozen = &reply["frozen"];
                    if frozen["execution"]["state"] != "running" {
                        assert_eq!(
                            frozen["execution"]["state"], expected,
                            "{}",
                            frozen["execution"]
                        );
                        assert_eq!(
                            frozen["reserved"]["attempted"],
                            if expected == "failed" {
                                json!(0)
                            } else {
                                frozen["study"]["sealed_trials"].clone()
                            }
                        );
                        assert_eq!(call(&start), ack);
                        break;
                    }
                    assert!(Instant::now() < deadline);
                }
            }
            start["id"] = json!(RequestId::generate().0);
            assert_eq!(call(&start)["ok"], false);
            return call(&json!(source))["frozen"]["coverage"].clone();
        }
        start["args"]["worker"] = json!("/bin/true");
        assert_eq!(call(&start)["code"], "invalid_study");
        start = json!(trial);
        for n in [1, 2] {
            if n == 2 {
                start["op"] = json!("study.run");
            }
            start["id"] = json!(RequestId::generate().0);
            start["args"]["ordinal"] = json!(n);
            let ack = call(&start);
            assert_eq!(ack["state"], "accepted", "{ack}");
            assert_eq!(call(&start), ack);
            let mut other = start.clone();
            other["id"] = json!(RequestId::generate().0);
            assert_eq!(call(&other)["code"], "busy");
            let now = Instant::now();
            let mut stopped = false;
            loop {
                std::thread::sleep(Duration::from_millis(45));
                let reply = call(&json!(source));
                assert_eq!(reply["ok"], true, "{reply}");
                let frozen = &reply["frozen"];
                let rows = &frozen["coverage"]["rows"];
                let row = &rows[if n == 1 { 0 } else { 2 }];
                if frozen["execution"]["state"] != "running" {
                    println!("IPC {row} {}", frozen["execution"]);
                    assert_eq!(row["state"], if n == 2 { "cancelled" } else { "valid" });
                    assert!(row["cpu_us"].as_u64().unwrap() > 0);
                    break;
                }
                if n == 2 && !stopped && row["state"] == "reserved" {
                    assert_eq!(frozen["execution"]["batch"], true);
                    assert_eq!(rows[1]["state"], "valid");
                    println!("IPC HGS {}", rows[1]);
                    std::thread::sleep(Duration::from_millis(220));
                    other["op"] = json!("study.cancel");
                    other["args"]["ordinal"] = json!(1);
                    assert_eq!(call(&other)["ok"], false);
                    other["args"]["ordinal"] = json!(2);
                    let ack = call(&other);
                    assert_eq!(ack["state"], "cancellation_requested");
                    assert_eq!(call(&other), ack);
                    stopped = true;
                }
                assert!(now.elapsed() < Duration::from_secs(5));
            }
            assert_eq!(call(&start), ack);
        }
        start["id"] = json!(RequestId::generate().0);
        start["args"]["ordinal"] = json!(4);
        assert_eq!(call(&start)["ok"], false);
        let coverage = call(&json!(source))["frozen"]["coverage"].clone();
        assert_eq!(coverage["attempted"], 3);
        assert_eq!(coverage["closed"], true);
        assert_eq!(coverage["valid"], 2);
        assert_eq!(coverage["sealed"], 15);

        // An exact watchdog leaves no CPU for verifying binaries. Charge the
        // setup without consuming a seed, and refuse a retry without restaging.
        for cpu_ms in [2000, 2100] {
            let mut contract = call(&json!(source))["frozen"]["study"]["contract"].clone();
            contract["budget"]["cpu_ms"] = json!(cpu_ms);
            let mut next = json!(source);
            next["op"] = json!("study.preview");
            next["args"] = json!({"contract":contract});
            let preview = call(&next);
            assert_eq!(preview["ok"], true, "{preview}");
            next["op"] = json!("study.freeze");
            next["id"] = json!(RequestId::generate().0);
            next["args"]["review"] = preview["review"].clone();
            assert_eq!(call(&next)["ok"], true);
            start["id"] = json!(RequestId::generate().0);
            start["args"] = json!({"review":preview["review"],"ordinal":1});
            let reply = call(&start);
            if cpu_ms == 2000 {
                assert_eq!(reply["ok"], false, "{reply}");
                let closed = call(&json!(source))["frozen"]["coverage"].clone();
                assert_eq!(closed["exhausted"], "cpu", "{closed}");
                assert_eq!(closed["attempted"], 0);
                assert!(closed["staging_cpu_us"].as_u64().unwrap() > 0);
                start["id"] = json!(RequestId::generate().0);
                assert_eq!(call(&start)["ok"], false);
                assert_eq!(call(&json!(source))["frozen"]["coverage"], closed);
            } else {
                assert_eq!(reply["state"], "accepted", "{reply}");
            }
        }
        let now = Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(45));
            let reply = call(&json!(source));
            let frozen = &reply["frozen"];
            if frozen["execution"]["state"] != "running" {
                let partial = &frozen["coverage"];
                assert_eq!(partial["valid"], 1, "{partial}");
                assert!(partial["staging_cpu_us"].as_u64().unwrap() > 0);
                assert!(partial["judge_cpu_us"].as_u64().unwrap() > 0);
                assert_eq!(partial["pending_check"], false);
                println!("Partial: {partial}");
                assert_eq!(partial["remaining_open"], 29);
                assert_eq!(partial["sealed"], 15);
                assert_eq!(
                    frozen["execution"]["state"], "budget_exhausted",
                    "{}",
                    frozen["execution"]
                );
                assert_eq!(partial["closed"], true);
                assert_eq!(partial["exhausted"], "cpu");
                start["id"] = json!(RequestId::generate().0);
                start["args"]["ordinal"] = json!(2);
                assert_eq!(call(&start)["ok"], false);
                break partial.clone();
            }
            assert!(now.elapsed() < Duration::from_secs(5));
        }
    });
    if result.is_err() {
        let _ = daemon.kill();
    } else {
        call(&json!({"v":1,"actor":"ui","op":"service.shutdown","id":"stop","args":{}}));
    }
    let status = daemon.wait().unwrap();
    let coverage = result.unwrap();
    assert!(status.success());
    assert_eq!(
        Service::open(root).unwrap().dispatch(source)["frozen"]["coverage"],
        coverage
    );
}
