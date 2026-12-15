//! Newline-delimited JSON-RPC over stdio. The launch binding is fixed;
//! neither discovery nor a tool call accepts a service address or a path.
use crate::client;
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use studio_project::RequestId;

/// The Workbench catalog's tools, ported from the plugin's schemas.
fn catalog() -> &'static [Value] {
    static TOOLS: OnceLock<Vec<Value>> = OnceLock::new();
    TOOLS.get_or_init(|| serde_json::from_str(include_str!("mcp_catalog.json")).unwrap_or_default())
}

/// Top-level shape only; the service checks every value itself.
fn fits(schema: &Value, args: &Value) -> bool {
    let (Some(map), Some(properties)) = (args.as_object(), schema["properties"].as_object()) else {
        return false;
    };
    let required = schema["required"].as_array().into_iter().flatten();
    required
        .filter_map(Value::as_str)
        .all(|k| map.contains_key(k))
        && map.iter().all(|(key, value)| {
            properties
                .get(key)
                .is_some_and(|p| match p["type"].as_str() {
                    Some("string") => value.as_str().is_some_and(|s| {
                        key != "request_id" || (!s.trim().is_empty() && s.len() <= 128)
                    }),
                    Some("integer") => value.is_i64() || value.is_u64(),
                    Some("boolean") => value.is_boolean(),
                    Some("array") => value.is_array(),
                    Some("object") => value.is_object(),
                    _ => true,
                })
        })
}

struct Adapter<'a> {
    data: &'a Path,
    project: String,
    actor: String,
}

struct Tool {
    suffix: &'static str,
    description: &'static str,
    fields: &'static [(&'static str, &'static str)],
    required: &'static [&'static str],
}

fn tools() -> impl Iterator<Item = Tool> {
    [
        Tool {
            suffix: "dataset",
            description: "Inspect the shared dataset and its run history.",
            fields: &[("include_plan","boolean")],
            required: &[],
        },
        Tool {
            suffix: "runs",
            description: "List runs for the shared dataset.",
            fields: &[("status","string")],
            required: &[],
        },
        Tool {
            suffix: "run",
            description: "Read a run by ID, optionally including its plan.",
            fields: &[("run","string"),("include_plan","boolean"),("max_matches","integer")],
            required: &["run"],
        },
        Tool {
            suffix: "explain",
            description: "Explain a run by constraint or entity.",
            fields: &[("run","string"),("constraint","string"),("entity","string"),("limit","integer")],
            required: &["run"],
        },
        Tool {
            suffix: "solve",
            description: "Queue a local solve for 1–60 seconds. Reuse request_id only for the identical request.",
            fields: &[("seconds","integer"),("request_id","string")],
            required: &["seconds","request_id"],
        },
        Tool {
            suffix: "evaluate",
            description: "Evaluate the shared dataset without searching.",
            fields: &[("request_id","string")],
            required: &["request_id"],
        },
        Tool {
            suffix: "cancel",
            description: "Cancel a queued or running solve on this dataset.",
            fields: &[("run","string"),("request_id","string")],
            required: &["run","request_id"],
        },
        Tool {
            suffix: "run_update",
            description: "Label a run on this dataset.",
            fields: &[("run","string"),("label","string"),("request_id","string")],
            required: &["run","label","request_id"],
        },
    ].into_iter()
}

fn load_tools() -> impl Iterator<Item = Tool> {
    let receipt: &'static [(&str, &str)] = &[
        ("preview", "string"),
        ("digest", "string"),
        ("request_id", "string"),
    ];
    [
        Tool {suffix:"load_inspect",description:"Inspect load.lp, active plan, independent violations with all contributors, SolverForge score, source mapping and checked repair costs. Use child.plan when present, otherwise dossier.parent.",fields:&[],required:&[]},
        Tool {suffix:"load_preview",description:"Preview one crate moving to Van 2. Supply active digest as parent and explicitly name every pinned crate (empty array for none). Return changed source rows and checks without applying.",fields:&[("entity","string"),("parent","string"),("pins","array"),("request_id","string")],required:&["entity","parent","pins","request_id"]},
        Tool {suffix:"load_discard",description:"Discard this exact transfer preview without changing the parent.",fields:receipt,required:&["preview","digest","request_id"]},
        Tool {suffix:"load_apply",description:"Ask the user in Studio to apply this exact preview as a validated child. Reuse request_id only for identical retries.",fields:receipt,required:&["preview","digest","request_id"]},
        Tool {suffix:"load_capture",description:"Save the overloaded parent as a regression with its decision mapping.",fields:&[("request_id","string")],required:&["request_id"]},
    ].into_iter()
}

