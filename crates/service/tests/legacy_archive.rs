use rusqlite::Connection;
use serde_json::{Value, json};
use studio_service::{artifact::ArtifactStore, store::migrations};

#[test]
fn export_preserves_frozen_matrix_without_upgrading_or_overwriting() {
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
    std::fs::remove_dir_all(dir).unwrap();
}
