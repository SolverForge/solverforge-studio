//! One bounded, token-authenticated listener for reconnect tests. No model calls.
use super::*;
use crate::{AgentError, Credential, GatewayAddress, SignIn};

fn endpoint() -> (TcpListener, GatewayAddress, std::net::IpAddr) {
    let route = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
    // Route lookup only; no packets sent.
    route.connect("192.0.2.1:9").unwrap();
    let ip = route.local_addr().unwrap().ip();
    assert!(!ip.is_loopback());
    let listener = TcpListener::bind("0.0.0.0:0").unwrap();
    let address = GatewayAddress::parse(&format!(
        "http://{ip}:{}",
        listener.local_addr().unwrap().port()
    ))
    .unwrap();
    (listener, address, ip)
}

#[test]
#[ignore = "make acceptance-gateway: requires a non-loopback IPv4 route"]
fn reconnect_reconciles_admission_and_refuses_changed_owner_or_revoked_token() {
    let project = std::env::current_dir().unwrap();
    for cwd in [None, Some(project.as_path())] {
        reconnect_and_interrupt(cwd);
    }
}

fn reconnect_and_interrupt(cwd: Option<&std::path::Path>) {
    let (listener, address, ip) = endpoint();
    let script = Arc::new(Script::new());
    script.lose_next_queue_reply();
    script.0.lock().unwrap().remote = Some(("profile-a", "token=test%2Bfixture"));
    let owner = script.clone();
    let server = std::thread::spawn(move || {
        let children = Children::default();
        let mut accepted = 0;
        while accepted < 4 {
            let (stream, peer) = listener.accept().unwrap();
            if peer.ip() != ip {
                continue;
            }
            accepted += 1;
            let _ = serve_one(stream, owner.clone(), children.clone());
        }
    });
    let (login, mut gateway) =
        SignIn::verify(address, Credential::new("test+fixture".into()).unwrap()).unwrap();
    let session = gateway.create_session("remote-1", cwd).unwrap();
    let sid = session["session_id"].as_str().unwrap();
    gateway.submit(sid, "one", "same words", &[]).unwrap();
    assert!(matches!(
        gateway.submit(sid, "two", "same words", &[]),
        Err(AgentError::Transport(_))
    ));
    drop(gateway);
    let mut resumed = login.reconnect().unwrap();
    let snapshot = resumed.resume(sid).unwrap();
    assert_eq!(snapshot["pending"][0]["input_id"], "two");
    let mut fences = crate::Fences::new("remote-stop");
    fences.snapshot(sid, &snapshot);
    let stop = fences.interrupt(sid).unwrap();
    let first = resumed.call("session.interrupt", stop.clone()).unwrap();
    assert_eq!(first["status"], "interrupted");
    let again = resumed.call("session.interrupt", stop).unwrap();
    assert_eq!(again["status"], "not_interrupted");
    let end = resumed.next_event(Duration::from_secs(2)).unwrap().unwrap();
    assert_eq!(end.session_id, sid);
    assert_eq!(end.kind, "message.complete");
    assert_eq!(end.payload["status"], "interrupted");
    assert!(
        resumed
            .next_event(Duration::from_millis(150))
            .unwrap()
            .is_none()
    );
    let after = resumed.resume(sid).unwrap();
    assert_eq!(after["running"], false);
    assert_eq!(after["queue_held"], true);
    assert_eq!(after["pending"], snapshot["pending"]);
    drop(resumed);
    script.0.lock().unwrap().remote = Some(("profile-b", "token=test%2Bfixture"));
    assert!(matches!(login.reconnect(), Err(AgentError::Endpoint(_))));
    script.0.lock().unwrap().remote = Some(("profile-a", "token=rotated"));
    assert!(matches!(login.reconnect(), Err(AgentError::SignIn)));
    server.join().unwrap();
    let calls = script.calls();
    let create = calls
        .iter()
        .find(|(method, _)| method == "session.create")
        .unwrap();
    assert_eq!(create.1["cwd"], json!(cwd));
    assert_eq!(create.1["hidden"], true);
    assert_eq!(
        calls
            .iter()
            .filter(|(method, _)| method == "prompt.submit")
            .count(),
        2
    );
    assert_eq!(
        calls
            .iter()
            .filter(|(method, _)| method == "session.resume")
            .count(),
        2
    );
}

struct Broker {
    listener: TcpListener,
    ip: std::net::IpAddr,
}

impl Broker {
    fn accept(&self) -> TcpStream {
        loop {
            let (stream, peer) = self.listener.accept().unwrap();
            if peer.ip() == self.ip {
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                return stream;
            }
        }
    }

