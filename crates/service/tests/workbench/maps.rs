use super::*;
use std::fs;

const MILAN: &str = "45.3345_9.0268_45.6008_9.3499.json";
const TURIN: &str = "44.8751_7.1076_45.8869_7.9297.json";

#[test]
fn cleanup_is_scoped_confirmed_and_survives_restart() {
    let mut f = fixture("map-cleanup");
    let milan = f.first_demo_dataset("pickup-delivery-routing");
    let turin = f.first_demo_dataset("field-service-routing");

    let root = f.dir.join("roads");
    fs::create_dir_all(root.join("tiles")).unwrap();
    let cycle = MILAN.replace(".json", "~bike.json");
    for (name, size) in [
        (MILAN, 11),
        (TURIN, 17),
        (&cycle, 21),
        ("tiles/3-2-1.png", 7),
        ("download.part", 3),
        ("cache.lock", 0),
    ] {
        fs::write(root.join(name), vec![0; size]).unwrap();
    }
    let maps = f.call("scan", "settings.maps", json!({}));
    assert_eq!(maps["bytes"], 59);
    assert_eq!(maps["networks"], 49);
    assert_eq!(maps["tiles"], 7);
    assert_eq!(maps["leftovers"], 3);
    assert_eq!(maps["files"], 5);
    let network = maps["areas"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == MILAN)
        .unwrap();
    assert_eq!(network["datasets"].as_array().unwrap().len(), 1);
    f.call(
        "off",
        "settings.set",
        json!({"key":"network.offline","value":true}),
    );
    let refuse = |f: &mut Fixture, key: &str, op: &str, args: Value| {
        let v = f.service.dispatch(&cmd(key, op, args));
        assert_eq!(v["ok"], false, "{v}");
        v
    };
    refuse(
        &mut f,
        "bad",
        "settings.map_validate",
        json!({"dataset":milan}),
    );
    refuse(
        &mut f,
        "blocked",
        "settings.map_download",
        json!({"dataset":milan}),
    );
    refuse(&mut f, "unsafe", "settings.roads_clear", json!({}));
    let preview = f.call("p", "settings.map_preview", json!({"name":MILAN}));
    f.call(
        "pin",
        "settings.map_keep",
        json!({"name":MILAN,"keep":true}),
    );
    refuse(
        &mut f,
        "pinned",
        "settings.roads_clear",
        json!({"name":MILAN,"confirm":preview["token"]}),
    );
    let preview = f.call("p", "settings.map_preview", json!({"name":"tiles"}));
    fs::write(root.join("tiles/3-2-1.png"), b"different").unwrap();
    assert_eq!(
        refuse(
            &mut f,
            "old",
            "settings.roads_clear",
            json!({"name":"tiles","confirm":preview["token"]})
        )["code"],
        "stale"
    );
    for name in ["tiles", TURIN] {
        let p = f.call("p", "settings.map_preview", json!({"name":name}));
        let receipt = f.call(
            name,
            "settings.roads_clear",
            json!({"name":name,"confirm":p["token"]}),
        );
        assert_eq!(p["bytes"], receipt["bytes"]);
        assert!(root.join(&cycle).exists());
    }
    f.call("cap", "settings.map_limit", json!({"bytes":14}));
    let p = f.call("p", "settings.map_preview", json!({"name":"limit"}));
    assert_eq!(p["bytes"], 21);
    f.call(
        "clean",
        "settings.roads_clear",
        json!({"name":"limit","confirm":p["token"]}),
    );
    f.service = Service::open(&f.dir).unwrap();
    let maps = f.call("scan", "settings.maps", json!({}));
    assert_eq!(maps["bytes"], 14);
    assert_eq!(maps["reclaimable"], 0);
    assert_eq!(maps["areas"][0]["kept"], true);
    assert_eq!(maps["online"], false);
    assert_eq!(
        maps["datasets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["id"] == turin)
            .unwrap()["missing"],
        json!(["car"])
    );
    assert_eq!(fs::read(root.join(MILAN)).unwrap(), vec![0; 11]);
}

#[test]
#[ignore = "make acceptance: download and validate the two pinned road networks"]
fn retained_area_routes_after_an_offline_restart() {
    let mut f = fixture("map-offline");
    let milan = f.first_demo_dataset("pickup-delivery-routing");
    let turin = f.first_demo_dataset("field-service-routing");
    let root = f.dir.join("roads");
    copy_networks(&map_cache(), &root);
    let wait = |f: &mut Fixture| {
        let start = Instant::now();
        loop {
            let v = f.call("progress", "settings.map_progress", json!({}));
            if v["job"]["active"] == false {
                break v["job"].clone();
            }
            assert!(start.elapsed().as_secs() < 600);
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    for (dataset, name) in [(&milan, MILAN), (&turin, TURIN)] {
        if !root.join(name).exists() {
            f.call(name, "settings.map_download", json!({"dataset":dataset}));
            let job = wait(&mut f);
            assert_eq!(job["phase"], "Roads installed", "{job}");
        }
    }
    f.call(
        "copy",
        "workbench.dataset_patch",
        json!({"dataset":milan,"operations":[],"name":"Milan copy"}),
    );
    let inventory = f.call("scan", "settings.maps", json!({}));
    let network = inventory["areas"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == MILAN)
        .unwrap();
    assert_eq!(network["datasets"].as_array().unwrap().len(), 2);
    let before = fs::metadata(root.join(MILAN)).unwrap().modified().unwrap();
    let job = f.call("refresh", "settings.map_download", json!({"dataset":milan}));
    let preview = f.call("p", "settings.map_preview", json!({"name":MILAN}));
    assert_eq!(
        f.service.dispatch(&cmd(
            "busy",
            "settings.roads_clear",
            json!({"name":MILAN,"confirm":preview["token"]})
        ))["code"],
        "busy"
    );
    f.call("cancel", "settings.map_cancel", json!({"id":job["id"]}));
    assert_eq!(wait(&mut f)["phase"], "Download cancelled");
    assert_eq!(
        fs::metadata(root.join(MILAN)).unwrap().modified().unwrap(),
        before
    );
    let run = f.call("ev", "workbench.evaluate", json!({"dataset":milan}))["run"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let before = f.wait_finished(&run, Duration::from_secs(300));
    assert_eq!(before["status"], "completed");
    f.call(
        "pin",
        "settings.map_keep",
        json!({"name":MILAN,"keep":true}),
    );
    let p = f.call("p", "settings.map_preview", json!({"name":TURIN}));
    f.call(
        "remove",
        "settings.roads_clear",
        json!({"name":TURIN,"confirm":p["token"]}),
    );
    f.call(
        "off",
        "settings.set",
        json!({"key":"network.offline","value":true}),
    );
    f.service = Service::open(&f.dir).unwrap();
    f.call("offline", "settings.map_validate", json!({"dataset":milan}));
    f.call("view", "workbench.view", json!({"run":run}));
    let after = f.call("saved", "workbench.run", json!({"run":run}));
    assert_eq!(after["run"]["plan_digest"], before["plan_digest"]);
    assert_eq!(
        f.call("removed", "workbench.roads", json!({"dataset":turin}))["roads"]["blocked"],
        "offline"
    );
}
