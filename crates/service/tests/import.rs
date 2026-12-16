//! S05 acceptance for importing previous Workbench work (PLAN §5.7):
//! every historical plugin schema, the WAL a live plugin has not
//! checkpointed, repeated imports, dangling references, jobs the plugin is
//! still running, and a source that is never written.

use rusqlite::Connection;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use studio_service::dispatch::{Command, Service};

const TESTKIT: &str = if cfg!(windows) {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../target/workbench/workbench-testkit.exe"
    )
} else {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../target/workbench/workbench-testkit"
    )
};
const V0_1_0: &str = include_str!("fixtures/workbench-store/v0.1.0.sql");
const CURRENT: &str = include_str!("fixtures/workbench-store/current.sql");

static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Bench {
    _guard: std::sync::MutexGuard<'static, ()>,
    dir: PathBuf,
    service: Service,
    n: u64,
}

impl Drop for Bench {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
        std::fs::remove_dir_all(self.dir.with_extension("plugin")).ok();
    }
}

fn bench(name: &str) -> Bench {
    let guard = ENV_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    // SAFETY: the lock keeps tests from racing on the variable.
    unsafe { std::env::set_var("STUDIO_WORKBENCH_ENGINE", TESTKIT) };
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("studio-import-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::remove_dir_all(dir.with_extension("plugin")).ok();
    let service = Service::open(&dir).unwrap();
    Bench {
        _guard: guard,
        dir,
        service,
        n: 0,
    }
}

impl Bench {
    fn send(&mut self, op: &str, args: Value) -> Value {
        self.n += 1;
        self.service.dispatch(&Command {
            v: 1,
            id: format!("c{}", self.n),
            project: None,
            expected_revision: None,
            op: op.into(),
            args,
            actor: "ui".into(),
        })
    }

    fn call(&mut self, op: &str, args: Value) -> Value {
        let out = self.send(op, args);
        assert_eq!(out["ok"], true, "{op} -> {out}");
        out
    }

    /// A plugin database beside the service's, made with `schema`.
    fn plugin(&self, name: &str, schema: &str) -> (PathBuf, Connection) {
        let dir = self.dir.with_extension("plugin");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{name}.db"));
        let db = Connection::open(&path).unwrap();
        // The plugin's connections enforce foreign keys; its files still hold
        // references a deleted record left behind, which the seeds recreate.
        db.pragma_update(None, "foreign_keys", false).unwrap();
        db.execute_batch(schema).unwrap();
        (path, db)
    }

    fn preview(&mut self, path: &Path) -> Value {
        self.call(
            "workbench.import_preview",
            json!({"path": path.to_str().unwrap()}),
        )["preview"]
            .clone()
    }

    fn import(&mut self, path: &Path) -> Value {
        self.call("workbench.import", json!({"path": path.to_str().unwrap()}))
    }

    fn datasets(&mut self) -> Vec<Value> {
        self.call("workbench.datasets", json!({"model": "toy"}))["datasets"]
            .as_array()
            .cloned()
            .unwrap()
    }
}

/// A toy plan the testkit reads: two nurses, two shifts.
fn plan() -> String {
    json!({"nurses": [{"id": 0, "name": "ada"}, {"id": 1, "name": "bo"}],
           "shifts": [{"id": 0, "day": 0, "nurse_idx": null}, {"id": 1, "day": 1, "nurse_idx": 1}]})
    .to_string()
}

fn seed_current(db: &Connection) {
    let manifest = json!({"model": "toy", "name": "Toy roster"}).to_string();
    // A custom model whose demos the plugin never made: Studio cannot make
    // them without the engine, and must list the model all the same.
    let crew =
        json!({"model": "crew", "name": "Crew", "demos": ["SMALL"], "constraints": []}).to_string();
    db.execute_batch(&format!(
        "INSERT INTO models VALUES ('toy', 'stock', 'Toy roster', '{manifest}', NULL, NULL, '0.3.0', '2026-11-01T08:00:00+00:00');
         INSERT INTO models VALUES ('crew', 'custom', 'Crew', '{crew}', '/gone/engine', '/gone/crew', 'abc', '2026-11-01T08:00:00+00:00');
         INSERT INTO profiles VALUES ('toy-standard', 'toy', 'Standard', '', '{{}}', '{{}}', '{{\"seconds\":60}}', 0, 1, 1, '2026-11-01T08:00:00+00:00');
         INSERT INTO profiles VALUES ('p1', 'toy', 'Lenient', 'zero coverage', '{{\"Unassigned shift\":0}}', '{{}}', '{{}}', 0, 0, 3, '2026-11-02T08:00:00+00:00');"
    ))
    .unwrap();
    let mut add = db
        .prepare(
            "INSERT INTO datasets (id, model_id, name, tags, origin, parent_id, plan, config, patch, size, created_at, demo)
             VALUES (?1, 'toy', ?2, '[\"week\"]', ?3, ?4, ?5, '{}', NULL, NULL, ?6, ?7)",
        )
        .unwrap();
    add.execute(rusqlite::params![
        "d1",
        "Week",
        "demo",
        None::<String>,
        plan(),
        "2026-11-03T08:00:00+00:00",
        "WEEK"
    ])
    .unwrap();
    add.execute(rusqlite::params![
        "d2",
        "Week (copy)",
        "copy",
        "d1",
        plan(),
        "2026-11-03T09:00:00+00:00",
        None::<String>
    ])
    .unwrap();
    // A parent deleted in the plugin: the child keeps its plan, not the link.
    add.execute(rusqlite::params![
        "d3",
        "Orphan",
        "patch",
        "gone",
        plan(),
        "2026-11-03T10:00:00+00:00",
        None::<String>
    ])
    .unwrap();
    db.execute_batch(
        "INSERT INTO demo_datasets VALUES ('toy', 'WEEK');
         INSERT INTO runs (id, dataset_id, model_id, kind, profile_id, config, status, score, feasible, plan,
                           label, created_at, finished_at)
           VALUES ('r1', 'd1', 'toy', 'solve', 'p1', '{\"engine\":\"/plugin/engine\",\"weights\":{}}', 'completed',
                   '0hard/-1soft', 1, NULL, 'First try', '2026-11-04T08:00:00+00:00', '2026-11-04T08:01:00+00:00');
         INSERT INTO runs (id, dataset_id, model_id, kind, profile_id, status, created_at)
           VALUES ('r2', 'd2', 'toy', 'solve', 'toy-standard', 'solving', '2026-11-04T09:00:00+00:00');
         INSERT INTO run_points VALUES ('r1', 0, '-2hard/0soft'), ('r1', 900, '0hard/-1soft');
         INSERT INTO experiments VALUES ('e1', 'toy', 'Week vs copy', '[\"d1\",\"d2\"]', '[\"p1\"]', 'toy-standard', 2, '{}', '2026-11-05T08:00:00+00:00');
         INSERT INTO builds (id, model_id, name, path, status, phase, created_at)
           VALUES ('b1', 'crew', 'Crew', '/gone/crew', 'done', 'Ready', '2026-11-01T07:00:00+00:00'),
                  ('b2', 'crew', 'Crew', '/gone/crew', 'building', 'Compiling', '2026-11-06T07:00:00+00:00');",
    )
    .unwrap();
}

#[test]
fn a_current_plugin_database_imports_with_ids_lineage_points_and_judging_kept() {
    let mut wb = bench("current");
    let (path, db) = wb.plugin("workbench", CURRENT);
    seed_current(&db);
    drop(db);
    let before = std::fs::read(&path).unwrap();

    let preview = wb.preview(&path);
    assert_eq!(
        preview["counts"],
        json!({"models": 1, "profiles": 1, "datasets": 3, "demos": 1, "experiments": 1,
               "runs": 2, "run_points": 2, "builds": 2})
    );
    assert_eq!(preview["dangling"]["dataset_parents"], 1);
    assert_eq!(preview["running"], json!({"runs": 1, "builds": 1}));
    assert_eq!(preview["custom_models"][0]["id"], "crew");
    assert_eq!(preview["variants"], json!([]));
    let ns = preview["namespace"].as_str().unwrap().to_string();

    let imported = wb.import(&path);
    assert_eq!(imported["unchanged"], false);
    assert_eq!(
        imported["added"],
        json!({"models": 1, "profiles": 1, "datasets": 3, "demos": 1, "experiments": 1,
               "runs": 2, "run_points": 2, "builds": 2})
    );
    let id = |source: &str| format!("imp-{ns}-{source}");
    let history = wb.call("workbench.experiments", json!({}));
    assert_eq!(history["experiments"][0]["id"], id("e1"));
    assert_eq!(
        wb.call("workbench.experiments", json!({"model":"other"}))["experiments"],
        json!([])
    );
    let copy = wb.call(
        "workbench.dataset",
        json!({"dataset": id("d2"), "include_plan": true}),
    )["dataset"]
        .clone();
    assert_eq!(copy["parent_id"], id("d1"));
    assert_eq!(copy["origin"], "copy");
    assert_eq!(copy["created_at"], "1793696400");
    assert_eq!(
        copy["plan"],
        serde_json::from_str::<Value>(&plan()).unwrap()
    );
    assert_eq!(
        wb.call("workbench.dataset", json!({"dataset": id("d3")}))["dataset"]["parent_id"],
        Value::Null
    );

    let run = wb.call("workbench.run", json!({"run": id("r1")}))["run"].clone();
    // A run link written in the plugin names its own id: it opens the
    // imported run.
    assert_eq!(
        wb.call("workbench.run", json!({"run": "r1"}))["run"]["id"],
        id("r1")
    );
    assert_eq!(
        (run["score"].clone(), run["label"].clone()),
        (json!("0hard/-1soft"), json!("First try"))
    );
    assert_eq!(run["config"].get("engine"), None);
    let points: Vec<Value> = run["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["elapsed_ms"].clone())
        .collect();
    assert_eq!(points, [json!(0), json!(900)]);
    let profiles = wb.call("workbench.model", json!({"model": "toy"}))["model"]["profiles"].clone();
    let lenient = profiles
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "Lenient")
        .unwrap()
        .clone();
    assert_eq!(
        (lenient["id"].clone(), lenient["revision"].clone()),
        (json!(id("p1")), json!(3))
    );
    assert_eq!(lenient["weights"], json!({"Unassigned shift": 0}));
    assert_eq!(
        (run["profile"].clone(), run["profile_name"].clone()),
        (json!(id("p1")), json!("Lenient"))
    );

    // Still solving in the plugin: it belongs there.
    let external = wb.call("workbench.run", json!({"run": id("r2")}))["run"].clone();
    assert_eq!(
        (
            external["status"].clone(),
            external["error"]["code"].clone()
        ),
        (json!("failed"), json!("external_run"))
    );
    let builds = wb.call("workbench.model_build", json!({"model": "crew"}))["builds"].clone();
    let statuses: Vec<Value> = builds
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["status"].clone())
        .collect();
    assert_eq!(statuses, [json!("failed"), json!("done")]);

    // The custom model is listed though its engine was not brought over,
    // and solving it asks for a registration.
    let crew = wb.call("workbench.model", json!({"model": "crew"}))["model"].clone();
    assert_eq!(crew["kind"], "custom");
    assert_eq!(crew["changed"], Value::Null);
    let listed: Vec<Value> = wb.call("workbench.models", json!({}))["models"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].clone())
        .collect();
    assert_eq!(listed, [json!("toy"), json!("crew")]);
    let crew_plan = wb.call(
        "workbench.dataset_create",
        json!({"model": "toy", "demo": ""}),
    )["dataset"]
        .clone();
    assert_eq!(crew_plan["model_id"], "toy");

    // The demo deleted or kept in the plugin is not made again here.
    let demos: Vec<Value> = wb
        .datasets()
        .into_iter()
        .filter(|d| d["origin"] == "demo")
        .collect();
    assert_eq!(
        demos.len(),
        2,
        "the imported Week and the one asked for above"
    );

    // The same source again adds nothing; the plugin's file is untouched.
    let again = wb.import(&path);
    assert_eq!(again["unchanged"], true);
    assert_eq!(std::fs::read(&path).unwrap(), before);

    // A second source with the same run id: the old link is ambiguous and
    // refused rather than guessed.
    let other = path.with_file_name("other-workbench.db");
    std::fs::copy(&path, &other).unwrap();
    wb.import(&other);
    let refused = wb.send("workbench.run", json!({"run": "r1"}));
    assert_eq!(refused["code"], "ambiguous_run", "{refused}");
}

