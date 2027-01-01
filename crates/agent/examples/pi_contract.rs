//! Exercise an unmodified Pi against a local, scripted streaming provider.
//! All paths, including the sibling canary, belong to the test.
//! Linux: cargo run -p studio-agent --example pi_contract -- /path/to/pi
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::PathBuf,
    thread,
    time::Duration,
};
use studio_agent::pi::{Session, login};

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

fn main() {
    // CI mounts this example only in a disposable browser workspace. Keep
    // the provider on the container's own loopback and out of the image.
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--serve-fixture")
    {
        let model = json!({"providers":{"fixture":{"baseUrl":provider(),"api":"openai-completions","apiKey":"fixture","models":[{"id":"local"}]}}});
        fs::create_dir_all("/data/pi").unwrap();
        let mut file = fs::File::create_new("/data/pi/models.json").unwrap();
        file.write_all(model.to_string().as_bytes()).unwrap();
        drop(file);
        thread::park();
        return;
    }
    let executable = std::env::args_os()
        .nth(1)
        .expect("supply the path to the standalone Pi executable");
    let pi = fs::canonicalize(executable).unwrap();
    let bin = pi.parent().unwrap().parent().unwrap();
    let tools = studio_agent::modeling::Toolkit::beside(bin);
    tools.check().expect("Studio modeling prerequisites");
    let brief = tools.brief("Schedule the crew", bin);
    assert!(brief.contains("SKILL.md") && brief.contains("Schedule the crew"));
    let dir = std::env::temp_dir().join(format!("studio-pi-{}", rand::random::<u64>()));
    fs::create_dir(&dir).unwrap();
    let fixture = Fixture(dir);
    let root = &fixture.0;
    let cwd = root.join("project");
    fs::create_dir_all(cwd.join(".pi/extensions")).unwrap();
    fs::write(
        cwd.join(".pi/settings.json"),
        r#"{"sessionDir":"../redirected"}"#,
    )
    .unwrap();
    login::configure(&pi, root, "openai", "inert-test-fixture".into(), false).unwrap();
    login::configure(&pi, root, "openai", String::new(), true).unwrap();
    let model = json!({"providers":{"fixture":{"baseUrl":provider(),"api":"openai-completions","apiKey":"fixture","models":[{"id":"local"}]}}});
    fs::write(root.join("pi/models.json"), model.to_string()).unwrap();
    let open = |binding| Session::open(&pi, root, &cwd, binding);
    let mut a = open("studio-a").unwrap();
    let commands = a.call(json!({"type":"get_commands"})).unwrap();
    assert!(
        commands["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["name"] == "skill:solverforge-modeling")
    );
    assert!(open("studio-a").is_err());
    let mut b = open("studio-b").unwrap();
    for (chat, text) in [(&mut a, "canary"), (&mut b, "independent")] {
        chat.call(json!({"type":"set_model","provider":"fixture","modelId":"local"}))
            .unwrap();
        chat.call(json!({"type":"prompt","message":text})).unwrap();
    }
    for chat in [&mut a, &mut b] {
        let start = std::time::Instant::now();
        loop {
            assert!(start.elapsed() < Duration::from_secs(12));
            if let Some(frame) = chat.poll().unwrap() {
                eprintln!("{}", frame["type"]);
                if frame["type"] == "agent_end" {
                    break;
                }
            }
        }
    }
    drop((a, b));
    for (binding, text) in [("studio-a", "canary"), ("studio-b", "independent")] {
        let mut resumed = open(binding).unwrap();
        let history = resumed.call(json!({"type":"get_messages"})).unwrap();
        let messages = history["messages"].as_array().unwrap();
        let users: Vec<_> = messages
            .iter()
            .filter(|m| m["role"] == "user")
            .map(|m| &m["content"][0]["text"])
            .collect();
        assert_eq!(users, [text]);
        assert_eq!(messages.last().unwrap()["content"][0]["text"], "finished");
        eprintln!("{text}: resumed {} messages", messages.len());
    }
    assert!(!root.join("redirected").exists());
    assert_eq!(
        fs::read_to_string(root.join("canary.txt")).unwrap(),
        "outside"
    );
}
