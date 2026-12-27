//! SQLite store with schema versions, foreign keys and WAL.

use crate::dispatch::ServiceError;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use std::path::Path;

/// Current schema version of the service database.
pub const SCHEMA_VERSION: u32 = 60;

pub fn migrations() -> &'static [&'static str] {
    &[
        // v1: projects, revisions, jobs, events, idempotency receipts, artifacts.
        "CREATE TABLE projects (
             id TEXT PRIMARY KEY,
             name TEXT NOT NULL,
             data_dir TEXT NOT NULL,
             created_at TEXT NOT NULL
         );
         CREATE TABLE revisions (
             id TEXT PRIMARY KEY,
             project_id TEXT NOT NULL REFERENCES projects(id),
             digest TEXT NOT NULL,
             parents TEXT NOT NULL DEFAULT '[]',
             changes TEXT NOT NULL DEFAULT '[]',
             created_at TEXT NOT NULL
         );
         CREATE INDEX revisions_project ON revisions(project_id);
         CREATE TABLE jobs (
             id TEXT PRIMARY KEY,
             project_id TEXT NOT NULL REFERENCES projects(id),
             kind TEXT NOT NULL,
             status TEXT NOT NULL,
             attempt INTEGER NOT NULL DEFAULT 1,
             created_at TEXT NOT NULL,
             updated_at TEXT NOT NULL
         );
         CREATE TABLE events (
             job_id TEXT NOT NULL REFERENCES jobs(id),
             attempt INTEGER NOT NULL,
             sequence INTEGER NOT NULL,
             monotonic_ns INTEGER NOT NULL,
             kind TEXT NOT NULL,
             payload_ref TEXT,
             PRIMARY KEY (job_id, attempt, sequence)
         );
         CREATE TABLE receipts (
             project_id TEXT NOT NULL,
             actor TEXT NOT NULL,
             key TEXT NOT NULL,
             body_hash TEXT NOT NULL,
             response TEXT NOT NULL,
             created_at TEXT NOT NULL,
             PRIMARY KEY (project_id, actor, key)
         );
         CREATE TABLE artifacts (
             sha256 TEXT PRIMARY KEY,
             size INTEGER NOT NULL,
             created_at TEXT NOT NULL
         );",
        // v2: conversations a project holds on Hermes gateways. The request id
        // is reserved before session.create so a lost reply retries the same
        // session; the gateway owns the session itself.
        "CREATE TABLE conversations (
             request_id TEXT PRIMARY KEY,
             project_id TEXT NOT NULL REFERENCES projects(id),
             gateway_profile TEXT NOT NULL,
             session_id TEXT,
             created_at TEXT NOT NULL,
             updated_at TEXT NOT NULL
         );
         CREATE INDEX conversations_project ON conversations(project_id, gateway_profile);",
        "CREATE TABLE investigations (
            revision TEXT PRIMARY KEY REFERENCES revisions(id),
            dossier TEXT NOT NULL REFERENCES artifacts(sha256),
            active_digest TEXT NOT NULL,
            child TEXT REFERENCES artifacts(sha256),
            regression TEXT REFERENCES artifacts(sha256)
         );
         CREATE TABLE proposals (
            id TEXT PRIMARY KEY, revision TEXT NOT NULL REFERENCES investigations(revision),
            actor TEXT NOT NULL, parent TEXT NOT NULL, proposal TEXT NOT NULL REFERENCES artifacts(sha256),
            expires INTEGER NOT NULL, state TEXT NOT NULL CHECK(state IN ('open','discarded','applied'))
         );",
        // v4: Workbench datasets, runs and profiles (S04). Plans live in the
        // artifact store; rows reference their digests.
        "CREATE TABLE wb_datasets (
            id TEXT PRIMARY KEY, model TEXT NOT NULL, name TEXT NOT NULL DEFAULT '',
            tags TEXT NOT NULL DEFAULT '[]', settings TEXT NOT NULL DEFAULT '{}',
            plan_digest TEXT, parent TEXT, demo TEXT, created_at TEXT NOT NULL
         );
         CREATE INDEX wb_datasets_model ON wb_datasets(model);
         CREATE TABLE wb_runs (
            id TEXT PRIMARY KEY, dataset TEXT NOT NULL REFERENCES wb_datasets(id),
            model TEXT NOT NULL, profile TEXT NOT NULL DEFAULT 'Standard',
            weights TEXT NOT NULL DEFAULT '{}',
            status TEXT NOT NULL CHECK(status IN
              ('queued','solving','completed','incomplete','failed','invalid')),
            label TEXT NOT NULL DEFAULT '', plan_digest TEXT, score TEXT, feasible INTEGER,
            telemetry TEXT, analysis TEXT, kpis TEXT, issues TEXT,
            created_at TEXT NOT NULL, finished_at TEXT
         );
         CREATE INDEX wb_runs_model ON wb_runs(model);
         CREATE INDEX wb_runs_dataset ON wb_runs(dataset);
         CREATE INDEX wb_runs_status ON wb_runs(status);
         CREATE TABLE wb_run_points (
            run TEXT NOT NULL REFERENCES wb_runs(id), seq INTEGER NOT NULL,
            best_score TEXT, current_score TEXT, telemetry TEXT, created_at TEXT NOT NULL,
            PRIMARY KEY (run, seq)
         );
         CREATE TABLE wb_profiles (
            model TEXT NOT NULL, name TEXT NOT NULL, settings TEXT NOT NULL DEFAULT '{}',
            readonly INTEGER NOT NULL DEFAULT 0, revision INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL, PRIMARY KEY (model, name)
         );",
        // v5: run kind, queue priority,
        // effective settings and one-off overrides, starting score, failure
        // reason apart from the dataset's issues, and score history keyed by
        // elapsed time (a new point at an unchanged score still advances it).
        "ALTER TABLE wb_runs RENAME COLUMN weights TO config;
         ALTER TABLE wb_runs ADD COLUMN kind TEXT NOT NULL DEFAULT 'solve'
           CHECK(kind IN ('solve','evaluate'));
         ALTER TABLE wb_runs ADD COLUMN priority INTEGER NOT NULL DEFAULT 5;
         ALTER TABLE wb_runs ADD COLUMN overrides TEXT NOT NULL DEFAULT '{}';
         ALTER TABLE wb_runs ADD COLUMN initial_score TEXT;
         ALTER TABLE wb_runs ADD COLUMN error TEXT;
         ALTER TABLE wb_runs ADD COLUMN started_at TEXT;
         UPDATE wb_runs SET config = json_object('weights', json(config));
         DROP TABLE wb_run_points;
         CREATE TABLE wb_run_points (
            run TEXT NOT NULL REFERENCES wb_runs(id), elapsed_ms INTEGER NOT NULL,
            score TEXT NOT NULL, PRIMARY KEY (run, elapsed_ms)
         );",
        // Preserve the retired v6 slot for existing databases.
        "",
        // v7: profiles get stable ids so a rename keeps their runs; a
        // dataset records where it came from, its size and the patch that
        // made it; a model demo becomes a dataset once and one the user
        // deleted stays deleted; custom models and their builds.
        "CREATE TABLE wb_profiles_next (
            id TEXT PRIMARY KEY, model TEXT NOT NULL, name TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '', settings TEXT NOT NULL DEFAULT '{}',
            readonly INTEGER NOT NULL DEFAULT 0, is_default INTEGER NOT NULL DEFAULT 0,
            revision INTEGER NOT NULL DEFAULT 1, created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL, UNIQUE (model, name)
         );
         INSERT INTO wb_profiles_next
           SELECT CASE WHEN readonly = 1 THEN model || '-standard' ELSE lower(hex(randomblob(6))) END,
                  model, name, CASE WHEN readonly = 1 THEN 'The model''s own weights and solve settings.' ELSE '' END,
                  settings, readonly, 0, revision, created_at, created_at
           FROM wb_profiles;
         UPDATE wb_runs SET profile = (SELECT p.id FROM wb_profiles_next p
                                       WHERE p.model = wb_runs.model AND p.name = wb_runs.profile)
           WHERE EXISTS (SELECT 1 FROM wb_profiles_next p
                         WHERE p.model = wb_runs.model AND p.name = wb_runs.profile);
         DROP TABLE wb_profiles;
         ALTER TABLE wb_profiles_next RENAME TO wb_profiles;
         ALTER TABLE wb_datasets ADD COLUMN origin TEXT NOT NULL DEFAULT 'upload'
           CHECK (origin IN ('demo','upload','patch','input','run','fill','copy','import'));
         UPDATE wb_datasets SET origin = 'demo' WHERE demo IS NOT NULL;
         ALTER TABLE wb_datasets ADD COLUMN size TEXT;
         ALTER TABLE wb_datasets ADD COLUMN patch TEXT;
         CREATE INDEX wb_datasets_parent ON wb_datasets(parent);
         CREATE TABLE wb_demos_made (
            model TEXT NOT NULL, demo TEXT NOT NULL, PRIMARY KEY (model, demo)
         );
         INSERT OR IGNORE INTO wb_demos_made SELECT model, demo FROM wb_datasets WHERE demo IS NOT NULL;
         CREATE TABLE wb_models (
            id TEXT PRIMARY KEY, name TEXT NOT NULL, source TEXT NOT NULL,
            engine TEXT NOT NULL, version TEXT NOT NULL, manifest TEXT NOT NULL,
            warnings TEXT NOT NULL DEFAULT '[]', registered_at TEXT NOT NULL
         );
         CREATE TABLE wb_builds (
            id TEXT PRIMARY KEY, model TEXT NOT NULL, name TEXT NOT NULL, path TEXT NOT NULL,
            status TEXT NOT NULL CHECK (status IN ('queued','building','done','failed')),
            phase TEXT NOT NULL DEFAULT '', compiled INTEGER NOT NULL DEFAULT 0,
            total INTEGER NOT NULL DEFAULT 0, log TEXT NOT NULL DEFAULT '',
            warnings TEXT NOT NULL DEFAULT '[]', error TEXT, created_at TEXT NOT NULL,
            started_at TEXT, finished_at TEXT
         );
         CREATE INDEX wb_builds_model ON wb_builds(model, created_at);",
        // v8: import history (retired in v24–25), experiments and judged scores.
        "CREATE TABLE wb_imports (
            source TEXT NOT NULL, path TEXT NOT NULL, digest TEXT NOT NULL,
            imported_at TEXT NOT NULL, added TEXT NOT NULL, PRIMARY KEY (source, digest)
         );
         CREATE TABLE wb_import_records (
            source TEXT NOT NULL, kind TEXT NOT NULL, source_id TEXT NOT NULL,
            local_id TEXT NOT NULL, PRIMARY KEY (source, kind, source_id)
         );
         CREATE TABLE wb_experiments (
            id TEXT PRIMARY KEY, model TEXT NOT NULL, name TEXT NOT NULL,
            datasets TEXT NOT NULL, profiles TEXT NOT NULL, judge TEXT,
            repeats INTEGER NOT NULL, overrides TEXT NOT NULL DEFAULT '{}', created_at TEXT NOT NULL
         );
         ALTER TABLE wb_runs ADD COLUMN experiment TEXT REFERENCES wb_experiments(id);
         ALTER TABLE wb_runs ADD COLUMN judged_score TEXT;
         ALTER TABLE wb_runs ADD COLUMN judged_feasible INTEGER;
         CREATE INDEX wb_runs_experiment ON wb_runs(experiment);",
        // v9: the user's preferences the service applies; a key without a row has its default.
        "CREATE TABLE preferences (
            key TEXT PRIMARY KEY, value TEXT NOT NULL, updated_at TEXT NOT NULL
         );",
        // v10: agent access is explicitly tied to a project and one dataset.
        "CREATE TABLE agent_grants (
            id TEXT PRIMARY KEY, project TEXT NOT NULL REFERENCES projects(id),
            dataset TEXT NOT NULL, created_at TEXT NOT NULL, revoked_at TEXT
         );
         CREATE UNIQUE INDEX active_grant ON agent_grants(project) WHERE revoked_at IS NULL;
         CREATE TRIGGER revoke_dataset BEFORE DELETE ON wb_datasets BEGIN
            UPDATE agent_grants SET revoked_at=CURRENT_TIMESTAMP
            WHERE dataset=OLD.id AND revoked_at IS NULL;
         END;",
        // v11: a Studio session may start outside any formulation folder.
        "CREATE TABLE studio_sessions (
            request_id TEXT PRIMARY KEY,
            project_id TEXT REFERENCES projects(id),
            gateway_profile TEXT NOT NULL, session_id TEXT,
            created_at TEXT NOT NULL, updated_at TEXT NOT NULL
         );
         INSERT INTO studio_sessions SELECT * FROM conversations ORDER BY rowid;
         DROP TABLE conversations;
         ALTER TABLE studio_sessions RENAME TO conversations;
         CREATE INDEX conversations_project ON conversations(project_id,gateway_profile);",
        // v12: a grant shares one dataset or the Workbench catalog. Deleting,
        // removing or building on an agent's behalf waits for the user.
        "CREATE TABLE grants_v12 (
            id TEXT PRIMARY KEY, project TEXT NOT NULL REFERENCES projects(id),
            scope TEXT NOT NULL CHECK (scope IN ('dataset','catalog')),
            dataset TEXT, created_at TEXT NOT NULL, revoked_at TEXT,
            CHECK ((scope = 'dataset') = (dataset IS NOT NULL))
         );
         INSERT INTO grants_v12 SELECT id,project,'dataset',dataset,created_at,revoked_at
            FROM agent_grants ORDER BY rowid;
         DROP TRIGGER revoke_dataset;
         DROP TABLE agent_grants;
         ALTER TABLE grants_v12 RENAME TO agent_grants;
         CREATE UNIQUE INDEX active_grant ON agent_grants(project) WHERE revoked_at IS NULL;
         CREATE TRIGGER revoke_dataset BEFORE DELETE ON wb_datasets BEGIN
            UPDATE agent_grants SET revoked_at=CURRENT_TIMESTAMP
            WHERE dataset=OLD.id AND revoked_at IS NULL;
         END;
         CREATE TABLE agent_requests (
            id TEXT PRIMARY KEY, grant_id TEXT NOT NULL REFERENCES agent_grants(id),
            op TEXT NOT NULL, args TEXT NOT NULL, text TEXT NOT NULL,
            status TEXT NOT NULL CHECK (status IN ('pending','approved','denied')),
            result TEXT, created_at TEXT NOT NULL, decided_at TEXT
         );",
        // v13: the session's title, as Hermes last reported it, for the list.
        "ALTER TABLE conversations ADD COLUMN title TEXT;",
        // v14: freeze the common evaluation at experiment admission.
        "ALTER TABLE wb_runs ADD COLUMN judge_config TEXT;
         ALTER TABLE wb_runs ADD COLUMN judge_error TEXT;",
        // v15: only worker-produced discrepancies can become regressions.
        "CREATE TABLE formulation_checks (
            artifact TEXT PRIMARY KEY REFERENCES artifacts(sha256),
            revision TEXT NOT NULL REFERENCES revisions(id),
            file TEXT NOT NULL, source TEXT NOT NULL REFERENCES artifacts(sha256),
            severity TEXT NOT NULL, saved_at TEXT
         );
         CREATE INDEX saved_checks ON formulation_checks(source,file,saved_at) WHERE saved_at IS NOT NULL;",
        // A load grant is bound to the exact reviewed project snapshot.
        "CREATE TABLE grants_v16 (
            id TEXT PRIMARY KEY, project TEXT NOT NULL REFERENCES projects(id),
            scope TEXT NOT NULL CHECK (scope IN ('dataset','catalog','load')),
            dataset TEXT, created_at TEXT NOT NULL, revoked_at TEXT,
            revision TEXT REFERENCES revisions(id),
            CHECK ((scope = 'dataset') = (dataset IS NOT NULL)),
            CHECK ((scope = 'load') = (revision IS NOT NULL))
         );
         INSERT INTO grants_v16 SELECT *,NULL FROM agent_grants ORDER BY rowid;
         CREATE TABLE requests_v16 (
            id TEXT PRIMARY KEY, grant_id TEXT NOT NULL REFERENCES grants_v16(id),
            op TEXT NOT NULL, args TEXT NOT NULL, text TEXT NOT NULL,
            status TEXT NOT NULL CHECK (status IN ('pending','approved','denied')),
            result TEXT, created_at TEXT NOT NULL, decided_at TEXT
         );
         INSERT INTO requests_v16 SELECT * FROM agent_requests ORDER BY rowid;
         DROP TABLE agent_requests;
         DROP TRIGGER revoke_dataset;
         DROP TABLE agent_grants;
         ALTER TABLE grants_v16 RENAME TO agent_grants;
         ALTER TABLE requests_v16 RENAME TO agent_requests;
         CREATE UNIQUE INDEX active_grant ON agent_grants(project) WHERE revoked_at IS NULL;
         CREATE TRIGGER revoke_dataset BEFORE DELETE ON wb_datasets BEGIN
            UPDATE agent_grants SET revoked_at=CURRENT_TIMESTAMP
            WHERE dataset=OLD.id AND revoked_at IS NULL;
         END;",
        // Preserve historical decisions without retaining a live policy or queue.
        "DROP TRIGGER revoke_dataset;
         DROP INDEX active_grant;
         ALTER TABLE agent_requests RENAME TO legacy_agent_requests;
         ALTER TABLE agent_grants RENAME TO legacy_agent_grants;",
        // Historical scores are not evidence that a plan was saved at that time.
        "ALTER TABLE wb_run_points ADD COLUMN plan_digest TEXT REFERENCES artifacts(sha256);",
        // v19's extra session column is retired in v26. Keep its version slot.
        "",
        // Runs are shared. Record where they started, never infer it from the viewer.
        "ALTER TABLE wb_runs ADD COLUMN submitted_project TEXT;
         ALTER TABLE wb_runs ADD COLUMN submitted_by TEXT;",
        // A later inspection (including automatic startup) is not a new result.
        "CREATE TABLE formulation_results (
             revision TEXT NOT NULL REFERENCES revisions(id),
             file TEXT NOT NULL,
             artifact TEXT NOT NULL REFERENCES artifacts(sha256),
             PRIMARY KEY (revision, file)
         );
         INSERT OR REPLACE INTO formulation_results(revision,file,artifact)
         SELECT r.id, json_extract(c.response,'$.file'), a.sha256
         FROM receipts c JOIN revisions r ON r.id=json_extract(c.response,'$.revision')
             AND r.project_id=c.project_id
         JOIN artifacts a ON a.sha256=json_extract(c.response,'$.artifact')
         WHERE json_extract(c.response,'$.report.mode') <> 'inspect'
             AND json_type(c.response,'$.file')='text'
         ORDER BY c.rowid;",
        "ALTER TABLE investigations ADD COLUMN imported TEXT REFERENCES artifacts(sha256);",
        "DROP TABLE IF EXISTS legacy_agent_requests;
         DROP TABLE IF EXISTS legacy_agent_grants;",
        // Databases already at 23 may still contain this table.
        "DROP TABLE IF EXISTS wb_import_records;",
        // v25: retire the source index too. Imported datasets and runs stay.
        "DROP TABLE IF EXISTS wb_imports;",
        // Keep history and ordering on both the original and the reduced schema.
        "CREATE TABLE session_history (
            request_id TEXT PRIMARY KEY,
            project_id TEXT REFERENCES projects(id),
            gateway_profile TEXT NOT NULL, session_id TEXT,
            created_at TEXT NOT NULL, updated_at TEXT NOT NULL, title TEXT
         );
         INSERT INTO session_history SELECT request_id,project_id,gateway_profile,
            session_id,created_at,updated_at,title FROM conversations ORDER BY rowid;
         DROP TABLE conversations;
         ALTER TABLE session_history RENAME TO conversations;
         CREATE INDEX conversations_project ON conversations(project_id,gateway_profile);",
        "DROP TABLE IF EXISTS wb_road_grants;",
        "ALTER TABLE wb_runs ADD COLUMN termination TEXT;
         UPDATE wb_runs SET termination='cancelled' WHERE status='incomplete'
           AND json_valid(error) AND json_extract(error,'$.code')='cancelled';",
        // v29: a revision may contain several independently checked formulations.
        // The empty slot preserves the default (first mapped file) in older revisions.
        "ALTER TABLE proposals RENAME TO old_proposals;
         ALTER TABLE investigations RENAME TO old_investigations;
         CREATE TABLE investigations (
            revision TEXT NOT NULL REFERENCES revisions(id), file TEXT NOT NULL,
            dossier TEXT NOT NULL REFERENCES artifacts(sha256), active_digest TEXT NOT NULL,
            child TEXT REFERENCES artifacts(sha256), regression TEXT REFERENCES artifacts(sha256),
            imported TEXT REFERENCES artifacts(sha256), focus_sequence INTEGER,
            PRIMARY KEY(revision,file)
         );
         CREATE TABLE proposals (
            id TEXT PRIMARY KEY, revision TEXT NOT NULL, file TEXT NOT NULL,
            actor TEXT NOT NULL, parent TEXT NOT NULL, proposal TEXT NOT NULL REFERENCES artifacts(sha256),
            expires INTEGER NOT NULL, state TEXT NOT NULL CHECK(state IN ('open','discarded','applied')),
            FOREIGN KEY(revision,file) REFERENCES investigations(revision,file)
         );
         INSERT INTO investigations SELECT revision,'',dossier,active_digest,child,regression,imported,
           (SELECT max(sequence) FROM events WHERE job_id='snapshot-' || revision AND attempt=1 AND kind='load.focus')
           FROM old_investigations;
         INSERT INTO proposals SELECT id,revision,'',actor,parent,proposal,expires,state FROM old_proposals;
         DROP TABLE old_proposals;
         DROP TABLE old_investigations;",
        // v30: keep charges even if a dataset and its runs are deleted.
        "ALTER TABLE wb_experiments ADD COLUMN budget_wall_s INTEGER;
         ALTER TABLE wb_experiments ADD COLUMN budget_cpu_s INTEGER;
         ALTER TABLE wb_experiments ADD COLUMN memory_mb_per_run INTEGER;
         ALTER TABLE wb_experiments ADD COLUMN disk_mb INTEGER;
         ALTER TABLE wb_experiments ADD COLUMN deadline_ms INTEGER;
         ALTER TABLE wb_experiments ADD COLUMN charged_cpu_s INTEGER NOT NULL DEFAULT 0;
         ALTER TABLE wb_runs ADD COLUMN reserved_cpu_s INTEGER NOT NULL DEFAULT 0;
         ALTER TABLE wb_runs ADD COLUMN reserved_memory_mb INTEGER NOT NULL DEFAULT 0;
         ALTER TABLE wb_runs ADD COLUMN charged_cpu_s INTEGER NOT NULL DEFAULT 0;",
        // v31: concurrent workers share one durable output allowance.
        "ALTER TABLE wb_experiments ADD COLUMN disk_used_bytes INTEGER NOT NULL DEFAULT 0;
         ALTER TABLE wb_experiments ADD COLUMN disk_exhausted INTEGER NOT NULL DEFAULT 0;",
        // v32: the holdout is visible and access is recorded, never restricted.
        "ALTER TABLE wb_runs ADD COLUMN judge_bytes INTEGER NOT NULL DEFAULT 0;
         ALTER TABLE wb_datasets ADD COLUMN held_out INTEGER NOT NULL DEFAULT 0;
         ALTER TABLE wb_datasets ADD COLUMN held_out_opened_at TEXT;
         ALTER TABLE wb_experiments ADD COLUMN held_out_datasets TEXT NOT NULL DEFAULT '[]';",
        // v33: one explicit final phase, with durable per-dataset usage.
        "ALTER TABLE wb_experiments ADD COLUMN final_run_at TEXT;
         ALTER TABLE wb_experiments ADD COLUMN version_digest TEXT;
         ALTER TABLE wb_datasets ADD COLUMN held_out_runs INTEGER NOT NULL DEFAULT 0;",
        // v34: preserve column order. Never attribute old runs to today's binary.
        "ALTER TABLE wb_experiments RENAME COLUMN profiles TO versions;
         UPDATE wb_experiments AS e SET versions=(
            SELECT json_group_array(json_object('model',e.model,'profile',p.value,'build',(
                SELECT CASE WHEN count(DISTINCT json_extract(r.config,'$.build_digest'))=1
                            THEN min(json_extract(r.config,'$.build_digest')) END
                FROM wb_runs r WHERE r.experiment=e.id AND r.profile=p.value
            )) ORDER BY p.key) FROM json_each(e.versions) p
         );",
        // v35: only a successful build can attest to its binary and sources.
        "ALTER TABLE wb_builds ADD COLUMN engine TEXT;
         ALTER TABLE wb_builds ADD COLUMN build_digest TEXT;
         ALTER TABLE wb_builds ADD COLUMN source_version TEXT;
         CREATE INDEX wb_builds_digest ON wb_builds(model, build_digest);",
        // v36: lineage comes from Studio's own export, never a supplied sidecar.
        "CREATE TABLE wb_variants (
            path TEXT PRIMARY KEY, parent TEXT NOT NULL REFERENCES wb_models(id) ON DELETE CASCADE,
            revision TEXT NOT NULL, candidate TEXT NOT NULL, changes TEXT NOT NULL
         );
         ALTER TABLE wb_builds ADD COLUMN parent_model TEXT REFERENCES wb_models(id) ON DELETE SET NULL;
         ALTER TABLE wb_builds ADD COLUMN domain_digest TEXT;",
        // v37: keep the exact change even when a variant directory is reused.
        "ALTER TABLE wb_variants ADD COLUMN patch TEXT;
         ALTER TABLE wb_builds ADD COLUMN variant_patch TEXT;
         ALTER TABLE wb_builds ADD COLUMN parent_revision TEXT;",
        // v38: a later final run must not change the evidence for an earlier claim.
        "CREATE TABLE wb_findings (
            id INTEGER PRIMARY KEY,
            experiment TEXT NOT NULL REFERENCES wb_experiments(id) ON DELETE CASCADE,
            claim TEXT NOT NULL CHECK(length(trim(claim)) > 0),
            conditions TEXT NOT NULL CHECK(length(trim(conditions)) > 0),
            report_digest TEXT NOT NULL,
            evidence TEXT NOT NULL CHECK(json_array_length(evidence, '$.runs') > 0),
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
         );
         CREATE INDEX wb_findings_experiment ON wb_findings(experiment);",
        // v39: archive the frozen matrices and their external journals before retirement.
        "SELECT 1;",
        // v40: refresh the export and retire external journals, including on v39 installs.
        "SELECT 1;",
        // v41: unbuilt proposals survive a restart and retain their original author.
        "CREATE TABLE wb_variant_drafts (
            id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
            parent TEXT NOT NULL, revision TEXT NOT NULL, edits TEXT NOT NULL,
            proposed_by TEXT NOT NULL, updated TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
         );
         CREATE INDEX wb_draft_parent ON wb_variant_drafts(parent, updated DESC);",
        // v42: legacy builds have no recorded compiler or input digests.
        "ALTER TABLE wb_builds ADD COLUMN identity_json TEXT;",
        // v43: results belong to a measured build and its exact parent.
        "ALTER TABLE wb_builds ADD COLUMN correctness TEXT;
         ALTER TABLE wb_experiments ADD COLUMN correctness_warning TEXT;",
        // v44: original rows belong to Hermes. The Studio request ID also
        // determines the relative locator for a local Pi session.
        "ALTER TABLE conversations ADD COLUMN harness TEXT NOT NULL DEFAULT 'hermes' CHECK(harness IN ('hermes','pi'));
         ALTER TABLE conversations ADD COLUMN model TEXT;
         CREATE UNIQUE INDEX pi_native_id ON conversations(gateway_profile,session_id) WHERE harness='pi';",
        // v45: directories keep their historical IDs. No implicit Problems.
        "CREATE TABLE problems(id TEXT PRIMARY KEY, archived INTEGER NOT NULL DEFAULT 0, updated TEXT NOT NULL);
         CREATE TABLE problem_revisions(problem TEXT NOT NULL REFERENCES problems(id), revision INTEGER NOT NULL,
            name TEXT NOT NULL, definition TEXT NOT NULL, created TEXT NOT NULL, PRIMARY KEY(problem,revision));
         CREATE TABLE formulations(id TEXT PRIMARY KEY, directory TEXT NOT NULL REFERENCES projects(id),
            file TEXT NOT NULL, UNIQUE(directory,file));
         CREATE TABLE formulation_versions(formulation TEXT NOT NULL REFERENCES formulations(id),
            revision TEXT NOT NULL REFERENCES revisions(id), digest TEXT NOT NULL, PRIMARY KEY(formulation,revision));
         CREATE TABLE formulation_index(revision TEXT PRIMARY KEY REFERENCES revisions(id));
         CREATE TABLE problem_model(problem TEXT NOT NULL REFERENCES problems(id),
            target TEXT NOT NULL, PRIMARY KEY(problem,target));
         CREATE INDEX model_problems ON problem_model(target);
         CREATE TABLE problem_dataset(problem TEXT NOT NULL REFERENCES problems(id),
            target TEXT NOT NULL REFERENCES wb_datasets(id) ON DELETE CASCADE, PRIMARY KEY(problem,target));
         CREATE INDEX dataset_problems ON problem_dataset(target);
         CREATE TABLE problem_run(problem TEXT NOT NULL REFERENCES problems(id),
            target TEXT NOT NULL REFERENCES wb_runs(id) ON DELETE CASCADE, PRIMARY KEY(problem,target));
         CREATE INDEX run_problems ON problem_run(target);
         CREATE TABLE problem_experiment(problem TEXT NOT NULL REFERENCES problems(id),
            target TEXT NOT NULL REFERENCES wb_experiments(id) ON DELETE CASCADE, PRIMARY KEY(problem,target));
         CREATE INDEX experiment_problems ON problem_experiment(target);
         CREATE TABLE problem_directory(problem TEXT NOT NULL REFERENCES problems(id),
            target TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE, PRIMARY KEY(problem,target));
         CREATE INDEX directory_problems ON problem_directory(target);
         CREATE TABLE problem_session(problem TEXT NOT NULL REFERENCES problems(id),
            target TEXT NOT NULL REFERENCES conversations(request_id) ON DELETE CASCADE, PRIMARY KEY(problem,target));
         CREATE INDEX session_problems ON problem_session(target);
         CREATE TABLE problem_artifact(problem TEXT NOT NULL REFERENCES problems(id),
            target TEXT NOT NULL REFERENCES artifacts(sha256) ON DELETE CASCADE, PRIMARY KEY(problem,target));
         CREATE INDEX artifact_problems ON problem_artifact(target);
         CREATE TABLE problem_formulation(problem TEXT NOT NULL REFERENCES problems(id),
            target TEXT NOT NULL REFERENCES formulations(id) ON DELETE CASCADE, PRIMARY KEY(problem,target));
         CREATE INDEX formulation_problems ON problem_formulation(target);
         CREATE TRIGGER unlink_model AFTER DELETE ON wb_models BEGIN
            DELETE FROM problem_model WHERE target=OLD.id;
         END;
         CREATE TABLE problem_builds(problem TEXT NOT NULL REFERENCES problems(id),build TEXT NOT NULL REFERENCES wb_builds(id) ON DELETE CASCADE,PRIMARY KEY(problem,build));
         CREATE TRIGGER link_built_model AFTER UPDATE OF status ON wb_builds WHEN NEW.status='done' BEGIN
            INSERT OR IGNORE INTO problem_model SELECT problem,NEW.model FROM problem_builds JOIN problems ON problems.id=problem WHERE build=NEW.id AND archived=0;
            DELETE FROM problem_builds WHERE build=NEW.id;
         END;
         CREATE TABLE run_origin(run TEXT PRIMARY KEY REFERENCES wb_runs(id) ON DELETE CASCADE,problem TEXT NOT NULL, revision INTEGER NOT NULL,
            FOREIGN KEY(problem,revision) REFERENCES problem_revisions(problem,revision));
         CREATE TABLE experiment_origin(experiment TEXT PRIMARY KEY REFERENCES wb_experiments(id) ON DELETE CASCADE,problem TEXT NOT NULL, revision INTEGER NOT NULL,
            FOREIGN KEY(problem,revision) REFERENCES problem_revisions(problem,revision));",
        // v46: a run or experiment belongs to one Problem. A NULL revision
        // means it was filed after the fact and was never submitted under a
        // definition. A sole legacy membership becomes its owner; a run linked
        // to several Problems has no single owner and stays unfiled.
        "CREATE TABLE run_owner(run TEXT PRIMARY KEY REFERENCES wb_runs(id) ON DELETE CASCADE,
            problem TEXT NOT NULL REFERENCES problems(id), revision INTEGER,
            FOREIGN KEY(problem,revision) REFERENCES problem_revisions(problem,revision));
         CREATE INDEX run_owner_problem ON run_owner(problem);
         CREATE TABLE experiment_owner(experiment TEXT PRIMARY KEY REFERENCES wb_experiments(id) ON DELETE CASCADE,
            problem TEXT NOT NULL REFERENCES problems(id), revision INTEGER,
            FOREIGN KEY(problem,revision) REFERENCES problem_revisions(problem,revision));
         CREATE INDEX experiment_owner_problem ON experiment_owner(problem);
         INSERT INTO experiment_owner SELECT experiment,problem,revision FROM experiment_origin;
         INSERT INTO experiment_owner SELECT target,min(problem),NULL FROM problem_experiment
            WHERE target NOT IN (SELECT experiment FROM experiment_owner) GROUP BY target HAVING count(*)=1;
         INSERT INTO run_owner SELECT run,problem,revision FROM run_origin;
         INSERT INTO run_owner SELECT r.id,o.problem,o.revision FROM wb_runs r JOIN experiment_owner o ON o.experiment=r.experiment
            WHERE r.id NOT IN (SELECT run FROM run_owner);
         INSERT INTO run_owner SELECT m.target,min(m.problem),NULL FROM problem_run m JOIN wb_runs r ON r.id=m.target
            WHERE r.experiment IS NULL AND m.target NOT IN (SELECT run FROM run_owner) GROUP BY m.target HAVING count(*)=1;
         DROP TABLE run_origin;
         DROP TABLE experiment_origin;
         DROP TABLE problem_run;
         DROP TABLE problem_experiment;
         DROP TABLE problem_directory;
         DROP TABLE problem_artifact;",
        // v47: a formulation file belongs to one Problem. A file used by
        // several Problems before has no single owner and stays unfiled.
        "CREATE TABLE formulation_owner(formulation TEXT PRIMARY KEY REFERENCES formulations(id),
            problem TEXT NOT NULL REFERENCES problems(id));
         CREATE INDEX formulation_owner_problem ON formulation_owner(problem);
         INSERT INTO formulation_owner SELECT target,min(problem) FROM problem_formulation GROUP BY target HAVING count(*)=1;
         DROP TABLE problem_formulation;",
        // v48: a Problem can prefer one of a shared model's profiles.
        "CREATE TABLE problem_profile(problem TEXT NOT NULL REFERENCES problems(id), model TEXT NOT NULL,
            profile TEXT NOT NULL REFERENCES wb_profiles(id) ON DELETE CASCADE, PRIMARY KEY(problem,model));",
        // v49: every saved version of a profile stays readable, and a Problem
        // prefers one exact version. Triggers record versions so no writer can
        // change a profile without leaving the earlier settings behind.
        "CREATE TABLE wb_profile_versions(profile TEXT NOT NULL REFERENCES wb_profiles(id) ON DELETE CASCADE,
            revision INTEGER NOT NULL, settings TEXT NOT NULL, updated_at TEXT NOT NULL, PRIMARY KEY(profile,revision));
         INSERT INTO wb_profile_versions SELECT id,revision,settings,updated_at FROM wb_profiles;
         CREATE TRIGGER profile_created AFTER INSERT ON wb_profiles BEGIN
            INSERT INTO wb_profile_versions VALUES (NEW.id,NEW.revision,NEW.settings,NEW.updated_at);
         END;
         CREATE TRIGGER profile_saved AFTER UPDATE OF revision ON wb_profiles WHEN NEW.revision<>OLD.revision BEGIN
            INSERT INTO wb_profile_versions VALUES (NEW.id,NEW.revision,NEW.settings,NEW.updated_at);
         END;
         ALTER TABLE problem_profile ADD COLUMN revision INTEGER NOT NULL DEFAULT 1;
         UPDATE problem_profile SET revision=(SELECT revision FROM wb_profiles WHERE id=profile);",
        // v50: a verified report reference is distinct from an inline reply.
        "ALTER TABLE receipts ADD COLUMN report_ref INTEGER NOT NULL DEFAULT 0;
         CREATE TABLE map_kept(name TEXT PRIMARY KEY);
         CREATE TABLE formulation_inspections (
            revision TEXT NOT NULL REFERENCES revisions(id), file TEXT NOT NULL,
            build TEXT NOT NULL, artifact TEXT NOT NULL REFERENCES artifacts(sha256),
            PRIMARY KEY (revision,file)
         );",
        include_str!("input_history.sql"),
        // v52: road preparation never changes the editable input.
        "CREATE TABLE measured_input(
            revision TEXT PRIMARY KEY REFERENCES dataset_revision(id),
            plan TEXT NOT NULL REFERENCES artifacts(sha256), network TEXT NOT NULL
         );
         CREATE VIEW active_input AS SELECT h.dataset,h.id AS revision,h.digest AS source,
             coalesce(m.plan,h.digest) AS plan FROM dataset_head h LEFT JOIN measured_input m ON m.revision=h.id;",
        include_str!("formulation_history.sql"),
        "CREATE TABLE revision_import(
            revision TEXT PRIMARY KEY REFERENCES dataset_revision(id),
            filename TEXT, original TEXT NOT NULL REFERENCES artifacts(sha256)
         );
         CREATE INDEX import_sources ON revision_import(original);
         CREATE TABLE revision_request(
            revision TEXT PRIMARY KEY REFERENCES dataset_revision(id),
            request TEXT NOT NULL, operation TEXT NOT NULL, created TEXT NOT NULL,
            problem TEXT, problem_revision INTEGER,
            FOREIGN KEY(problem,problem_revision) REFERENCES problem_revisions(problem,revision)
         );",
        include_str!("experiment_cells.sql"),
        include_str!("experiment_receipts.sql"),
        include_str!("check_choices.sql"),
        // v58: a run being put together outlives the page and the session.
        "CREATE TABLE run_draft(
            id TEXT PRIMARY KEY, source_run TEXT REFERENCES wb_runs(id) ON DELETE SET NULL,
            choices TEXT NOT NULL, updated_at TEXT NOT NULL
         );",
        // v59: a run's constraint matches can reach a megabyte, and SQLite
        // reads through a column to reach the ones after it. Keep it last, so
        // listing runs does not read every match ever recorded.
        "ALTER TABLE wb_runs ADD COLUMN matches TEXT;
         UPDATE wb_runs SET matches=analysis WHERE analysis IS NOT NULL;
         ALTER TABLE wb_runs DROP COLUMN analysis;
         ALTER TABLE wb_runs RENAME COLUMN matches TO analysis;",
        // Asked every two seconds: the plans still waiting for their judge.
        "CREATE INDEX wb_runs_unjudged ON wb_runs(status) WHERE judge_config IS NOT NULL
            AND score IS NOT NULL AND judged_score IS NULL AND judge_error IS NULL;",
    ]
}