#[test]
fn a_v0_1_0_database_imports() {
    let mut wb = bench("v010");
    let (path, db) = wb.plugin("old", V0_1_0);
    db.execute_batch(&format!(
        "INSERT INTO models VALUES ('toy', 'stock', 'Toy roster', '{{}}', NULL, NULL, '0.1.0', '2026-11-01');
         INSERT INTO datasets (id, model_id, name, origin, plan, created_at) VALUES ('d1', 'toy', 'Old', 'demo', '{}', '2026-11-01');
         INSERT INTO runs (id, dataset_id, model_id, kind, status, created_at) VALUES ('r1', 'd1', 'toy', 'solve', 'completed', '2026-11-01');",
        plan()
    ))
    .unwrap();
    drop(db);
    let preview = wb.preview(&path);
    assert_eq!(
        preview["variants"],
        json!([
            "v0.1.0: no experiments",
            "older columns: sizes, run names or demos missing",
            "origin check without fill"
        ])
    );
    let added = wb.import(&path)["added"].clone();
    assert_eq!(
        (added["datasets"].clone(), added["runs"].clone()),
        (json!(1), json!(1))
    );
    let ns = preview["namespace"].as_str().unwrap();
    let old = wb.call(
        "workbench.dataset",
        json!({"dataset": format!("imp-{ns}-d1")}),
    )["dataset"]
        .clone();
    assert_eq!(
        (old["name"].clone(), old["created_at"].clone()),
        (json!("Old"), json!("1793491200"))
    );
    // Counted on first read, as any dataset stored before sizes were kept.
    assert_eq!(old["size"][0]["count"], 2);
}

