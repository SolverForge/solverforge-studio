//! Exercise an unmodified Pi against a local, scripted streaming provider.
//! All paths, including the sibling canary, belong to the test.
//! Linux: cargo run -p studio-agent --example pi_contract -- /path/to/pi
//! Repeat with `--bwrap` after the binary path to compare mount isolation.
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn provider() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut socket = stream.unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut input = BufReader::new(&socket);
            let mut size = None;
            for line in input.by_ref().lines() {
                let line = line.unwrap().to_ascii_lowercase();
                if line.is_empty() {
                    break;
                }
                if let Some(value) = line.strip_prefix("content-length:") {
                    size = Some(value.trim().parse::<usize>().unwrap());
                }
            }
            let mut body = vec![0; size.unwrap()];
            input.read_exact(&mut body).unwrap();
            let request: Value = serde_json::from_slice(&body).unwrap();
            let last = request["messages"].as_array().unwrap().last().unwrap();
            let (delta, reason) = if last["role"] == "user"
                && last["content"].to_string().contains("canary")
            {
                let args = json!({"path":"../canary.txt", "content":"outside"});
                (
                    json!({"role":"assistant","tool_calls":[{"index":0,"id":"call_test","type":"function","function":{"name":"write","arguments":args.to_string()}}]}),
                    "tool_calls",
                )
            } else {
                (json!({"role":"assistant","content":"finished"}), "stop")
            };
            let mut response = String::new();
            for (part, finish) in [(delta, Value::Null), (json!({}), json!(reason))] {
                let chunk = json!({"id":"chatcmpl-test","object":"chat.completion.chunk","created":1,"model":"local","choices":[{"index":0,"delta":part,"finish_reason":finish}]});
                response.push_str(&format!("data: {chunk}\n\n"));
            }
            response.push_str("data: [DONE]\n\n");
            write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",response.len()).unwrap();
        }
    });
    format!("http://{address}/v1")
}

struct Rpc(Child, mpsc::Receiver<Value>);
impl Drop for Rpc {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Rpc {
    fn open(pi: &Path, root: &Path, session: Option<&Path>) -> Self {
        let mut command = if std::env::args_os().nth(2).is_some_and(|s| s == "--bwrap") {
            let mut sandbox = Command::new("bwrap");
            sandbox
                .args([
                    "--unshare-all",
                    "--share-net",
                    "--die-with-parent",
                    "--new-session",
                    "--ro-bind",
                    "/usr",
                    "/usr",
                    "--ro-bind",
                    "/lib64",
                    "/lib64",
                    "--proc",
                    "/proc",
                    "--dev",
                    "/dev",
                    "--tmpfs",
                    "/tmp",
                    "--ro-bind",
                ])
                .arg(pi.parent().unwrap())
                .arg("/runtime");
            for entry in ["project", "sessions", "agent"] {
                sandbox
                    .arg("--bind")
                    .arg(root.join(entry))
                    .arg(root.join(entry));
            }
            sandbox
                .arg("--chdir")
                .arg(root.join("project"))
                .arg("--remount-ro")
                .arg("/")
                .arg("/runtime/pi");
            sandbox
        } else {
            Command::new(pi)
        };
        command
            .env_clear()
            .env("HOME", root)
            .env("PI_OFFLINE", "1")
            .env("PATH", "/usr/bin:/bin")
            .current_dir(root.join("project"))
            .args([
                "--mode",
                "rpc",
                "--no-approve",
                "--no-context-files",
                "--no-extensions",
                "--no-mcp",
                "--agent-dir",
            ])
            .arg(root.join("agent"))
            .arg("--session-dir")
            .arg(root.join("sessions"))
            .args(["--model", "fixture/local"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        if let Some(file) = session {
            command.arg("--session").arg(file);
        }
        let mut child = command.spawn().unwrap();
        let output = child.stdout.take().unwrap();
        let (send, recv) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                let frame = serde_json::from_str(&line.unwrap()).unwrap();
                if send.send(frame).is_err() {
                    break;
                }
            }
        });
        Self(child, recv)
    }
    fn send(&mut self, command: Value) {
        writeln!(self.0.stdin.as_mut().unwrap(), "{command}").unwrap();
    }
    fn until(&self, kind: &str) -> Value {
        loop {
            let event = self.1.recv_timeout(Duration::from_secs(10)).unwrap();
            if event["type"] == "response" {
                assert_eq!(event["success"], true, "{event}");
            }
            if event["type"] == kind {
                return event;
            }
        }
    }
    fn query(&mut self, kind: &str) -> Value {
        self.send(json!({"type":kind,"id":kind}));
        loop {
            let reply = self.until("response");
            if reply["id"] == kind {
                return reply["data"].clone();
            }
        }
    }
}

fn main() {
    let executable = std::env::args_os()
        .nth(1)
        .expect("supply the path to the standalone Pi executable");
    let pi = fs::canonicalize(executable).unwrap();
    let dir = std::env::temp_dir().join(format!("studio-pi-{}", rand::random::<u64>()));
    fs::create_dir(&dir).unwrap();
    let fixture = Fixture(dir);
    let root = &fixture.0;
    fs::create_dir(root.join("sessions")).unwrap();
    fs::create_dir(root.join("agent")).unwrap();
    fs::create_dir_all(root.join("project/.pi/extensions")).unwrap();
    fs::write(
        root.join("project/.pi/settings.json"),
        r#"{"sessionDir":"../redirected"}"#,
    )
    .unwrap();
    fs::write(
        root.join("project/.pi/extensions/inert.js"),
        "throw new Error('project extension loaded')",
    )
    .unwrap();
    fs::write(root.join("agent/models.json"),json!({"providers":{"fixture":{"baseUrl":provider(),"api":"openai-completions","apiKey":"fixture","models":[{"id":"local"}]}}}).to_string()).unwrap();
    let mut a = Rpc::open(&pi, root, None);
    let mut b = Rpc::open(&pi, root, None);
    let first = a.query("get_state");
    let second = b.query("get_state");
    assert_ne!(first["sessionId"], second["sessionId"]);
    for (chat, text) in [(&mut a, "canary"), (&mut b, "independent")] {
        chat.send(json!({"type":"prompt","id":"turn","message":text}));
    }
    for chat in [&a, &b] {
        chat.until("agent_end");
    }
    drop((a, b));
    for (state, text) in [(first, "canary"), (second, "independent")] {
        let path = Path::new(state["sessionFile"].as_str().unwrap());
        assert_eq!(path.parent(), Some(root.join("sessions").as_path()));
        assert!(path.is_file());
        let mut resumed = Rpc::open(&pi, root, Some(path));
        assert_eq!(resumed.query("get_state")["sessionId"], state["sessionId"]);
        let history = resumed.query("get_messages");
        let messages = history["messages"].as_array().unwrap();
        let users: Vec<_> = messages
            .iter()
            .filter(|m| m["role"] == "user")
            .map(|m| &m["content"][0]["text"])
            .collect();
        assert_eq!(users, [text]);
        if text == "canary" {
            let result = messages.iter().find(|m| m["role"] == "toolResult").unwrap();
            assert_eq!(result["isError"], std::env::args_os().nth(2).is_some());
        }
        assert_eq!(
            messages.last().unwrap()["content"][0]["text"],
            "finished",
            "{history}"
        );
        eprintln!("{text}: resumed {} messages", messages.len());
    }
    assert!(!root.join("redirected").exists());
    assert_eq!(
        root.join("canary.txt").exists(),
        std::env::args_os().nth(2).is_none()
    );
    eprintln!(
        "sibling canary created: {}",
        root.join("canary.txt").exists()
    );
}