/// Open (creating if needed) the service database and apply pending
/// migrations. Re-opening an up-to-date database is a no-op.
pub fn open(path: &Path) -> Result<Connection, ServiceError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
    }
    let conn = Connection::open(path)?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.pragma_update(None, "synchronous", "FULL")?;
    migrate(&conn)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    Ok(conn)
}

/// Do not retire a compatible running service on behalf of an older desktop.
pub(crate) fn check_compatible(path: &Path) -> Result<(), ServiceError> {
    if path
        .try_exists()
        .map_err(|e| ServiceError::new("storage", e.to_string()))?
    {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        schema_version(&conn)?;
    }
    Ok(())
}

fn schema_version(conn: &Connection) -> Result<u32, ServiceError> {
    if !conn.table_exists(None, "meta")? {
        let occupied: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name NOT LIKE 'sqlite_%')", [], |row| row.get(0))?;
        if !occupied {
            return Ok(0);
        }
        return Err(ServiceError::new(
            "invalid_schema",
            "This database has no Studio version information. Open a verified backup.",
        ));
    }
    let version = conn
        .query_row(
            "SELECT value FROM meta WHERE key = 'schema_version'",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()?
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|v| *v > 0)
        .ok_or_else(|| {
            ServiceError::new(
                "invalid_schema",
                "Studio cannot read the database version. Open a verified backup.",
            )
        })?;
    if version > SCHEMA_VERSION {
        return Err(ServiceError::new(
            "newer_schema",
            format!(
                "This database uses schema {version}. This Studio build supports up to {SCHEMA_VERSION}. Use a newer Studio build or a separate pre-upgrade backup."
            ),
        ));
    }
    Ok(version)
}