#[test]
fn a_database_with_fill_but_no_copy_imports_and_can_be_duplicated() {
    let mut wb = bench("fill-only");
    let schema = CURRENT.replace("'fill', 'copy'", "'fill'");
    let (path, db) = wb.plugin("fill-only", &schema);
    db.execute(
        "INSERT INTO datasets (id, model_id, name, origin, plan, created_at) VALUES ('d1', 'toy', 'Filled', 'fill', ?1, '2026-11-01T08:00:00+00:00')",
        [plan()],
    )
    .unwrap();
    drop(db);
    let preview = wb.preview(&path);
    assert_eq!(preview["variants"], json!(["origin check without copy"]));
    wb.import(&path);
    let id = format!("imp-{}-d1", preview["namespace"].as_str().unwrap());
    let copy = wb.call("workbench.dataset_patch", json!({"dataset":id}));
    assert_eq!(copy["dataset"]["origin"], "copy");
    assert_eq!(copy["dataset"]["parent_id"], id);
    let original = wb.call("workbench.dataset", json!({"dataset":id}));
    assert_eq!(original["dataset"]["origin"], "fill");
}

#[test]
fn a_database_an_earlier_rebuild_renamed_imports() {
    let mut wb = bench("renamed");
    let schema = CURRENT.replace("'fill', 'copy'", "'fill'");
    let (path, db) = wb.plugin("renamed", &schema);
    let old: String = db
        .query_row(
            "SELECT sql FROM sqlite_master WHERE name = 'datasets'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    db.execute_batch(&format!(
        "PRAGMA foreign_keys=OFF;BEGIN;{};INSERT INTO datasets_next SELECT * FROM datasets;DROP TABLE datasets;
         ALTER TABLE datasets_next RENAME TO datasets;COMMIT;",
        old.replacen("CREATE TABLE datasets", "CREATE TABLE datasets_next", 1)
    ))
    .unwrap();
    db.execute(
        "INSERT INTO datasets (id, model_id, name, origin, plan, created_at) VALUES ('d1', 'toy', 'Filled', 'fill', ?1, '2026-11-01T08:00:00+00:00')",
        [plan()],
    )
    .unwrap();
    drop(db);
    let preview = wb.preview(&path);
    assert_eq!(
        preview["variants"],
        json!([
            "origin check without copy",
            "datasets table renamed into place by an earlier rebuild"
        ])
    );
    wb.import(&path);
    let ns = preview["namespace"].as_str().unwrap();
    assert_eq!(
        wb.call(
            "workbench.dataset",
            json!({"dataset": format!("imp-{ns}-d1")})
        )["dataset"]["origin"],
        "fill"
    );
}

