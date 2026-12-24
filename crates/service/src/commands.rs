//! One-shot terminal commands share project context and operations with the desktop.
use crate::client;
use serde_json::{Value, json};
use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;
use studio_project::RequestId;

/// Tool definitions advertised by the Studio service.
fn catalog() -> &'static [Value] {
    static TOOLS: OnceLock<Vec<Value>> = OnceLock::new();
    TOOLS.get_or_init(|| {
        let mut tools:Vec<Value>=serde_json::from_str(include_str!("commands.json")).expect("command schemas");
        for tool in &mut tools {
            if matches!(tool["name"].as_str(),Some("solve"|"evaluate"|"run_preview")) {
                tool["inputSchema"]["properties"]["model"]=json!({"type":"string","description":"Optimizer model from version_choices; supply build too."});
                tool["inputSchema"]["properties"]["build"]=json!({"type":"string","description":"Exact compatible build digest for the selected optimizer."});
            }
            if matches!(tool["name"].as_str(),Some("experiment_plan"|"experiment_create")) {
                tool["inputSchema"]["properties"]["checks"]=json!({"type":"object","additionalProperties":{"type":"string"},"description":"Dataset ID to review artifact from inputs[].checks[].association.artifact. Required for ambiguous inputs."});
            }
            if tool["name"]=="experiment_create" {tool["inputSchema"]["properties"]["accept_checks"]=json!({"type":"boolean","description":"Accept the exact formulation checks and owners shown by experiment_plan. Requires its preview_token."});}
            if tool["name"]=="model" {tool["inputSchema"]["properties"]["include_versions"]=json!({"type":"boolean"});}
            if matches!(tool["op"].as_str(),Some("workbench.dataset_delete"|"workbench.model_remove"|"workbench.profile_delete"|"workbench.experiment_delete"|"problem.delete")) {
                tool["inputSchema"]["properties"]["impact_token"]=json!({"type":"string","description":"Token returned by impact for the reviewed record."});
            }
            if matches!(tool["name"].as_str(),Some("solve"|"evaluate"|"run_preview"|"experiment_plan"|"experiment_create"|"model_register"|"dataset_patch"|"dataset_create"|"move_apply"|"fill_apply")){
                let props=&mut tool["inputSchema"]["properties"];
                props["problem"]=json!({"type":"string","description":"Optional Problem ID. Supply problem_revision with it."});
                props["problem_revision"]=json!({"type":"integer","minimum":1});
            }
            if matches!(tool["name"].as_str(),Some("solve"|"evaluate"|"experiment_create")) {
                tool["inputSchema"]["properties"]["preview_token"]=json!({"type":"string","description":"Token returned by run_preview or experiment_plan. Reject changes since preview."});
            }
        }
        tools
    })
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
        Some("project_list" | "project_open_folder" | "formulation_list")
    ) || name.as_str().is_some_and(|n| n.starts_with("problem_"))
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
            | "formulation.current"
            | "formulation.source"
            | "formulation.review"
            | "formulation.save_candidate"
            | "check.inspect"
            | "check.focus"
            | "check.preview"
            | "check.apply"
            | "check.discard"
            | "check.capture"
    ) || catalog().iter().any(|tool| tool["op"] == op)
}
fn project_tools() -> impl Iterator<Item = Tool> {
    let receipt: &'static [(&str, &str)] = &[
        ("revision", "string"),
        ("file", "string"),
        ("preview", "string"),
        ("digest", "string"),
        ("request_id", "string"),
    ];
    [
        Tool {suffix:"check_formulation_current",description:"Restore a saved review for the current file and revision, including candidate targets. Does not solve.",fields:&[("file","string"),("revision","string")],required:&["file"]},
        Tool {suffix:"check_formulation_source",description:"Read the recorded source at a one-based line, optionally checking its digest.",fields:&[("file","string"),("revision","string"),("line","integer"),("digest","string"),("part","integer")],required:&["file","line"]},
        Tool {suffix:"check_formulation_review",description:"Inspect or solve the original formulation, or check an assignment or a finished solve. Pass candidate with mapping_digest, and candidate_run with id and plan_digest for a solve.",fields:&[("revision","string"),("file","string"),("mode","string"),("candidate","object"),("candidate_run","object"),("limits","object"),("values","array"),("request_id","string")],required:&["revision","file","mode","request_id"]},
        Tool {suffix:"check_formulation_save",description:"Set link_only to true to associate a verified review with this exact input revision, false to create a corrected dataset.",fields:&[("revision","string"),("file","string"),("review","string"),("artifact","string"),("link_only","boolean"),("problem","string"),("problem_revision","integer"),("request_id","string")],required:&["revision","file","review","artifact","link_only","request_id"]},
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
        self.suffix.to_owned()
    }
    fn schema(&self) -> Value {
        let mut properties = json!({});
        for &(name, kind) in self.fields {
            properties[name] = match name {
                "values" => json!({"type":"array","items":{"type":"number"}}),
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
                            "array" if key == "values" => {
                                v.as_array().is_some_and(|a| a.iter().all(Value::is_number))
                            }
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
        client::ensure_service(self.data).and_then(|socket|client::call(&socket,&json!({"v":1,"id":id,"actor":"cli","project":self.project,"op":op,"args":args,"expected_revision":revision})))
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
            return json!({"ok":false,"code":"invalid_argument","error":"Use the declared fields and the revision returned by check_inspect"});
        }
        let key = args.as_object_mut().and_then(|o| o.remove("request_id"));
        let request = RequestId::generate();
        let id = key
            .as_ref()
            .and_then(Value::as_str)
            .unwrap_or(request.as_str());
        let op = match tool.suffix {
            "check_formulation_current" => "formulation.current",
            "check_formulation_source" => "formulation.source",
            "check_formulation_review" => "formulation.review",
            "check_formulation_save" => "formulation.save_candidate",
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
        if project.is_none() && catalog().iter().any(|t| t["name"] == params["name"]) {
            return self.invoke_catalog(params, &Value::Null);
        }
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
}

/// The same operation names and schemas used by `call`.
pub fn list() -> Value {
    let mut available: Vec<_> = catalog().iter()
                    .map(|t| json!({"name":t["name"],"description":t["description"],"inputSchema":t["inputSchema"]}))
                    .chain(project_tools().map(|t|t.schema())).collect();
    for tool in &mut available {
        if unbound(&tool["name"]) {
            continue;
        }
        let needs_snapshot = project_tools().any(|t| tool["name"] == t.name());
        let schema = &mut tool["inputSchema"];
        schema["properties"]["project"] = json!({"type":"string","minLength":1,"description":"Directory ID for relative paths from project_list or project_open_folder"});
        let mut required = schema["required"]
            .take()
            .as_array()
            .cloned()
            .unwrap_or_default();
        if needs_snapshot {
            required.push(json!("project"));
        }
        schema["required"] = Value::Array(required);
    }
    json!({"ok":true,"tools":available})
}

/// One command per process. Keep paths and private inputs out of argv.
pub fn call(data: &Path, name: &str, input: impl Read) -> Value {
    const LIMIT: u64 = 1024 * 1024;
    let mut bytes = Vec::new();
    if input.take(LIMIT + 1).read_to_end(&mut bytes).is_err() || bytes.len() as u64 > LIMIT {
        return json!({"ok":false,"code":"invalid_argument","error":"Expected at most 1 MiB on stdin"});
    }
    let Ok(Value::Object(arguments)) = serde_json::from_slice(&bytes) else {
        return json!({"ok":false,"code":"invalid_argument","error":"Pass one JSON object on stdin"});
    };
    Adapter {
        data,
        project: None,
    }
    .call_tool(&mut json!({"name":name,"arguments":arguments}))
}
