//! Newline-delimited JSON-RPC over stdio. The launch binding is fixed;
//! neither discovery nor a tool call accepts a service address or a path.
use crate::client;
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};
use std::path::Path;
use studio_project::RequestId;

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

impl Tool {
    fn name(&self) -> String {
        format!("solverforge_studio_{}", self.suffix)
    }
    fn schema(&self) -> Value {
        let mut properties = json!({});
        for &(name, kind) in self.fields {
            properties[name] = match name {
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
        client::ensure_service(self.data).and_then(|socket|client::call(&socket,&json!({"v":1,"id":id,"actor":self.actor,"project":self.project,"op":op,"args":args})))
            .unwrap_or_else(|_|json!({"ok":false,"code":"transport","error":"Studio unavailable. Check run history before retrying a write."}))
    }
    fn invoke(&self, params: &mut Value, scope: Value) -> Value {
        let Some(tool) = tools().find(|t| params["name"] == t.name()) else {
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
        if !tool.required.contains(&"run") {
            args["dataset"] = scope["grant"]["dataset"].to_owned();
        }
        if tool.suffix == "solve" {
            args = json!({"dataset":args["dataset"],"overrides":{"solve":{"seconds":args["seconds"]}}});
        }
        self.request(&format!("workbench.{}", tool.suffix), id, args)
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
                    let available: Vec<_> = tools()
                        .filter(|_| scope["ok"] == true)
                        .map(|t| t.schema())
                        .collect();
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