#[test]
fn a_live_plugin_imports_what_its_wal_holds_and_a_later_import_only_what_is_new() {
    let mut wb = bench("wal");
    let (path, db) = wb.plugin("live", CURRENT);
    db.pragma_update(None, "journal_mode", "WAL").unwrap();
    db.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
    seed_current(&db);
    // The plugin keeps running: its writes sit in the WAL, uncheckpointed.
    assert!(path.with_extension("db-wal").metadata().unwrap().len() > 0);
    let first = wb.import(&path)["added"]["datasets"].clone();
    assert_eq!(first, 3);
    db.execute(
        "INSERT INTO datasets (id, model_id, name, origin, plan, created_at) VALUES ('d4', 'toy', 'Later', 'upload', ?1, '2026-11-07T08:00:00+00:00')",
        [plan()],
    )
    .unwrap();
    let second = wb.import(&path);
    assert_eq!(second["unchanged"], false);
    assert_eq!(second["added"]["datasets"], 1);
    assert_eq!(second["added"]["runs"], 0);
    assert_eq!(
        wb.datasets()
            .iter()
            .filter(|d| d["name"] == "Later")
            .count(),
        1
    );
    // A stale preview is refused rather than importing something else.
    let preview = wb.preview(&path);
    db.execute("UPDATE datasets SET name = 'Renamed' WHERE id = 'd4'", [])
        .unwrap();
    let out = wb.send(
        "workbench.import",
        json!({"path": path.to_str().unwrap(), "expected_digest": preview["digest"]}),
    );
    assert_eq!(out["code"], "stale", "{out}");
}