impl Tool {
    fn name(&self) -> String {
        format!("solverforge_studio_{}", self.suffix)
    }
    fn schema(&self) -> Value {
        let mut properties = json!({});
        for &(name, kind) in self.fields {
            properties[name] = match name {
                "pins" => json!({"type":"array","items":{"type":"string"},"maxItems":1}),
                "seconds" => json!({"type":kind,"minimum":1,"maximum":60}),
                "request_id" => json!({"type":kind,"minLength":1,"maxLength":128}),
                _ => json!({"type":kind}),
            };
        }
        json!({"name":self.name(),"description":self.description,"inputSchema":{"type":"object","properties":properties,"required":self.required,"additionalProperties":false}})
    }
    fn valid(&self, args: &Value) -> bool {
        let Some(map) = args.as_object() else {
            return false;
        };
        self.required.iter().all(|k| map.contains_key(*k))
            && map.iter().all(|(k, v)| {
                self.fields.iter().any(|&(key, kind)| {
                    key == k
                        && match kind {
                            "array" => v
                                .as_array()
                                .is_some_and(|a| a.len() <= 1 && a.iter().all(Value::is_string)),
                            "integer" => v.is_u64(),
                            "boolean" => v.is_boolean(),
                            _ => v.as_str().is_some_and(|s| {
                                key != "request_id" || (!s.trim().is_empty() && s.len() <= 128)
                            }),
                        }
                })
            })
    }
}

