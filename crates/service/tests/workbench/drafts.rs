//! An unsaved run: kept by the service, resolved like any submission, and
//! turned into a run exactly once.
use super::{cmd, code, fixture};
use serde_json::{Value, json};
use std::time::Duration;

const MODEL: &str = "employee-scheduling";

/// Two distinguishable rosters, a profile of the reader's own and a solved Monday.
fn monday(f: &mut super::Fixture) -> (String, String, String, Value) {
    let demo = f.first_demo_dataset(MODEL);
    let mut copy = |key: &str, name: &str| {
        f.call(
            key,
            "workbench.dataset_patch",
            json!({"dataset":demo,"operations":[],"name":name}),
        )["dataset"]["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let (monday, tuesday) = (copy("mon", "Monday"), copy("tue", "Tuesday"));
    let profile = f.call(
        "profile",
        "workbench.profile_save",
        json!({"model":MODEL,"name":"Night cover","copy_from":"Standard","settings":{"solve":{"seconds":30}}}),
    )["profile"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let run = f.call(
        "monday-run",
        "workbench.solve",
        json!({"dataset":monday,"profile":profile,"overrides":{"solve":{"seconds":3}}}),
    )["run"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let run = checked(f, &run);
    assert_eq!(run["status"], "completed");
    (monday, tuesday, profile, run)
}

/// The run once its independent check has answered too.
fn checked(f: &mut super::Fixture, run: &str) -> Value {
    loop {
        let view = f.wait_finished(run, Duration::from_secs(60));
        if view["check_pending"] != true {
            return view;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn fields(draft: &Value) -> Vec<&str> {
    draft["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|change| change["field"].as_str().unwrap())
        .collect()
}

#[test]
fn repeating_a_run_on_another_input_keeps_everything_else_and_the_original() {
    let mut f = fixture("draft-repeat");
    let (monday, tuesday, profile, run) = monday(&mut f);
    // The shared profile moves on after Monday.
    f.call(
        "edit",
        "workbench.profile_save",
        json!({"model":MODEL,"profile":profile,"name":"Night cover","expected_revision":1,"settings":{"solve":{"seconds":90}}}),
    );
    let draft = f.call(
        "repeat",
        "workbench.draft_save",
        json!({"from_run":run["id"]}),
    )["draft"]
        .clone();
    assert_eq!(draft["dataset"], json!(monday));
    assert_eq!(fields(&draft), Vec::<&str>::new(), "{draft}");
    assert_eq!(draft["preview"]["profile_revision"], 1);

    let draft = f.call(
        "retarget",
        "workbench.draft_save",
        json!({"draft":draft["id"],"expected_edit":draft["edit_token"],"dataset":tuesday}),
    )["draft"]
        .clone();
    assert_eq!(fields(&draft), ["input"], "{draft}");
    assert_eq!(draft["changes"][0]["from"], "Monday");
    assert_eq!(draft["changes"][0]["to"], "Tuesday");
    assert_eq!(draft["preview"]["settings"]["solve"]["seconds"], 3);

    // Another profile is named, and leaves the version it no longer needs.
    let other = f.call(
        "other-profile",
        "workbench.draft_save",
        json!({"draft":draft["id"],"expected_edit":draft["edit_token"],"profile":"Standard"}),
    )["draft"]
        .clone();
    let named = other["changes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|change| change["field"] == "profile")
        .unwrap();
    assert_eq!(named["from"], "Night cover");
    assert_eq!(named["to"], "Standard");
    let draft = f.call(
        "back",
        "workbench.draft_save",
        json!({"draft":draft["id"],"expected_edit":other["edit_token"],"profile":profile,"profile_revision":1}),
    )["draft"]
        .clone();
    assert_eq!(fields(&draft), ["input"], "{draft}");

    // Looking elsewhere never touches it.
    f.call("look", "workbench.run", json!({"run":run["id"]}));
    let listed = f.call("list", "workbench.drafts", json!({}))["drafts"].clone();
    assert_eq!(listed, json!([draft]));

    let submit = json!({"draft":draft["id"],"preview_token":draft["preview"]["preview_token"]});
    let queued = f.call("go", "workbench.draft_submit", submit.clone())["run"].clone();
    let finished = f.wait_finished(queued["id"].as_str().unwrap(), Duration::from_secs(60));
    assert_eq!(finished["dataset"], json!(tuesday));
    for key in ["profile", "build_digest", "overrides"] {
        assert_eq!(finished[key], run[key], "{key}");
    }
    assert_eq!(finished["config"]["profile_revision"], 1);
    assert_eq!(finished["config"]["solve"], run["config"]["solve"]);
    let after = f.call(
        "monday-after",
        "workbench.run",
        json!({"run":run["id"],"max_matches":3}),
    )["run"]
        .clone();
    assert!(after == run, "Monday's record changed");

    // The draft became that run. A second submission has nothing to start.
    assert_eq!(
        f.call("empty", "workbench.drafts", json!({}))["drafts"],
        json!([])
    );
    let again = f
        .service
        .dispatch(&cmd("again", "workbench.draft_submit", submit));
    assert_eq!(code(&again), "unknown_draft");
    assert_eq!(
        f.call("runs", "workbench.runs", json!({}))["runs"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn a_draft_starts_from_either_choice_and_says_what_is_missing() {
    let mut f = fixture("draft-either");
    let dataset = f.first_demo_dataset(MODEL);
    let empty = f.call("new", "workbench.draft_save", json!({}))["draft"].clone();
    assert_eq!(empty["blocked"]["code"], "input_required");
    assert!(empty["preview"].is_null());

    let model = f.call(
        "model-first",
        "workbench.draft_save",
        json!({"model":MODEL}),
    )["draft"]
        .clone();
    assert_eq!(model["model"], MODEL);
    assert_eq!(model["dataset"], Value::Null, "never the only input");
    assert_eq!(model["blocked"]["code"], "input_required");

    let data = f.call(
        "data-first",
        "workbench.draft_save",
        json!({"dataset":dataset}),
    )["draft"]
        .clone();
    assert_eq!(data["blocked"], Value::Null);
    assert_eq!(data["preview"]["model"], MODEL);
    let refused = f.service.dispatch(&cmd(
        "mismatch",
        "workbench.draft_save",
        json!({"draft":data["id"],"expected_edit":data["edit_token"],"model":"task-scheduling"}),
    ));
    assert_eq!(refused["ok"], true, "{refused}");
    assert_eq!(refused["draft"]["blocked"]["code"], "incompatible_versions");
    let submitted = f.service.dispatch(&cmd(
        "blocked",
        "workbench.draft_submit",
        json!({"draft":data["id"],"preview_token":data["preview"]["preview_token"]}),
    ));
    assert_eq!(code(&submitted), "incompatible_versions");
    assert_eq!(
        f.call("runs", "workbench.runs", json!({}))["runs"],
        json!([])
    );
}

#[test]
fn a_draft_refuses_a_stale_preview_and_a_concurrent_edit_and_survives_reopening() {
    let mut f = fixture("draft-stale");
    let dataset = f.first_demo_dataset(MODEL);
    let draft = f.call(
        "new",
        "workbench.draft_save",
        json!({"dataset":dataset,"overrides":{"solve":{"seconds":3}}}),
    )["draft"]
        .clone();
    let edit = json!({"draft":draft["id"],"expected_edit":draft["edit_token"],"overrides":{"solve":{"seconds":4}}});
    let edited = f.call("edit", "workbench.draft_save", edit.clone())["draft"].clone();
    let stale = f
        .service
        .dispatch(&cmd("edit-2", "workbench.draft_save", edit));
    assert_eq!(code(&stale), "stale");
    let early = f.service.dispatch(&cmd(
        "early",
        "workbench.draft_submit",
        json!({"draft":draft["id"],"preview_token":draft["preview"]["preview_token"]}),
    ));
    assert_eq!(code(&early), "stale_preview");

    f.service = studio_service::dispatch::Service::open(&f.dir).unwrap();
    assert_eq!(
        f.call("reopened", "workbench.drafts", json!({}))["drafts"],
        json!([edited])
    );
    f.call(
        "discard",
        "workbench.draft_delete",
        json!({"draft":edited["id"]}),
    );
    assert_eq!(
        f.call("none", "workbench.drafts", json!({}))["drafts"],
        json!([])
    );
}

#[test]
fn a_frozen_date_does_not_follow_a_draft_to_another_input() {
    let mut f = fixture("draft-freeze");
    let demo = f.first_demo_dataset(MODEL);
    let other = f.call(
        "copy",
        "workbench.dataset_patch",
        json!({"dataset":demo,"operations":[],"name":"Tuesday"}),
    )["dataset"]["id"]
        .clone();
    let run = f.call(
        "run",
        "workbench.evaluate",
        json!({"dataset":demo,"overrides":{"solve":{"freeze_before":"2027-03-02T00:00","seconds":3}}}),
    )["run"]
        .clone();
    let draft = f.call(
        "repeat",
        "workbench.draft_save",
        json!({"from_run":run["id"]}),
    )["draft"]
        .clone();
    assert_eq!(draft["evaluate"], true);
    assert_eq!(
        draft["overrides"]["solve"]["freeze_before"],
        "2027-03-02T00:00"
    );
    let moved = f.call(
        "move",
        "workbench.draft_save",
        json!({"draft":draft["id"],"expected_edit":draft["edit_token"],"dataset":other}),
    )["draft"]
        .clone();
    assert_eq!(moved["overrides"]["solve"]["seconds"], 3);
    assert_eq!(moved["overrides"]["solve"]["freeze_before"], Value::Null);
    let frozen = moved["changes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|change| change["field"] == "freeze_before")
        .unwrap();
    assert_eq!(frozen["from"], "2027-03-02T00:00");
    assert_eq!(frozen["to"], Value::Null);
}

#[test]
fn a_file_finds_the_models_that_read_it() {
    let mut f = fixture("readers");
    let dataset = f.first_demo_dataset(MODEL);
    let plan = f.call(
        "plan",
        "workbench.dataset",
        json!({"dataset":dataset,"include_plan":true}),
    )["dataset"]["plan"]
        .clone();
    let found = f.call("find", "workbench.dataset_check", json!({"plan":plan}));
    let readers: Vec<&str> = found["readers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["model"].as_str().unwrap())
        .collect();
    assert_eq!(readers, [MODEL], "{found}");
    assert!(found["readers"][0]["check_digest"].is_string());
    let saved = f.call(
        "save",
        "workbench.dataset_create",
        json!({"model":MODEL,"plan":plan,"check_digest":found["readers"][0]["check_digest"]}),
    );
    assert_eq!(saved["dataset"]["model_id"], MODEL);

    let nothing = f.call(
        "nothing",
        "workbench.dataset_check",
        json!({"plan":{"unrelated":[1,2,3]}}),
    );
    assert_eq!(nothing["readers"], json!([]), "{nothing}");
    assert_eq!(
        nothing["refused"].as_array().unwrap().len(),
        super::MODELS.len()
    );
}

#[test]
fn an_input_and_an_optimizer_each_list_what_fits_them() {
    let mut f = fixture("compatible");
    let dataset = f.first_demo_dataset(MODEL);
    let forward = f.call(
        "by-input",
        "workbench.compatible",
        json!({"dataset":dataset}),
    );
    let versions = forward["versions"].as_array().unwrap();
    assert!(!versions.is_empty());
    assert!(versions.iter().all(|v| v["version"]["model"] == MODEL));
    let back = f.call(
        "by-optimizer",
        "workbench.compatible",
        json!({"model":MODEL}),
    );
    assert!(
        back["datasets"]
            .as_array()
            .unwrap()
            .contains(&json!(dataset))
    );
    assert!(
        !f.call(
            "other",
            "workbench.compatible",
            json!({"model":"task-scheduling"})
        )["datasets"]
            .as_array()
            .unwrap()
            .contains(&json!(dataset))
    );
}