#[test]
fn a_file_that_is_not_a_workbench_database_is_refused_and_nothing_lands() {
    let mut wb = bench("refused");
    let (path, db) = wb.plugin("other", "CREATE TABLE notes (id TEXT);");
    drop(db);
    let out = wb.send("workbench.import", json!({"path": path.to_str().unwrap()}));
    assert_eq!(out["code"], "invalid_source", "{out}");
    let text = wb.dir.with_extension("plugin").join("plan.json");
    std::fs::write(&text, "{}").unwrap();
    let out = wb.send("workbench.import", json!({"path": text.to_str().unwrap()}));
    assert_eq!(out["code"], "invalid_path", "{out}");
    // A run whose plan cannot be read fails the whole import.
    let (path, db) = wb.plugin("broken", CURRENT);
    seed_current(&db);
    db.execute("UPDATE runs SET plan = '{not json' WHERE id = 'r1'", [])
        .unwrap();
    drop(db);
    let before = wb.datasets().len();
    let out = wb.send("workbench.import", json!({"path": path.to_str().unwrap()}));
    assert_eq!(out["code"], "invalid_source", "{out}");
    assert_eq!(
        wb.datasets().len(),
        before,
        "a failed import leaves nothing behind"
    );
}

/// The plugin database on this machine, when there is one: imported into
/// a scratch service, never written. `make acceptance` runs it.
#[test]
#[ignore = "reads the Workbench plugin database of the machine it runs on"]
fn this_machines_plugin_database_imports() {
    let Some(source) = std::env::var_os("HOME")
        .map(|h| Path::new(&h).join(".hermes/plugin-data/solverforge-workbench/workbench.db"))
        .filter(|p| p.is_file())
    else {
        eprintln!("no plugin database here");
        return;
    };
    let mut wb = bench("machine");
    let modified = source.metadata().unwrap().modified().unwrap();
    let preview = wb.call("workbench.import_preview", json!({}))["preview"].clone();
    eprintln!("{}", serde_json::to_string_pretty(&preview).unwrap());
    let started = std::time::Instant::now();
    let imported = wb.call(
        "workbench.import",
        json!({"expected_digest": preview["digest"]}),
    );
    eprintln!("imported in {:?}: {}", started.elapsed(), imported["added"]);
    for kind in [
        "models",
        "datasets",
        "runs",
        "run_points",
        "builds",
        "experiments",
    ] {
        assert_eq!(imported["added"][kind], preview["counts"][kind], "{kind}");
    }
    assert_eq!(wb.call("workbench.import", json!({}))["unchanged"], true);
    assert_eq!(source.metadata().unwrap().modified().unwrap(), modified);
}