fn migrate(conn: &Connection) -> Result<(), ServiceError> {
    let tx = conn.unchecked_transaction()?;
    let current = schema_version(&tx)?;
    if current == 0 {
        tx.execute_batch("CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);")?;
    }
    for (i, script) in migrations().iter().enumerate() {
        let version = (i + 1) as u32;
        if version > current {
            if version == 40 && current != 0 {
                crate::legacy_archive::archive_once(&tx, current == 39).map_err(|error| {
                    ServiceError::new(
                        "archive_failed",
                        format!("Cannot archive past comparisons: {error}"),
                    )
                })?;
            }
            tx.execute_batch(script)?;
            tx.execute(
                "INSERT INTO meta (key, value) VALUES ('schema_version', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [version.to_string()],
            )?;
        }
    }
    if current != 0 && current < 50 {
        tx.execute("INSERT INTO meta(key,value) SELECT 'receipt_upgrade',coalesce(max(rowid),0) FROM receipts", [])?;
    }
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lost_run_recovers_only_the_identity_recorded_in_the_receipt() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE meta(key TEXT PRIMARY KEY,value TEXT NOT NULL); INSERT INTO meta VALUES('schema_version','55');").unwrap();
        for sql in &migrations()[..55] {
            conn.execute_batch(sql).unwrap();
        }
        conn.execute_batch(r#"INSERT INTO wb_experiments(id,model,name,datasets,versions,repeats,created_at)
            VALUES ('exp','reader','Study','["gone"]','[{"model":"reader"}]',2,'1');
            INSERT INTO receipts(project_id,actor,key,body_hash,response,created_at) VALUES
            ('','ui','key','hash','{"experiment":{"id":"exp","dataset_names":{"gone":"Week"},"cells":[{"dataset_id":"gone","column":0,"samples":[{"repeat":1,"run_id":"first"},{"repeat":null,"run_id":"unknown"}]}]}}','1');"#).unwrap();
        migrate(&conn).unwrap();
        migrate(&conn).unwrap();
        let row: (usize, String, String) = conn
            .query_row(
                "SELECT count(*),label,expected_run FROM experiment_receipt",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(row, (1, "Week".into(), "first".into()));
        assert_eq!(
            conn.query_row("SELECT count(*) FROM wb_runs", [], |r| r.get::<_, usize>(0))
                .unwrap(),
            0
        );
    }

    #[test]
    fn archive_upgrade_preserves_existing_exports_and_retries_safely() {
        use serde_json::{Value, json};
        let dir = std::env::temp_dir().join(studio_project::RequestId::generate().as_str());
        let db = dir.join("service.db");
        let artifacts = crate::artifact::ArtifactStore::open(dir.join("artifacts")).unwrap();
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
        let exports = dir.join("exports");
        std::fs::write(&exports, "occupied").unwrap();
        assert_eq!(migrate(&conn).unwrap_err().code, "archive_failed");
        assert_eq!(schema_version(&conn).unwrap(), 38);
        std::fs::remove_file(&exports).unwrap();
        std::fs::create_dir(&exports).unwrap();
        let date: String = conn
            .query_row("SELECT date('now')", [], |r| r.get(0))
            .unwrap();
        let prior = exports.join(format!("studies-{date}.json"));
        std::fs::write(&prior, "another archive").unwrap();
        drop(conn);
        let conn = open(&db).unwrap();
        let path: String = conn
            .query_row(
                "SELECT value FROM meta WHERE key='comparison_archive'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let saved: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(saved["studies"][0]["study"], matrix);
        assert_eq!(std::fs::read_to_string(prior).unwrap(), "another archive");
        drop(conn);
        drop(open(&db).unwrap());
        assert_eq!(std::fs::read_dir(exports).unwrap().count(), 2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn refused_versions_and_failed_upgrade_leave_the_original_untouched() {
        let dir = std::env::temp_dir().join(format!("studio-refuse-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("service.db");
        for (version, code) in [
            ("invalid".to_owned(), "invalid_schema"),
            ((SCHEMA_VERSION + 1).to_string(), "newer_schema"),
            ("1".to_owned(), "storage"),
        ] {
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch("CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT); CREATE TABLE original(name TEXT); INSERT INTO original VALUES ('retained');").unwrap();
            conn.execute("INSERT INTO meta VALUES('schema_version', ?1)", [version])
                .unwrap();
            drop(conn);
            let before = std::fs::read(&db).unwrap();
            if code != "storage" {
                assert_eq!(check_compatible(&db).unwrap_err().code, code);
            }
            assert_eq!(open(&db).unwrap_err().code, code);
            assert_eq!(std::fs::read(&db).unwrap(), before);
            std::fs::remove_file(&db).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn migrations_apply_once_and_survive_reopen() {
        let dir = std::env::temp_dir().join(format!("studio-store-test-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let db = dir.join("service.db");
        {
            let conn = open(&db).unwrap();
            let v: u32 = conn
                .query_row(
                    "SELECT value FROM meta WHERE key='schema_version'",
                    [],
                    |r| r.get::<_, String>(0),
                )
                .unwrap()
                .parse()
                .unwrap();
            assert_eq!(v, SCHEMA_VERSION);
        }
        {
            let conn = open(&db).unwrap();
            conn.execute(
                "INSERT INTO projects (id, name, data_dir, created_at) VALUES ('p', 'n', 'd', 't')",
                [],
            )
            .unwrap();
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_run_and_a_copy_stay_on_the_submitted_revision() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON").unwrap();
        migrate(&conn).unwrap();
        conn.execute_batch("INSERT INTO wb_datasets(id,model,created_at,plan_digest) VALUES('a','m','1','same');
            INSERT INTO wb_runs(id,dataset,model,status,created_at) VALUES('r','a','m','queued','1');
            INSERT INTO wb_datasets(id,model,created_at,plan_digest,parent) VALUES('b','m','2','same','a');
            UPDATE wb_datasets SET plan_digest='different' WHERE id='a';
            UPDATE wb_datasets SET plan_digest='same' WHERE id='a';").unwrap();
        migrate(&conn).unwrap();
        let (id,number): (String,i64) = conn.query_row("SELECT i.revision,h.ordinal FROM execution_input i JOIN dataset_head b ON b.parent=i.revision JOIN dataset_head h ON h.dataset='a' WHERE b.dataset='b' AND b.id<>i.revision AND h.id<>i.revision AND i.run='r'",[],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
        assert!(studio_project::DatasetRevisionId::parse(&id).is_some());
        assert_eq!(number, 3);
        assert!(
            !conn
                .prepare("PRAGMA foreign_key_check")
                .unwrap()
                .exists([])
                .unwrap()
        );
    }

    #[test]
    fn upgrade_gives_each_run_one_owner_without_guessing() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "PRAGMA foreign_keys=ON;
             CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             INSERT INTO meta VALUES ('schema_version','45');",
        )
        .unwrap();
        for sql in &migrations()[..45] {
            conn.execute_batch(sql).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO problems(id,updated) VALUES ('a','1'),('b','1');
             INSERT INTO problem_revisions VALUES ('a',1,'A','','t'),('a',2,'A2','','t'),('b',1,'B','','t');
             INSERT INTO wb_datasets(id,model,created_at) VALUES ('d','m','t');
             INSERT INTO wb_experiments(id,model,name,datasets,versions,repeats,created_at) VALUES ('e','m','E','[]','[]',1,'t');
             INSERT INTO wb_runs(id,dataset,model,status,created_at) VALUES
               ('submitted','d','m','completed','t'),('sole','d','m','completed','t'),
               ('shared','d','m','completed','t'),('loose','d','m','completed','t');
             INSERT INTO wb_runs(id,dataset,model,status,created_at,experiment) VALUES ('child','d','m','completed','t','e');
             INSERT INTO run_origin VALUES ('submitted','a',1);
             INSERT INTO experiment_origin VALUES ('e','b',1);
             INSERT INTO problem_run VALUES ('b','submitted'),('a','sole'),('a','shared'),('b','shared'),('a','child');",
        )
        .unwrap();
        migrate(&conn).unwrap();
        let owners: Vec<(String, String, Option<i64>)> = conn
            .prepare("SELECT run,problem,revision FROM run_owner ORDER BY run")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let o = |run: &str, problem: &str, revision: Option<i64>| {
            (run.to_owned(), problem.to_owned(), revision)
        };
        assert_eq!(
            owners,
            [
                o("child", "b", Some(1)),
                o("sole", "a", None),
                o("submitted", "a", Some(1))
            ]
        );
        assert!(!conn.table_exists(None, "problem_run").unwrap());
        assert!(!conn.table_exists(None, "problem_formulation").unwrap());
        assert!(
            !conn
                .prepare("PRAGMA foreign_key_check")
                .unwrap()
                .exists([])
                .unwrap()
        );
    }

    #[test]
    fn upgrade_preserves_experiment_columns_without_inventing_builds() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "PRAGMA foreign_keys=ON;
             CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             INSERT INTO meta VALUES ('schema_version','33');",
        )
        .unwrap();
        for sql in &migrations()[..33] {
            conn.execute_batch(sql).unwrap();
        }
        conn.execute_batch(
            r#"INSERT INTO wb_experiments(id,model,name,datasets,profiles,repeats,created_at)
               VALUES ('e','roster','Weeks','[]','["weekend","base"]',1,'t');"#,
        )
        .unwrap();
        migrate(&conn).unwrap();
        let raw: String = conn
            .query_row("SELECT versions FROM wb_experiments", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&raw).unwrap(),
            serde_json::json!([
                {"model":"roster","profile":"weekend","build":null},
                {"model":"roster","profile":"base","build":null}
            ])
        );
    }

    #[test]
    fn upgrade_keeps_existing_check_and_open_preview_together() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "PRAGMA foreign_keys=ON;
            CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
            INSERT INTO meta VALUES ('schema_version','28');",
        )
        .unwrap();
        for sql in &migrations()[..28] {
            conn.execute_batch(sql).unwrap();
        }
        conn.execute_batch("INSERT INTO projects(id,name,data_dir,created_at) VALUES ('p','example','d','t');
            INSERT INTO revisions(id,project_id,digest,created_at) VALUES ('r','p','hash','t');
            INSERT INTO jobs(id,project_id,kind,status,created_at,updated_at) VALUES ('snapshot-r','p','snapshot','completed','t','t');
            INSERT INTO events VALUES ('snapshot-r',1,2,1,'load.focus','focus');
            INSERT INTO artifacts VALUES ('review',1,'t'),('move',2,'t'),('import',3,'t');
            INSERT INTO investigations(revision,dossier,active_digest,imported) VALUES ('r','review','parent','import');
            INSERT INTO proposals VALUES ('id','r','ui','parent','move',10,'open');").unwrap();
        migrate(&conn).unwrap();
        let count:i64=conn.query_row("SELECT count(*) FROM investigations JOIN proposals USING(revision,file)
            WHERE revision='r' AND file='' AND active_digest=parent AND proposal='move' AND state='open'
            AND imported='import' AND focus_sequence=2",[],|row|row.get(0)).unwrap();
        assert_eq!(count, 1);
        assert!(
            !conn
                .prepare("PRAGMA foreign_key_check")
                .unwrap()
                .exists([])
                .unwrap()
        );
    }

    #[test]
    fn upgrade_from_23_removes_import_records_with_or_without_the_table() {
        for present in [true, false] {
            let conn = Connection::open_in_memory().unwrap();
            conn.execute_batch(
                "CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
                INSERT INTO meta VALUES ('schema_version', '23');",
            )
            .unwrap();
            for sql in &migrations()[..23] {
                conn.execute_batch(sql).unwrap();
            }
            if !present {
                conn.execute_batch("DROP TABLE IF EXISTS wb_import_records;")
                    .unwrap();
            } else {
                conn.execute_batch(
                    "CREATE TABLE IF NOT EXISTS wb_import_records(id TEXT PRIMARY KEY);",
                )
                .unwrap();
            }
            conn.execute_batch("ALTER TABLE conversations ADD COLUMN obsolete_folder TEXT;
                INSERT INTO conversations VALUES ('request',NULL,'/profile','session','1','2','Example','/old');").unwrap();
            migrate(&conn).unwrap();
            let title: String = conn.query_row("SELECT title FROM conversations WHERE request_id='request' AND session_id='session' AND gateway_profile='/profile'", [], |row| row.get(0)).unwrap();
            assert_eq!(title, "Example");
            assert_eq!(
                conn.prepare("SELECT * FROM conversations")
                    .unwrap()
                    .column_count(),
                9
            );
            assert_eq!(
                conn.query_row(
                    "SELECT harness FROM conversations WHERE request_id='request'",
                    [],
                    |r| r.get::<_, String>(0)
                )
                .unwrap(),
                "hermes"
            );
            assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
            assert!(!conn.table_exists(None, "wb_import_records").unwrap());
        }
    }

    #[test]
    fn migration_drops_the_retired_permission_tables() {
        let dir = std::env::temp_dir().join(format!("studio-legacy-drop-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("service.db");
        {
            // Migrate up to the rename, as a database from before the drop.
            let conn = Connection::open(&db).unwrap();
            let applied = 22;
            for sql in &migrations()[..applied] {
                conn.execute_batch(sql).unwrap();
            }
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO meta (key, value) VALUES ('schema_version', ?1)",
                [applied.to_string()],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO projects(id, name, data_dir, created_at)
                 VALUES ('p', 'Dispatch', 'dispatch', '1')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO legacy_agent_grants(id, project, scope, created_at)
                 VALUES ('g', 'p', 'catalog', '2')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO legacy_agent_requests(id, grant_id, op, args, text, status, created_at)
                 VALUES ('r', 'g', 'workbench.export', '{}', 'Export?', 'pending', '3')",
                [],
            )
            .unwrap();
            conn.execute_batch("CREATE TABLE wb_road_grants (key TEXT PRIMARY KEY, dataset TEXT NOT NULL, granted_at TEXT NOT NULL);
                                INSERT INTO wb_road_grants VALUES ('old','dataset','1');").unwrap();
        }
        {
            let conn = open(&db).unwrap();
            for table in [
                "legacy_agent_requests",
                "legacy_agent_grants",
                "wb_road_grants",
                "wb_import_records",
                "wb_imports",
            ] {
                let gone: bool = conn
                    .query_row(
                        "SELECT NOT EXISTS(SELECT 1 FROM sqlite_schema
                          WHERE type='table' AND name=?1)",
                        [table],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert!(gone, "{table} survived the migration");
            }
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