    fn respond(&self, route: &str, headers: &str, body: Value) -> (String, Value) {
        use std::io::{BufRead, BufReader, Read, Write};
        let mut stream = self.accept();
        let mut reader = BufReader::new(&stream);
        let mut head = String::new();
        while !head.ends_with("\r\n\r\n") {
            assert!(head.len() < 8192 && reader.read_line(&mut head).unwrap() > 0);
        }
        let target = head.split_whitespace().nth(1).unwrap();
        assert_eq!(target.split('?').next().unwrap(), route);
        let length: usize = head
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse().unwrap())
            })
            .unwrap_or(0);
        assert!(length < 8192);
        let mut bytes = vec![0; length];
        reader.read_exact(&mut bytes).unwrap();
        let payload = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap()
        };
        let status = if headers.is_empty() {
            "200 OK"
        } else {
            "302 Found"
        };
        let body = body.to_string();
        write!(stream,"HTTP/1.1 {status}\r\n{headers}Content-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        (head, payload)
    }

    fn providers(&self, provider: &str, password: bool) {
        self.respond("/api/status", "", json!({"auth_providers":[provider]}));
        self.respond(
            "/api/auth/providers",
            "",
            json!({"providers":[{"name":provider,"supports_password":password}]}),
        );
    }
}

#[test]
#[ignore = "make acceptance-gateway: requires a non-loopback IPv4 route"]
fn password_sign_in_then_token() {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    use sha2::{Digest, Sha256};
    let (listener, address, ip) = endpoint();
    let server = std::thread::spawn(move || {
        let broker = Broker { listener, ip };
        broker.providers("basic", true);
        let (head, _) = broker.respond(
            "/auth/native/authorize",
            "Location: /login\r\nSet-Cookie: broker=fixture; HttpOnly\r\n",
            Value::Null,
        );
        let query = head
            .split_whitespace()
            .nth(1)
            .unwrap()
            .split_once('?')
            .unwrap()
            .1;
        let param = |name| {
            query
                .split('&')
                .filter_map(|s| s.split_once('='))
                .find(|(k, _)| *k == name)
                .unwrap()
                .1
        };
        assert_eq!(param("code_challenge_method"), "S256");
        let (headers, login) = broker.respond(
            "/auth/password-login",
            "",
            json!({"next":format!("http://127.0.0.1/callback?code=once&state={}",param("state"))}),
        );
        assert!(
            headers
                .to_ascii_lowercase()
                .contains("cookie: broker=fixture")
        );
        assert!(login == json!({"username":"fixture","password":"sample","provider":"basic"}));
        let (_, exchange) = broker.respond(
            "/auth/native/token",
            "",
            json!({"access_token":"test+fixture"}),
        );
        assert_eq!(exchange["code"], "once");
        let verifier = exchange["code_verifier"].as_str().unwrap();
        assert!(
            param("code_challenge") == URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
        );
        let script = Arc::new(Script::new());
        script.0.lock().unwrap().remote = Some(("profile-a", "token=test%2Bfixture"));
        let _ = serve_one(broker.accept(), script, Children::default());
    });
    let token = address
        .password_login("basic", "fixture", "sample")
        .unwrap();
    let (login, gateway) = SignIn::verify(address, token).unwrap();
    assert_eq!(login.profile(), "profile-a");
    drop(gateway);
    server.join().unwrap();
}

#[test]
#[ignore = "make acceptance-gateway: requires a non-loopback IPv4 route"]
fn oauth_only_gateway_is_refused_with_a_clear_message() {
    let (listener, address, ip) = endpoint();
    let server = std::thread::spawn(move || Broker { listener, ip }.providers("oidc", false));
    let error = address
        .password_login("oidc", "fixture", "sample")
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("Sign in with this provider is not supported yet")
    );
    server.join().unwrap();
}

#[test]
#[ignore = "make acceptance-gateway: requires a non-loopback IPv4 route"]
fn wrong_token_is_refused_and_nothing_is_stored() {
    let (listener, address, ip) = endpoint();
    let server = std::thread::spawn(move || {
        let script = Arc::new(Script::new());
        script.0.lock().unwrap().remote = Some(("profile-a", "token=correct"));
        let _ = serve_one(
            Broker { listener, ip }.accept(),
            script.clone(),
            Children::default(),
        );
        assert!(script.calls().is_empty());
    });
    let result = SignIn::verify(address, Credential::new("wrong".into()).unwrap());
    assert!(matches!(result, Err(AgentError::SignIn)));
    server.join().unwrap();
}
