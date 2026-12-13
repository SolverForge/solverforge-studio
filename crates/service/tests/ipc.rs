//! The service endpoint on every platform: one round trip, both ends see the
//! same user, and a second service cannot claim a live endpoint.

use std::io::{BufRead, BufReader, Write};
use studio_service::ipc;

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
