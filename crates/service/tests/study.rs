use serde_json::{Value, json};
use studio_project::{ProjectId, RequestId, RevisionId};
use studio_service::dispatch::{Command, Service};

#[test]
fn only_the_reviewed_matrix_survives_reopen() {
    let root = std::env::temp_dir().join(RequestId::generate().as_str());
    let mut service = Service::open(&root).unwrap();
    use sha2::{Digest, Sha256};
    let mut draft = json!({"hypothesis":"Removing ruin improves median distance","family":"routing","baseline":"stock","competitor":"other","judge":"check","variants":["lean"],"versions":{"stock":"a".repeat(64),"other":"b".repeat(64),"check":"c".repeat(64),"lean":"d".repeat(64)},"seeds":[17,29,43,61,83],"training":["train.study.vrp"],"protected":["guard.study.vrp"],"files":[],"holdout":["e".repeat(64)],"custodian":"separate operator","budget":{"wall_ms":300000,"cpu_ms":300000,"trial_ms":5000,"threads":1,"memory_mib":512,"disk_mib":100,"model_calls":0,"tool_calls":0}});
    let sealed = "private case";
    draft["holdout"][0] = json!(format!("{:x}", Sha256::digest(sealed)));
    let opened=service.dispatch(&Command{v:1,id:"open".into(),actor:"ui".into(),op:"project.open".into(),project:None,expected_revision:None,args:json!({"path":root.join("routing"),"files":{"experiment.study.json":draft.to_string(),"train.study.vrp":"train","guard.study.vrp":"guard"}})});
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
    let sources = request("study.sources", json!({}));
    let legacy = draft.clone();
    draft.as_object_mut().unwrap().remove("custodian");
    let limits = draft["budget"].as_object_mut().unwrap();
    limits.remove("model_calls");
    limits.remove("tool_calls");
    assert_eq!(service.dispatch(&sources)["draft"], draft);
    let preview = service.dispatch(&request("study.preview", json!({"contract":draft})));
    let mut previous = legacy;
    previous["budget"]["model_calls"] = json!(7);
    previous["budget"]["tool_calls"] = json!(100);
    assert_eq!(
        service.dispatch(&request("study.preview", json!({"contract":previous}))),
        preview
    );
    let study = &preview["study"];
    assert_eq!(study["trials"], 45, "{preview}");
    assert_eq!(study["matrix"].as_array().unwrap().len(), 30);
    assert_eq!(study["matrix"][3]["arm"], "other");
    assert_eq!(preview["capacity"]["input_bytes"], 10);
    assert_eq!(preview["capacity"]["full_trials"], 45);
    #[cfg(target_os = "linux")]
    {
        let capacity = &preview["capacity"];
        let reserved = capacity["journal_reserve_bytes"]
            .as_u64()
            .unwrap_or_default();
        assert!(reserved > 0, "{capacity}");
        assert_eq!(
            capacity["remaining_disk_bytes"].as_u64().unwrap() + reserved + 10,
            100 << 20
        );
    }
    let mut quick = draft.clone();
    for key in ["protected", "holdout", "competitor", "hypothesis", "family"] {
        quick.as_object_mut().unwrap().remove(key);
    }
    quick["versions"].as_object_mut().unwrap().remove("other");
    quick["seeds"] = json!([17]);
    quick["interval"] = json!(false);
    let small = service.dispatch(&request("study.preview", json!({"contract":quick})));
    assert_eq!(small["study"]["trials"], 2, "{small}");
    assert_eq!(small["study"]["sealed_trials"], 0);
    assert_eq!(small["study"]["promotion"]["paired_seeds"], 1);
    assert!(small["study"]["promotion"]["held_out_instance_bootstrap"].is_null());
    let mut guarded = draft.clone();
    guarded["budget"]["watchdog_ms"] = json!(8000);
    guarded["budget"]["cpu_ms"] = json!(11999);
    let guarded = service.dispatch(&request("study.preview", json!({"contract":guarded})));
    assert_eq!(guarded["capacity"]["full_trials"], 1);
    for (field, limit, expected) in [("cpu_ms", 11999, 2), ("wall_ms", 15999, 3)] {
        let mut limited = draft.clone();
        limited["budget"][field] = json!(limit);
        let reply = service.dispatch(&request("study.preview", json!({"contract":limited})));
        assert_eq!(reply["capacity"]["full_trials"], expected, "{reply}");
        assert_eq!(reply["study"]["trials"], 45);
        assert_eq!(reply["capacity"]["limiting_resource"], field);
    }
    let mut invalid = draft.clone();
    invalid["budget"]["disk_mib"] = json!(u64::MAX);
    assert_eq!(
        service.dispatch(&request("study.preview", json!({"contract":invalid})))["code"],
        "invalid_study"
    );
    let mut args = json!({"contract":draft,"review":preview["review"]});
    args["contract"]["budget"]["trial_ms"] = json!(4000);
    assert_eq!(
        service.dispatch(&request("study.freeze", args))["code"],
        "stale_preview"
    );
    let mut exposed = draft.clone();
    exposed["holdout"][0] = study["inputs"]["train.study.vrp"].clone();
    assert_eq!(
        service.dispatch(&request("study.preview", json!({"contract":exposed})))["code"],
        "invalid_study"
    );
    let freeze = request(
        "study.freeze",
        json!({"contract":draft,"review":preview["review"]}),
    );
    let saved = service.dispatch(&freeze);
    assert_eq!(saved["artifact"], preview["review"], "{saved}");
    let path = root.join("archive.json");
    let export = || {
        std::process::Command::new(env!("CARGO_BIN_EXE_studio-service"))
            .args(["export-studies", "--data-dir"])
            .arg(&root)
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
    assert_eq!(archived["studies"][0]["study"], *study);
    assert!(!export().status.success());
    drop(service);
    let mut reopened = Service::open(&root).unwrap();
    assert_eq!(reopened.dispatch(&freeze), saved);
    assert_eq!(reopened.dispatch(&sources)["frozen"]["study"], *study);
    assert_eq!(
        reopened.dispatch(&sources)["frozen"]["capacity"],
        preview["capacity"]
    );
    let exposed_now =
        |service: &mut Service| service.dispatch(&sources)["frozen"]["holdout_exposed"].clone();
    assert_eq!(exposed_now(&mut reopened), false);
    // An interrupted import can leave readable bytes before the database commit.
    let path = root
        .join("artifacts")
        .join(draft["holdout"][0].as_str().unwrap());
    std::fs::write(&path, sealed).unwrap();
    assert_eq!(exposed_now(&mut reopened), true);
    // Importing the same bytes elsewhere invalidates isolation, not open evidence.
    let imported = reopened.dispatch(&Command {
        v: 1,
        id: "other".into(),
        actor: "ui".into(),
        op: "project.open".into(),
        project: None,
        expected_revision: None,
        args: json!({"path":root.join("other"),"files":{"renamed.study.vrp":sealed}}),
    });
    assert_eq!(imported["ok"], true);
    std::fs::remove_file(path).unwrap();
    drop(reopened);
    let mut reopened = Service::open(&root).unwrap();
    let current = reopened.dispatch(&sources);
    assert_eq!(current["frozen"]["study"], *study);
    assert_eq!(current["frozen"]["holdout_exposed"], true);
    let retry = reopened.dispatch(&request("study.preview", json!({"contract":draft})));
    assert_eq!(retry["code"], "invalid_study");
    let again = reopened.dispatch(&request(
        "study.freeze",
        json!({"contract":draft,"review":preview["review"]}),
    ));
    assert_eq!(again["code"], "invalid_study");
    drop(reopened);
    std::fs::remove_dir_all(root).unwrap();
}