impl Adapter<'_> {
    fn request(&self, op: &str, id: &str, args: Value) -> Value {
        self.request_at(op, id, args, &Value::Null)
    }
    fn request_at(&self, op: &str, id: &str, args: Value, revision: &Value) -> Value {
        client::ensure_service(self.data).and_then(|socket|client::call(&socket,&json!({"v":1,"id":id,"actor":self.actor,"project":self.project,"op":op,"args":args,"expected_revision":revision})))
            .unwrap_or_else(|_|json!({"ok":false,"code":"transport","error":"Studio unavailable. Check run history before retrying a write."}))
    }
    fn invoke(&self, params: &mut Value, scope: Value) -> Value {
        if scope["grant"]["scope"] == "catalog" {
            return self.invoke_catalog(params);
        }
        let load = scope["grant"]["scope"] == "load";
        let selected = if load {
            load_tools().find(|t| params["name"] == t.name())
        } else {
            tools().find(|t| params["name"] == t.name())
        };
        let Some(tool) = selected else {
            return json!({"ok":false,"code":"denied","error":"Tool outside grant"});
        };
        let mut args = params
            .get_mut("arguments")
            .map(Value::take)
            .unwrap_or_else(|| json!({}));
        if !tool.valid(&args) {
            return json!({"ok":false,"code":"invalid_argument","error":"Expected only the declared fields; no paths or scope overrides"});
        }
        let key = args.as_object_mut().and_then(|o| o.remove("request_id"));
        let request = RequestId::generate();
        let id = key
            .as_ref()
            .and_then(Value::as_str)
            .unwrap_or(request.as_str());
        if load {
            let op = match tool.suffix {
                "load_inspect" => "dispatch.current",
                "load_preview" => {
                    args["destination"] = json!("van-2");
                    "preview_move"
                }
                "load_apply" => "apply",
                "load_discard" => "discard",
                "load_capture" => "dispatch.capture",
                _ => return json!({"ok":false,"code":"denied"}),
            };
            let reply = self.request_at(op, id, args, &scope["grant"]["revision"]);
            return if reply["code"] == "awaiting_confirmation" {
                self.await_user(reply)
            } else {
                reply
            };
        }
        if !tool.required.contains(&"run") {
            args["dataset"] = scope["grant"]["dataset"].to_owned();
        }
        if tool.suffix == "solve" {
            args = json!({"dataset":args["dataset"],"overrides":{"solve":{"seconds":args["seconds"]}}});
        }
        self.request(&format!("workbench.{}", tool.suffix), id, args)
    }
    fn invoke_catalog(&self, params: &mut Value) -> Value {
        let Some(tool) = catalog().iter().find(|t| t["name"] == params["name"]) else {
            return json!({"ok":false,"code":"denied","error":"Tool outside grant"});
        };
        let mut args = params
            .get_mut("arguments")
            .map(Value::take)
            .unwrap_or_else(|| json!({}));
        if !fits(&tool["inputSchema"], &args) {
            return json!({"ok":false,"code":"invalid_argument","error":"Expected only the declared fields"});
        }
        let key = args.as_object_mut().and_then(|o| o.remove("request_id"));
        let request = RequestId::generate();
        let id = key
            .as_ref()
            .and_then(Value::as_str)
            .unwrap_or(request.as_str());
        let reply = self.request(tool["op"].as_str().unwrap_or_default(), id, args);
        if reply["code"] == "awaiting_confirmation" {
            return self.await_user(reply);
        }
        reply
    }
    /// Waits while the user decides, like an approval prompt; a retry with
    /// the same request_id resumes waiting on the same request.
    fn await_user(&self, pending: Value) -> Value {
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(300) {
            let state = self.request(
                "grant.request",
                "request",
                json!({"request": pending["request"]}),
            );
            match state["status"].as_str() {
                Some("pending") => std::thread::sleep(Duration::from_secs(1)),
                Some(_) => return state["result"].to_owned(),
                None => return state,
            }
        }
        let mut waiting = pending;
        waiting["error"] = json!(
            "Still waiting for the user to confirm in Studio; retry with the same request_id to keep waiting"
        );
        waiting
    }
    fn answer(&self, mut req: Value) -> Option<Value> {
        let id = req.get("id")?;
        let method = req["method"].as_str().unwrap_or_default();
        let result = match method {
            "initialize" => {
                let version = req["params"]["protocolVersion"]
                    .as_str()
                    .filter(|v| matches!(*v, "2025-11-25" | "2025-06-18" | "2025-03-26"))
                    .unwrap_or("2024-11-05");
                json!({"protocolVersion":version,"capabilities":{"tools":{}},
                    "serverInfo":{"name":"solverforge-studio","version":env!("CARGO_PKG_VERSION")}})
            }
            "ping" => json!({}),
            "tools/list" | "tools/call" => {
                let scope = self.request("grant.scope", "scope", json!({}));
                if method == "tools/list" {
                    let available: Vec<_> = if scope["ok"] != true {
                        Vec::new()
                    } else if scope["grant"]["scope"] == "load" {
                        load_tools().map(|t| t.schema()).collect()
                    } else if scope["grant"]["scope"] == "catalog" {
                        catalog()
                            .iter()
                            .map(|t| json!({"name":t["name"],"description":t["description"],"inputSchema":t["inputSchema"]}))
                            .collect()
                    } else {
                        tools().map(|t| t.schema()).collect()
                    };
                    json!({"tools":available})
                } else {
                    let reply = if scope["ok"] == true {
                        self.invoke(&mut req["params"], scope)
                    } else {
                        scope
                    };
                    json!({"isError":reply["ok"]!=true,"content":[{"type":"text","text":reply.to_string()}],"structuredContent":reply})
                }
            }
            _ => {
                return Some(
                    json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method not found"}}),
                );
            }
        };
        Some(json!({"jsonrpc":"2.0","id":req["id"],"result":result}))
    }
}

pub fn serve(data: &Path, project: String, grant: String) -> io::Result<()> {
    let adapter = Adapter {
        data,
        project,
        actor: format!("mcp:{grant}"),
    };
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    loop {
        let mut line = String::new();
        if input.by_ref().take(1024 * 1024).read_line(&mut line)? == 0 {
            return Ok(());
        }
        if !line.ends_with('\n') {
            return Err(io::Error::other("Invalid MCP frame"));
        }
        let reply = match serde_json::from_str(&line) {
            Ok(value) => adapter.answer(value),
            Err(_) => Some(
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}),
            ),
        };
        if let Some(value) = reply {
            writeln!(output, "{value}")?;
            output.flush()?;
        }
    }
}
