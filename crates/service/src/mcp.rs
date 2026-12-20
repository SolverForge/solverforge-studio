//! Hermes owns tool policy. Studio resolves project context and runs the same operations as the desktop.
use crate::client;
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};
use std::path::Path;
use std::sync::OnceLock;
use studio_project::RequestId;

/// Tool definitions advertised by the Studio service.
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

fn unbound(name: &Value) -> bool {
    matches!(
        name.as_str(),
        Some("solverforge_studio_project_list" | "solverforge_studio_project_open_folder")
    )
}
struct Adapter<'a> {
    data: &'a Path,
    project: Option<&'a str>,
}

struct Tool {
    suffix: &'static str,
    description: &'static str,
    fields: &'static [(&'static str, &'static str)],
    required: &'static [&'static str],
}

pub(crate) fn operation(op: &str) -> bool {
    matches!(
        op,
        "project.context"
            | "check.inspect"
            | "check.focus"
            | "check.preview"
            | "check.apply"
            | "check.discard"
            | "check.capture"
            | "study.sources"
            | "study.preview"
            | "study.freeze"
            | "study.select"
            | "study.compare"
            | "study.plan"
            | "study.findings"
            | "study.save_finding"
            | "study.export"
            | "study.trial"
            | "study.run"
            | "study.evaluate"
            | "study.cancel"
    ) || catalog().iter().any(|tool| tool["op"] == op)
}
fn project_tools() -> impl Iterator<Item = Tool> {
    #[cfg(target_os = "linux")]
    let control: &'static [(&str, &str)] = &[
        ("revision", "string"),
        ("review", "string"),
        ("ordinal", "integer"),
        ("request_id", "string"),
    ];
    let receipt: &'static [(&str, &str)] = &[
        ("revision", "string"),
        ("file", "string"),
        ("preview", "string"),
        ("digest", "string"),
        ("request_id", "string"),
    ];
    [
        Tool {suffix:"study_sources",description:"Read the current project revision, investigation draft, available files, frozen matrix and execution coverage. Sealed inputs are excluded.",fields:&[],required:&[]},
        Tool {suffix:"study_preview",description:"Check a complete edited investigation contract against the revision from study_sources. Review the matrix and capacity before freezing.",fields:&[("revision","string"),("contract","object")],required:&["revision","contract"]},
        Tool {suffix:"study_freeze",description:"Freeze the exact previewed contract using its review digest. This does not start workers.",fields:&[("revision","string"),("contract","object"),("review","string"),("request_id","string")],required:&["revision","contract","review","request_id"]},
        #[cfg(target_os = "linux")]
        Tool {suffix:"study_plan",description:"Inspect an independently judged final plan by ordinal. Optional target cost returns first reported attainment in milliseconds, not a certificate of intermediate feasibility.",fields:&[("revision","string"),("review","string"),("ordinal","integer"),("target","integer")],required:&["revision","review","ordinal"]},
        #[cfg(target_os = "linux")]
        Tool {suffix:"study_export",description:"Export the exact reviewed comparison to a SHA-256 named JSON file in Studio's reports directory. Returns the path and checksum.",fields:&[("revision","string"),("review","string"),("candidate","string"),("evidence","string"),("request_id","string")],required:&["revision","review","candidate","evidence","request_id"]},
        #[cfg(target_os = "linux")]
        Tool {suffix:"study_findings",description:"List project findings newest first, including superseded evidence.",fields:&[("revision","string")],required:&["revision"]},
        #[cfg(target_os = "linux")]
        Tool {suffix:"study_save_finding",description:"Save a conditional finding against the evidence digest returned by study_compare. Supersede by prior finding artifact, never overwrite.",fields:&[("revision","string"),("review","string"),("candidate","string"),("evidence","string"),("claim","string"),("conditions","string"),("counterevidence","string"),("supersedes","string"),("request_id","string")],required:&["revision","review","candidate","evidence","claim","conditions","counterevidence","request_id"]},
        #[cfg(target_os = "linux")]
        Tool {suffix:"study_compare",description:"Compare a reviewed variant with the baseline and optional competitor. Only the frozen candidate includes local reserved observations. Failures remain in the denominator. Negative cost changes favor the variant.",fields:&[("revision","string"),("review","string"),("candidate","string")],required:&["revision","review","candidate"]},
        #[cfg(target_os = "linux")]
        Tool {suffix:"study_select",description:"Irreversibly freeze one reviewed variant after open trials. Commits the sealed case digests to this selection without opening them or promoting the build.",fields:&[("revision","string"),("review","string"),("candidate","string"),("request_id","string")],required:&["revision","review","candidate","request_id"]},
        #[cfg(target_os = "linux")]
        Tool {suffix:"study_trial",description:"Start one open trial using frozen.review and ordinal = coverage.attempted + 1. Poll study_sources.",fields:control,required:&["revision","review","ordinal","request_id"]},
        #[cfg(target_os = "linux")]
        Tool {suffix:"study_evaluate",description:"Run the frozen candidate and references on local reserved cases using the original budget. Pass selection.artifact and reserved.next. Poll study_sources. This does not certify external secrecy.",fields:&[("revision","string"),("review","string"),("ordinal","integer"),("selection","string"),("request_id","string")],required:&["revision","review","ordinal","selection","request_id"]},
        #[cfg(target_os = "linux")]
        Tool {suffix:"study_run",description:"Start the remaining open trials using frozen.review and ordinal = coverage.attempted + 1. Poll study_sources. Never opens sealed cases.",fields:control,required:&["revision","review","ordinal","request_id"]},
        #[cfg(target_os = "linux")]
        Tool {suffix:"study_cancel",description:"Stop the active investigation using frozen.review and execution.ordinal (the starting ordinal). Cancellation closes the budget.",fields:control,required:&["revision","review","ordinal","request_id"]},
        Tool {suffix:"check_inspect",description:"Specify file for a non-default mapping and repeat it for subsequent operations. Inspect a mapped formulation, its active plan, violations with all contributors, and restricted repair bounds. Use child.plan when present, otherwise dossier.parent.",fields:&[("file","string")],required:&[]},
        Tool {suffix:"check_focus",description:"Select a mapped business_id in Check. Use the revision and active digest from check_inspect. Does not change the plan.",fields:&[("file","string"),("revision","string"),("entity","string"),("parent","string"),("request_id","string")],required:&["revision","entity","parent","request_id"]},
        Tool {suffix:"check_preview",description:"Preview moving an item to a mapped resource. Supply the active digest and pinned item IDs. Return changed source rows and checks without applying.",fields:&[("file","string"),("revision","string"),("item","string"),("destination","string"),("parent","string"),("pins","array"),("request_id","string")],required:&["revision","item","destination","parent","pins","request_id"]},
        Tool {suffix:"check_discard",description:"Discard this exact transfer preview without changing the parent.",fields:receipt,required:&["revision","preview","digest","request_id"]},
        Tool {suffix:"check_apply",description:"Apply this exact preview as a validated child. Reuse request_id only for identical retries.",fields:receipt,required:&["revision","preview","digest","request_id"]},
        Tool {suffix:"check_capture",description:"Save the failing parent as a regression with its decision mapping.",fields:&[("file","string"),("revision","string"),("request_id","string")],required:&["revision","request_id"]},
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
                "pins" => json!({"type":"array","items":{"type":"string"},"uniqueItems":true}),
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
                            "array" => v.as_array().is_some_and(|a| a.iter().all(Value::is_string)),
                            "integer" => v.is_u64(),
                            "object" => v.is_object(),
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
        client::ensure_service(self.data).and_then(|socket|client::call(&socket,&json!({"v":1,"id":id,"actor":"mcp:hermes","project":self.project,"op":op,"args":args,"expected_revision":revision})))
            .unwrap_or_else(|_|json!({"ok":false,"code":"transport","error":"Studio unavailable. Check run history before retrying a write."}))
    }
    fn invoke(&self, params: &mut Value, context: Value) -> Value {
        let Some(tool) = project_tools().find(|t| params["name"] == t.name()) else {
            return self.invoke_catalog(params, &context);
        };
        let mut args = params
            .get_mut("arguments")
            .map(Value::take)
            .unwrap_or_else(|| json!({}));
        if !tool.valid(&args) {
            return json!({"ok":false,"code":"invalid_argument","error":"Use the declared fields and the revision returned by study_sources or check_inspect"});
        }
        let key = args.as_object_mut().and_then(|o| o.remove("request_id"));
        let request = RequestId::generate();
        let id = key
            .as_ref()
            .and_then(Value::as_str)
            .unwrap_or(request.as_str());
        let op = match tool.suffix {
            "study_sources" => "study.sources",
            "study_preview" => "study.preview",
            "study_freeze" => "study.freeze",
            "study_compare" => "study.compare",
            "study_plan" => "study.plan",
            "study_findings" => "study.findings",
            "study_save_finding" => "study.save_finding",
            "study_export" => "study.export",

            "study_select" => "study.select",
            "study_trial" => "study.trial",
            "study_run" => "study.run",
            "study_evaluate" => "study.evaluate",
            "study_cancel" => "study.cancel",
            "check_inspect" => "check.inspect",
            "check_focus" => "check.focus",
            "check_preview" => "check.preview",
            "check_apply" => "check.apply",
            "check_discard" => "check.discard",
            "check_capture" => "check.capture",
            _ => return json!({"ok":false,"code":"denied"}),
        };
        let revision = args
            .as_object_mut()
            .and_then(|o| o.remove("revision"))
            .unwrap_or_else(|| context["revision"].clone());
        self.request_at(op, id, args, &revision)
    }
    fn invoke_catalog(&self, params: &mut Value, context: &Value) -> Value {
        let Some(tool) = catalog().iter().find(|t| t["name"] == params["name"]) else {
            return json!({"ok":false,"code":"denied","error":"Unknown Studio tool"});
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
        if let Some(path) = args["path"]
            .as_str()
            .filter(|p| !p.is_empty() && Path::new(p).is_relative())
        {
            let Some(folder) = context["folder"]
                .as_str()
                .filter(|p| Path::new(p).is_absolute())
            else {
                return json!({"ok":false,"code":"invalid_path","error":"Project has no local folder"});
            };
            // Joining against a Windows verbatim folder would resolve `..`
            // before the guards judge the path, silently rewriting an escape
            // attempt into a permitted one. Join against the plain form so
            // the caller's components reach the guards unchanged.
            let folder = if let Some(rest) = folder.strip_prefix(r"\\?\UNC\") {
                format!(r"\\{rest}")
            } else {
                folder
                    .strip_prefix(r"\\?\")
                    .map(str::to_owned)
                    .unwrap_or_else(|| folder.to_owned())
            };
            args["path"] = json!(Path::new(&folder).join(path));
        }
        self.request(tool["op"].as_str().unwrap_or_default(), id, args)
    }
    fn call_tool(&self, params: &mut Value) -> Value {
        if unbound(&params["name"]) {
            return self.invoke_catalog(params, &Value::Null);
        }
        let project = params
            .get_mut("arguments")
            .and_then(Value::as_object_mut)
            .and_then(|args| args.remove("project"));
        let Some(id) = project
            .as_ref()
            .and_then(Value::as_str)
            .filter(|id| !id.trim().is_empty())
        else {
            return json!({"ok":false,"code":"missing_project","error":"Pass a project ID from project_list or project_open_folder"});
        };
        let scoped = Adapter {
            data: self.data,
            project: Some(id),
        };
        let context = scoped.request("project.context", "context", json!({}));
        if context["ok"] != true {
            return context;
        }
        scoped.invoke(params, context)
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
            "tools/list" => {
                let mut available: Vec<_> = catalog().iter()
                    .map(|t| json!({"name":t["name"],"description":t["description"],"inputSchema":t["inputSchema"]}))
                    .chain(project_tools().map(|t|t.schema())).collect();
                for tool in &mut available {
                    if unbound(&tool["name"]) {
                        continue;
                    }
                    let schema = &mut tool["inputSchema"];
                    schema["properties"]["project"] = json!({"type":"string","minLength":1,"description":"Studio project ID from project_list or project_open_folder"});
                    let mut required = schema["required"]
                        .take()
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                    required.push(json!("project"));
                    schema["required"] = Value::Array(required);
                }
                json!({"tools":available})
            }
            "tools/call" => {
                let reply = self.call_tool(&mut req["params"]);
                json!({"isError":reply["ok"]!=true,"content":[{"type":"text","text":reply.to_string()}],"structuredContent":reply})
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

pub fn serve(data: &Path) -> io::Result<()> {
    let adapter = Adapter {
        data,
        project: None,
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
