//! The service endpoint on every platform: one round trip, both ends see the
//! same user, and a second service cannot claim a live endpoint.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use studio_service::{client, ipc};

#[test]
fn empty_reply_names_the_operation() {
    let dir = std::env::temp_dir().join(studio_project::RequestId::generate().as_str());
    std::fs::create_dir_all(&dir).unwrap();
    let endpoint = dir.join("ipc/service.sock");
    let listener = ipc::bind(&endpoint).unwrap();
    let server = std::thread::spawn(move || {
        let mut line = String::new();
        let stream = listener.accept().unwrap();
        assert!(BufReader::new(stream).read_line(&mut line).unwrap() > 0);
    });
    let error = client::call(&endpoint, &serde_json::json!({"op":"workbench.view"})).unwrap_err();
    server.join().unwrap();
    assert_eq!(error.kind(), std::io::ErrorKind::UnexpectedEof);
    assert!(
        error
            .to_string()
            .contains("closed the connection without replying to workbench.view")
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn endpoint_roundtrip_owner_check_and_single_claim() {
    let dir = std::env::temp_dir().join(format!("studio-ipc-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    let endpoint = dir.join("ipc").join("service.sock");
    let listener = ipc::bind(&endpoint).unwrap();
    assert!(ipc::exists(&endpoint));

    let endpoint_for_test = endpoint.clone();
    let server = std::thread::spawn(move || {
        // A refused second bind probes the endpoint with a real connect,
        // which leaves a silent connection in the queue. The server must
        // shed it (idle timeout) and still serve the real client.
        for _ in 0..3 {
            let stream = listener.accept().unwrap();
            // The probe may already be closed; macOS then refuses socket
            // options on it with EINVAL. Such a connection is shed too.
            let Ok(owner) = ipc::peer_is_owner(&stream) else {
                continue;
            };
            assert!(owner, "server sees its own user");
            if ipc::set_timeouts(&stream, std::time::Duration::from_secs(2)).is_err() {
                continue;
            }
            let mut writer = stream.try_clone().unwrap();
            let mut line = String::new();
            match BufReader::new(stream).read_line(&mut line) {
                Ok(0) | Err(_) => continue,
                Ok(_) => {}
            }
            writer.write_all(format!("echo {line}").as_bytes()).unwrap();
            writer.flush().unwrap();
            return;
        }
        panic!("no real client within three connections");
    });

    // A live endpoint must not be claimed twice. The refusal probe leaves a
    // silent connection in the queue; the server sheds it above.
    assert!(
        ipc::bind(&endpoint).is_err(),
        "a live endpoint must not be claimed twice"
    );

    let mut client = ipc::connect(&endpoint_for_test).unwrap();
    assert!(
        ipc::peer_is_owner(&client).unwrap(),
        "client sees its own user"
    );
    ipc::set_timeouts(&client, std::time::Duration::from_secs(5)).unwrap();
    client.write_all(b"ping\n").unwrap();
    let mut reply = String::new();
    BufReader::new(&mut client)
        .read_line(&mut reply)
        .expect("server replied");
    assert_eq!(reply, "echo ping\n");
    server.join().unwrap();
    std::fs::remove_dir_all(&dir).ok();
}

/// A data directory deeper than a Unix socket path allows still gets a
/// service: its socket moves to a short digest-named path of our own.
#[test]
fn a_deep_data_directory_still_gets_a_service() {
    let data = std::env::temp_dir()
        .join(format!("studio-deep-{}", std::process::id()))
        .join("a-data-directory-deep-enough-that-its-socket-path-would-not-fit-in-sun-path");
    std::fs::remove_dir_all(data.parent().unwrap()).ok();
    let endpoint = ipc::endpoint(&data);
    // Windows maps any endpoint path to a fixed-length pipe name.
    #[cfg(unix)]
    assert!(endpoint.as_os_str().len() < 104, "{}", endpoint.display());
    drop(start_service(&data, &endpoint));
    std::fs::remove_dir_all(data.parent().unwrap()).ok();
    if endpoint.parent() != Some(&data.join("ipc")) {
        std::fs::remove_dir_all(endpoint.parent().unwrap()).ok();
    }
}

struct Server(std::process::Child);

impl Drop for Server {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().unwrap();
    }
}

fn start_service(data: &Path, endpoint: &Path) -> Server {
    let server = Server(
        std::process::Command::new(env!("CARGO_BIN_EXE_studio-service"))
            .arg("--data-dir")
            .arg(data)
            .arg("--socket")
            .arg(endpoint)
            .spawn()
            .unwrap(),
    );
    let start = std::time::Instant::now();
    let build = loop {
        if let Some(build) = studio_service::server::probe(endpoint) {
            break build;
        }
        assert!(
            start.elapsed().as_secs() < 10,
            "no service on {}",
            endpoint.display()
        );
        std::thread::sleep(std::time::Duration::from_millis(40));
    };
    assert_eq!(build, studio_service::server::BUILD);
    server
}

/// A separate IPC client exits immediately after admission. The service must
/// still own the engine and a reconnect must see the same run, even on retry.
#[cfg(target_os = "linux")]
#[test]
fn solve_outlives_client_and_queue_recovers_after_engine_kill() {
    use serde_json::json;
    use std::time::{Duration, Instant};
    const CHILD: &str = "STUDIO_IPC_SOLVE_FIXTURE";
    let child = std::env::var_os(CHILD);
    let data = child
        .as_ref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::env::temp_dir().join(format!("worker-{}", studio_project::RequestId::generate()))
        });
    let endpoint = ipc::endpoint(&data);
    let call = |id: &str, op: &str, args: serde_json::Value| {
        let reply = client::call(
            &endpoint,
            &json!({"v":1,"actor":"ui","op":op,"id":id,"args":args}),
        )
        .unwrap();
        assert_eq!(reply["ok"], true, "{reply}");
        reply
    };
    let submit = |id: &str| {
        let card = call(
            "card",
            "workbench.model",
            json!({"model":"employee-scheduling"}),
        );
        let reply = call(
            id,
            "workbench.solve",
            json!({"dataset":card["model"]["datasets"][0]["id"],"overrides":{"solve":{"seconds":30}}}),
        );
        reply["run"]["id"].as_str().unwrap().to_owned()
    };
    let receipt = data.join("admission");
    if child.is_some() {
        std::fs::write(receipt, submit("first")).unwrap();
        return;
    }
    let server = start_service(&data, &endpoint);
    assert!(
        std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "solve_outlives_client_and_queue_recovers_after_engine_kill"
            ])
            .env(CHILD, &data)
            .status()
            .unwrap()
            .success()
    );
    let first = std::fs::read_to_string(receipt).unwrap();
    assert_eq!(submit("first"), first);
    let wait = |id: &str, status: &str| {
        let start = Instant::now();
        loop {
            let reply = call("read", "workbench.run", json!({"run":id}));
            let run = &reply["run"];
            if run["status"] == status && run["points"].as_array().is_some_and(|p| !p.is_empty()) {
                return reply;
            }
            assert!(
                matches!(run["status"].as_str(), Some("queued" | "solving"))
                    && start.elapsed() < Duration::from_secs(60),
                "{id}: {} {:?}",
                run["status"],
                run["error"]
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    wait(&first, "solving");
    let pid = server.0.id();
    let engine = Path::new(env!("CARGO_BIN_EXE_studio-service"))
        .with_file_name("solverforge-workbench")
        .canonicalize()
        .unwrap();
    let mut workers = Vec::new();
    for task in std::fs::read_dir(format!("/proc/{pid}/task"))
        .unwrap()
        .flatten()
    {
        let children = std::fs::read_to_string(task.path().join("children")).unwrap_or_default();
        for id in children.split_whitespace() {
            if std::fs::read_link(format!("/proc/{id}/exe")).is_ok_and(|exe| exe == engine) {
                workers.push(id.parse::<i32>().unwrap());
            }
        }
    }
    assert_eq!(workers.len(), 1);
    // SAFETY: the isolated service owns this one active stock engine.
    assert_eq!(unsafe { libc::kill(workers[0], libc::SIGKILL) }, 0);
    let failed = wait(&first, "failed");
    assert_eq!(failed["run"]["error"]["code"], "engine_failed");
    let second = submit("next");
    wait(&second, "solving");
    call("stop", "workbench.cancel", json!({"run":second}));
    let stopped = wait(&second, "incomplete");
    assert!(stopped["run"]["plan_digest"].is_string());
    drop(server);
    let reopened = start_service(&data, &endpoint);
    assert_eq!(
        wait(&second, "incomplete")["run"]["plan_digest"],
        stopped["run"]["plan_digest"]
    );
    assert_eq!(
        wait(&first, "failed")["run"]["points"],
        failed["run"]["points"]
    );
    drop(reopened);
    std::fs::remove_dir_all(data).unwrap();
}

#[test]
fn long_solve_uses_the_captured_folder_and_replays_its_receipt() {
    use serde_json::json;
    let data =
        std::env::temp_dir().join(format!("studio-{}", studio_project::RequestId::generate()));
    let endpoint = ipc::endpoint(&data);
    let server = start_service(&data, &endpoint);
    let folder = data.join("projects/managed/bakery");
    std::fs::create_dir_all(&folder).unwrap();
    let open = |id: &str| {
        client::call(
            &endpoint,
            &json!({"v":1,"actor":"ui","op":"project.open_folder","id":id,"args":{"path":folder}}),
        )
        .unwrap()
    };
    let before = open("empty");
    std::fs::write(
        folder.join("load.lp"),
        include_bytes!("../../../samples/van-loading/load.lp"),
    )
    .unwrap();
    std::fs::write(folder.join("load.lp.sol"), "a2 0\na3 1\nb2 1\nb3 0").unwrap();
    let after = open("refresh");
    assert_eq!(after["ok"], true, "{after}");
    assert_eq!(before["project"]["id"], after["project"]["id"]);
    assert_ne!(before["revision"]["id"], after["revision"]["id"]);
    assert_eq!(after["revision"]["id"], open("unchanged")["revision"]["id"]);
    let command = json!({"v":1,"actor":"ui","op":"formulation.review","id":"solve",
        "project":after["project"]["id"],"expected_revision":after["revision"]["id"],
        "args":{"file":"load.lp","mode":"original","limits":{"milliseconds":60000}}});
    let response = client::call(&endpoint, &command).unwrap();
    assert_eq!(response["report"]["objective"], 6., "{response}");
    assert!(response["solution_digest"].is_string());
    assert_eq!(response, client::call(&endpoint, &command).unwrap());
    drop(server);
    std::fs::remove_dir_all(data).unwrap();
}
#[test]
fn lost_snapshot_reply_after_service_kill_cannot_roll_back_a_newer_revision() {
    use serde_json::json;
    let data =
        std::env::temp_dir().join(format!("studio-{}", studio_project::RequestId::generate()));
    let endpoint = ipc::endpoint(&data);
    let server = start_service(&data, &endpoint);
    let open = |id: &str, source: &str| {
        json!({"v":1,"actor":"ui","op":"project.open","id":id,
        "args":{"path":data,"files":{"load.lp":source,"load.lp.mapping.json":include_str!("../../../samples/van-loading/load.lp.mapping.json")}}})
    };
    let source = include_str!("../../../samples/van-loading/load.lp");
    let first = open("first", source);
    let call = |cmd: &serde_json::Value| client::call(&endpoint, cmd).unwrap();
    // Read only the first byte: the service committed but no usable receipt reached the client.
    let mut stream = ipc::connect(&endpoint).unwrap();
    ipc::set_timeouts(&stream, std::time::Duration::from_secs(5)).unwrap();
    writeln!(stream, "{first}").unwrap();
    stream.flush().unwrap();
    std::io::Read::read_exact(&mut stream, &mut [0u8; 1]).unwrap();
    drop(stream);
    drop(server);

    let restarted = start_service(&data, &endpoint);
    let changed = source.replace("9 a2", "8 a2");
    let newer = call(&open("second", &changed));
    assert_eq!(newer["ok"], true, "{newer}");
    let recovered = call(&first);
    assert_eq!(recovered["dispatch_case"], true);
    assert_eq!(recovered["project"], newer["project"]);
    assert_ne!(recovered["revision"]["digest"], newer["revision"]["digest"]);
    assert_eq!(call(&open("first", &changed))["code"], "conflict");
    assert_eq!(
        call(&open("reopen", &changed))["revision"],
        newer["revision"]
    );
    let replay = |cursor| {
        call(
            &json!({"v":1,"actor":"ui","op":"events.replay","id":"replay",
        "project":recovered["project"]["id"],"args":{"job":recovered["job"],"attempt":1,"cursor":cursor}}),
        )
    };
    let history = replay(0);
    assert_eq!(history["cursor"], 1);
    assert_eq!(
        history["events"][0]["payload_ref"],
        recovered["revision"]["digest"]
    );
    assert_eq!(replay(1)["events"], json!([]));
    assert_eq!(replay(2)["code"], "event_gap");
    drop(restarted);
    std::fs::remove_dir_all(&data).unwrap();
    #[cfg(unix)]
    if !endpoint.starts_with(&data) {
        std::fs::remove_dir_all(endpoint.parent().unwrap()).unwrap();
    }
}
