use rusqlite::Connection;
use serde_json::{Value, json};
use studio_service::{artifact::ArtifactStore, store::migrations};

#[test]
fn migration_drops_study_tables_after_export() {
    let dir = std::env::temp_dir().join(studio_project::RequestId::generate().as_str());
    let db = dir.join("service.db");
    let artifacts = ArtifactStore::open(dir.join("artifacts")).unwrap();
    let conn = Connection::open(&db).unwrap();
    conn.execute_batch(
        "CREATE TABLE meta(key TEXT PRIMARY KEY,value TEXT NOT NULL);
        INSERT INTO meta VALUES('schema_version','38');",
    )
    .unwrap();
    for sql in &migrations()[..38] {
        conn.execute_batch(sql).unwrap();
    }
    let matrix = json!({"schema":"studio-study/1","matrix":[{"seed":17}]});
    let key = artifacts
        .put(&serde_json::to_vec(&matrix).unwrap())
        .unwrap();
    let receipt = json!({"state":"frozen","artifact":key}).to_string();
    conn.execute(
        "INSERT INTO receipts VALUES('p','ui','key','hash',?1,'t')",
        [receipt],
    )
    .unwrap();
    let folder = dir.join("investigations");
    std::fs::create_dir(&folder).unwrap();
    let journal = folder.join(format!("{key}.db"));
    let side = Connection::open(&journal).unwrap();
    side.execute_batch(
        "CREATE TABLE study(id INTEGER PRIMARY KEY, review TEXT NOT NULL);
         CREATE TABLE attempts(ordinal INTEGER PRIMARY KEY, receipt TEXT);
         CREATE TABLE verdict(ordinal INTEGER PRIMARY KEY, cost INTEGER);
         CREATE TABLE budget(id INTEGER PRIMARY KEY, limits TEXT);
         INSERT INTO attempts VALUES(1, NULL), (2, '{}');
         INSERT INTO verdict VALUES(2, 0);
         INSERT INTO budget VALUES(1, '{}');",
    )
    .unwrap();
    side.execute("INSERT INTO study VALUES(1, ?1)", [&key])
        .unwrap();
    drop(side);
    let path = dir.join("archive.json");
    let export = || {
        std::process::Command::new(env!("CARGO_BIN_EXE_studio-service"))
            .args(["export-studies", "--data-dir"])
            .arg(&dir)
            .arg("--out")
            .arg(&path)
            .output()
            .unwrap()
    };
    let output = export();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let archived: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(archived["studies"][0]["study"], matrix);
    assert!(!export().status.success());
    let version: String = conn
        .query_row(
            "SELECT value FROM meta WHERE key='schema_version'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(version, "38");
    drop(conn);
    let results = &archived["studies"][0]["results"];
    assert_eq!(results["attempts"].as_array().unwrap().len(), 2);
    assert_eq!(results["verdict"], json!([{"ordinal":2,"cost":0}]));
    let exports = dir.join("exports");
    std::fs::write(&exports, "occupied").unwrap();
    assert!(studio_service::store::open(&db).is_err());
    let side = Connection::open(&journal).unwrap();
    assert!(side.table_exists(None, "study").unwrap());
    drop(side);
    std::fs::remove_file(&exports).unwrap();
    drop(studio_service::store::open(&db).unwrap());
    let mut files = std::fs::read_dir(&exports).unwrap();
    let file = files.next().unwrap().unwrap().path();
    assert!(files.next().is_none());
    drop(files);
    let expected = std::fs::read(&path).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), expected);
    let side = Connection::open(&journal).unwrap();
    for table in ["study", "attempts", "verdict", "budget"] {
        assert!(!side.table_exists(None, table).unwrap());
    }
    drop(side);
    std::fs::remove_file(file).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert!(export().status.success());
    assert_eq!(std::fs::read(path).unwrap(), expected);
    std::fs::remove_dir_all(dir).unwrap();
}
