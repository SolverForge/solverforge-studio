use super::*;
use rusqlite::Connection;
use serde_json::json;

#[test]
fn a_large_review_replays_without_a_second_report_or_a_second_check() {
    use std::fmt::Write;
    let mut f = fixture("large-review");
    let mut lp = String::from("Minimize\n obj: x\nSubject To\n");
    for i in 1..=3000 {
        writeln!(lp, " row{i}: x <= {i}").unwrap();
    }
    lp.push_str("End\n");
    let opened = f.service.dispatch(&cmd(
        "import",
        "project.open",
        None,
        json!({"path":f.dir.join("src"),"files":{"load.lp":lp}}),
    ));
    f.revision = opened["revision"]["id"].as_str().unwrap().into();
    let db = Connection::open(f.dir.join("service.db")).unwrap();
    let size = || {
        db.query_row(
            "SELECT page_count * page_size FROM pragma_page_count, pragma_page_size",
            [],
            |r| r.get::<_, u64>(0),
        )
        .unwrap()
    };
    let before = size();
    let args = json!({"file":"load.lp","mode":"inspect"});
    let review = |f: &mut Fixture| f.call("inspect", "formulation.review", args.clone());
    let result = review(&mut f);
    assert_eq!(result["ok"], true, "{result}");
    assert!(result.to_string().len() > 100_000);
    assert!(size() < before + 100_000);
    assert_eq!(review(&mut f), result);
    f.service = Service::open(&f.dir).unwrap();
    assert_eq!(review(&mut f), result);
    let current =
        |f: &mut Fixture| f.call("current", "formulation.current", json!({"file":"load.lp"}));
    assert_eq!(current(&mut f)["artifact"], result["artifact"]);
    db.execute("UPDATE formulation_inspections SET build='another'", [])
        .unwrap();
    assert_eq!(current(&mut f)["restored"], false);
    assert_eq!(
        code(&f.call(
            "inspect",
            "formulation.review",
            json!({"file":"load.lp","mode":"original"})
        )),
        "conflict"
    );
    let check = |f: &mut Fixture| {
        f.call(
            "check",
            "formulation.review",
            json!({"file":"load.lp","mode":"check","values":[0]}),
        )
    };
    let before = size();
    let checked = check(&mut f);
    assert_eq!(checked["ok"], true, "{checked}");
    assert!(checked.to_string().len() > 100_000);
    assert!(size() < before + 100_000);
    f.service = Service::open(&f.dir).unwrap();
    assert_eq!(check(&mut f), checked);
    let another = f.call("later-inspection", "formulation.review", args.clone());
    assert_eq!(another["ok"], true);
    assert_eq!(current(&mut f)["artifact"], checked["artifact"]);
    let file = f
        .dir
        .join("artifacts")
        .join(result["artifact"].as_str().unwrap());
    std::fs::write(&file, b"{}").unwrap();
    assert_eq!(code(&review(&mut f)), "invalid_artifact");
    std::fs::remove_file(&file).unwrap();
    assert_eq!(code(&review(&mut f)), "invalid_artifact");
    assert!(!file.exists());
}

#[test]
fn schema_49_only_compacts_reports_that_replay_exactly() {
    use studio_service::{artifact::ArtifactStore, store};
    let dir = std::env::temp_dir().join(studio_project::RequestId::generate().as_str());
    let artifacts = ArtifactStore::open(dir.join("artifacts")).unwrap();
    let path = dir.join("service.db");
    let db = Connection::open(&path).unwrap();
    db.execute_batch("CREATE TABLE meta(key TEXT PRIMARY KEY,value TEXT NOT NULL); INSERT INTO meta VALUES('schema_version','49');").unwrap();
    for sql in &store::migrations()[..49] {
        db.execute_batch(sql).unwrap();
    }
    let mut data = json!({"report":{"rows":"x".repeat(1_200_000)}});
    let digest = artifacts.put(&serde_json::to_vec(&data).unwrap()).unwrap();
    data["artifact"] = json!(digest);
    data["ok"] = json!(true);
    for i in 0..11 {
        data["review"] = json!(i.to_string());
        db.execute(
            "INSERT INTO receipts VALUES('p','ui',?1,'hash',?2,'t')",
            rusqlite::params![i.to_string(), data.to_string()],
        )
        .unwrap();
    }
    data["unexpected"] = json!(true);
    let unchanged = data.to_string();
    db.execute(
        "INSERT INTO receipts VALUES('p','ui','other','hash',?1,'t')",
        [&unchanged],
    )
    .unwrap();
    drop(db);
    let before = path.metadata().unwrap().len();
    for _ in 0..2 {
        let start = std::time::Instant::now();
        let service = Service::open(&dir).unwrap();
        eprintln!("service ready in {:?}", start.elapsed());
        let db = Connection::open(&path).unwrap();
        while db
            .query_row(
                "SELECT count(*) FROM meta WHERE key='receipt_upgrade'",
                [],
                |r| r.get::<_, u64>(0),
            )
            .unwrap()
            > 0
        {
            assert!(start.elapsed().as_secs() < 60);
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        drop(service);
        assert_eq!(
            db.query_row("SELECT sum(report_ref) FROM receipts", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            11
        );
        assert_eq!(
            db.query_row("SELECT response FROM receipts WHERE key='other'", [], |r| r
                .get::<_, String>(0))
                .unwrap(),
            unchanged
        );
        assert_eq!(db.query_row("SELECT count(*) FROM receipts WHERE json_extract(response,'$.review')=key AND json_extract(response,'$.artifact')=?1",[&digest],|r|r.get::<_,i64>(0)).unwrap(),11);
    }
    let after = path.metadata().unwrap().len();
    eprintln!("schema 49 upgrade: {before} -> {after} bytes");
    assert!(after < before / 2);
    std::fs::remove_dir_all(dir).unwrap();
}
