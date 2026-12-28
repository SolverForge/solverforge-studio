use serde_json::{Value, json};
use std::{
    fs,
    net::TcpListener,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use studio_agent::{Gateway, attach};
use tiny_http::{Header, Response, Server};

const WAIT: Duration = Duration::from_secs(30);

pub struct Owner {
    child: Child,
    cli: std::path::PathBuf,
    addr: std::net::SocketAddr,
    pub provider: Server,
    pub workdir: std::path::PathBuf,
    scratch: tempfile::TempDir,
}
impl Drop for Owner {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// Managed launchers choose a runtime per home. Resolve the installed generation
// once so a fresh HOME neither bootstraps packages nor inherits a profile.
fn managed_cli() -> Option<std::path::PathBuf> {
    use sha2::{Digest, Sha256};
    // The launcher needs its own install state even to print where it lives.
    let version = Command::new("hermes")
        .arg("--version")
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let text = std::str::from_utf8(&version.stdout).ok()?;
    let install = text
        .lines()
        .find_map(|s| s.strip_prefix("Install directory: "))?;
    let key = format!("{:x}", Sha256::digest(install.trim().as_bytes()));
    let state = std::path::PathBuf::from(std::env::var_os("HOME")?)
        .join(".hermes/installs")
        .join(&key[..16]);
    let facts: Value = serde_json::from_slice(&fs::read(state.join("facts.json")).ok()?).ok()?;
    let venv = Path::new(facts["packages"]["venv"]["environment"].as_str()?)
        .canonicalize()
        .ok()?;
    let cli = venv
        .join(if cfg!(windows) {
            "Scripts/hermes.exe"
        } else {
            "bin/hermes"
        })
        .canonicalize()
        .ok()?;
    (cli.starts_with(state.join("environments").canonicalize().ok()?) && cli.is_file())
        .then_some(cli)
}

fn isolated(root: &Path, cli: &Path) -> Command {
    let home = root.join("profile");
    let account = root.join("account");

    let mut cmd = Command::new(cli);
    cmd.env_clear()
        .env("HOME", &account)
        .env("HERMES_HOME", &home)
        .env("TMPDIR", root)
        .env("MOCK_API_KEY", "local-fixture")
        .env("PATH", std::env::var_os("PATH").unwrap())
        // Borrow the installed interpreter, never sync dependencies in the new home.
        .env("HERMES_INSTALL_STATE_DIR", root.join("install-state"))
        .current_dir(root)
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

impl Owner {
    pub fn new() -> Self {
        let scratch = tempfile::Builder::new()
            .prefix("studio-hermes-")
            .tempdir()
            .unwrap();
        let root = scratch.path().canonicalize().unwrap();
        let provider = Server::http("127.0.0.1:0").unwrap();
        let workdir = root.join("work");
        fs::create_dir(&workdir).unwrap();
        fs::create_dir(root.join("account")).unwrap();
        let home = root.join("profile");
        fs::create_dir(&home).unwrap();
        fs::write(
            home.join("config.yaml"),
            format!(
                r#"model:
  default: mock-model
  provider: mock
providers:
  mock:
    api: http://{}/v1
    name: Mock
    api_mode: chat_completions
    key_env: MOCK_API_KEY
    models:
      mock-model: {{}}
    context_length: 64000
auxiliary:
  title_generation:
    enabled: false
approvals:
  mode: manual
webapp:
  enabled: true
"#,
                provider.server_addr()
            ),
        )
        .unwrap();
        let addr = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let cli = std::env::var_os("HERMES_CLI")
            .map(std::path::PathBuf::from)
            .or_else(managed_cli)
            .unwrap_or_else(|| "hermes".into());
        let child = isolated(&root, &cli)
            .stdout(Stdio::null())
            .args([
                "gateway",
                "run",
                "--no-supervise",
                "--listen",
                &addr.to_string(),
            ])
            .spawn()
            .expect("start scratch Hermes");
        Self {
            child,
            cli,
            addr,
            provider,
            workdir,
            scratch,
        }
    }

    pub fn connect(&mut self) -> Gateway {
        let root = self.scratch.path().canonicalize().unwrap();
        let home = root.join("profile");
        let addr = self.addr;
        let deadline = Instant::now() + WAIT;
        loop {
            assert_eq!(
                self.child.try_wait().unwrap(),
                None,
                "scratch gateway exited; set HERMES_CLI to the installed runtime executable"
            );

            if let Ok(ticket) = attach::attach_running(isolated(&root, &self.cli)) {
                assert_eq!(Path::new(&ticket.endpoint.profile_id), home);
                assert!(
                    ticket.url == format!("ws://{addr}/api/ws"),
                    "wrong gateway address"
                );
                return Gateway::open_direct(ticket).unwrap();
            }
            assert!(
                Instant::now() < deadline,
                "scratch gateway did not become ready"
            );
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

// Script only inference. Session persistence, tool calls and policy are real.
pub fn completion(server: &Server, mut message: Value, finish: &str) -> Value {
    let deadline = Instant::now() + WAIT;
    let mut request = loop {
        let req = server
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap()
            .expect("no inference request");
        if req.method() != &tiny_http::Method::Get {
            break req;
        }
        let models = json!({"object":"list","data":[{"id":"mock-model","object":"model","owned_by":"studio","created":0}]});
        let _ = req.respond(
            Response::from_string(models.to_string())
                .with_header(Header::from_bytes("Content-Type", "application/json").unwrap()),
        );
    };
    assert_eq!(request.url(), "/v1/chat/completions");
    let body: Value = serde_json::from_reader(request.as_reader()).unwrap();
    assert_eq!(body["model"], "mock-model");
    let mut reply = json!({"id":"approval-test","model":"mock-model","created":1,
        "object":"chat.completion","choices":[{"index":0,"finish_reason":finish}]});
    let (kind, data) = if body["stream"] == true {
        if finish == "tool_calls" {
            message["tool_calls"][0]["index"] = json!(0);
        }
        reply["object"] = json!("chat.completion.chunk");
        reply["choices"][0]["delta"] = message;
        reply["choices"][0]["finish_reason"] = Value::Null;
        let first = reply.to_string();
        reply["choices"][0]["delta"] = json!({});
        reply["choices"][0]["finish_reason"] = json!(finish);
        (
            "text/event-stream",
            format!("data: {first}\n\ndata: {reply}\n\ndata: [DONE]\n\n"),
        )
    } else {
        reply["choices"][0]["message"] = message;
        ("application/json", reply.to_string())
    };
    request
        .respond(
            Response::from_string(data)
                .with_header(Header::from_bytes("Content-Type", kind).unwrap()),
        )
        .unwrap();
    body
}
