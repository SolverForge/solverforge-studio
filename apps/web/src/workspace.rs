//! Private, single-owner appliance. Never proxy arbitrary IPC or Pi RPC.
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::post,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io,
    path::{Path, PathBuf},
    sync::Arc,
};
use studio_project::RequestId;
use studio_service::client;
use subtle::ConstantTimeEq;
use tokio::sync::Semaphore;

const HOST: &str = "127.0.0.1:8087";
const ORIGIN: &str = "http://127.0.0.1:8087";
const DATA: &str = "/data";

const SERVICE: &str = "/data/state";

fn claim(data: &Path) -> io::Result<std::fs::File> {
    let file = std::fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(data.join("studio.lock"))?;
    file.try_lock()
        .map_err(|e| io::Error::other(format!("Cannot claim workspace: {e}")))?;
    if data.join("service.db").try_exists()? {
        return Err(io::Error::other(
            "Pre-release database detected. Keep this volume intact and choose a new STUDIO_WEB_VOLUME.",
        ));
    }
    Ok(file)
}

// Created under the exclusive lock. This public identifier is not a credential.
fn volume_id(data: &Path) -> io::Result<String> {
    let path = data.join("volume.id");
    if !path.try_exists()? {
        let mut file = tempfile::NamedTempFile::new_in(data)?;
        std::io::Write::write_all(&mut file, RequestId::generate().as_str().as_bytes())?;
        file.as_file().sync_all()?;
        file.persist_noclobber(&path).map_err(|e| e.error)?;
    }
    let id = std::fs::read_to_string(path)?;
    if !id
        .strip_prefix("req-")
        .is_some_and(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(io::Error::other("Invalid volume identity"));
    }
    Ok(id)
}

pub fn attach(app: Router) -> io::Result<Router> {
    let secret = std::fs::read_to_string("/run/secrets/studio-owner")?;
    let token = secret.trim_end();
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(io::Error::other("Expected a 32-byte hex owner token"));
    }
    let expected = format!("Basic {}", STANDARD.encode(format!("studio:{token}")));
    let lock = claim(Path::new(DATA))?;
    let volume = volume_id(Path::new(DATA))?;
    let socket = client::ensure_service(Path::new(SERVICE))?;
    let studio = Arc::new(Studio {
        _lock: lock,
        socket,
        chats: chat::Chats::default(),
        slots: Arc::new(Semaphore::new(16)),
    });
    Ok(app
        .merge(
            Router::new()
                .route(
                    "/api/volume",
                    axum::routing::get(move || async move {
                        ([(header::CACHE_CONTROL, "no-store")], volume)
                    }),
                )
                .route("/api/ui", post(dispatch))
                .layer(DefaultBodyLimit::max(16 * 1024 * 1024))
                .with_state(studio),
        )
        .layer(middleware::from_fn_with_state(expected, authorize)))
}

async fn authorize(State(expected): State<String>, req: Request, next: Next) -> Response {
    let h = req.headers();
    if h.get(header::HOST).is_none_or(|v| v != HOST)
        || (req.method() == "POST" && h.get(header::ORIGIN).is_none_or(|v| v != ORIGIN))
        || h.get("sec-fetch-site")
            .is_some_and(|s| s != "same-origin" && s != "none")
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !h
        .get(header::AUTHORIZATION)
        .is_some_and(|v| bool::from(v.as_bytes().ct_eq(expected.as_bytes())))
    {
        return (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Basic realm=\"Studio\"")],
        )
            .into_response();
    }
    let mut response = next.run(req).await;
    response
        .headers_mut()
        .insert(header::X_FRAME_OPTIONS, "DENY".parse().unwrap());
    response
}

#[cfg(target_os = "linux")]
mod archive;
mod chat;
mod transfer;
struct Studio {
    _lock: std::fs::File,
    chats: chat::Chats,
    socket: PathBuf,
    slots: Arc<Semaphore>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Action {
    id: RequestId,
    op: String,
    project: Option<String>,
    revision: Option<String>,
    args: Value,
}

async fn dispatch(State(studio): State<Arc<Studio>>, Json(action): Json<Action>) -> Response {
    let Ok(slot) = studio.slots.clone().try_acquire_owned() else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    let reply = tokio::task::spawn_blocking(move || {
        let _slot = slot;
        studio
            .execute(action)
            .unwrap_or_else(|e| json!({"ok":false,"error":e.to_string()}))
    })
    .await
    .unwrap_or_else(|_| json!({"ok":false,"error":"Worker stopped"}));
    ([(header::CACHE_CONTROL, "no-store")], Json(reply)).into_response()
}

fn project_path(data: &Path, name: &str, create: bool) -> io::Result<PathBuf> {
    let root = data.join("projects");
    std::fs::create_dir_all(&root)?;
    if root.canonicalize()? != root {
        return Err(io::Error::other("Invalid projects root"));
    }
    if create {
        if matches!(name, "" | "." | "..")
            || name.contains(['/', ':', '\\'])
            || name.chars().any(char::is_control)
        {
            return Err(io::Error::other("Expected a project name"));
        }
        let folder = root.join(name);
        std::fs::create_dir(&folder)?;
        return Ok(folder);
    }
    let folder = Path::new(name).canonicalize()?;
    if folder == root || !folder.starts_with(root) || !folder.is_dir() {
        return Err(io::Error::other("Choose a folder in /data/projects"));
    }
    Ok(folder)
}

impl Studio {
    fn execute(&self, action: Action) -> io::Result<Value> {
        let Action {
            id,
            op,
            project,
            revision,
            args,
        } = action;
        let data = Path::new(DATA);
        if !id
            .as_str()
            .strip_prefix("req-")
            .is_some_and(|s| s.len() == 32 && s.bytes().all(|c| c.is_ascii_hexdigit()))
            || !args.is_object()
        {
            return Err(io::Error::other("Invalid UI request"));
        }
        match op.as_str() {
            "pi.attach" | "pi.modeling" | "pi.configure" | "pi.prompt" | "pi.events"
            | "pi.advance" | "pi.stop" | "pi.rename" | "pi.model" => {
                self.chats.call(op, project, args)
            }
            "workbench.dataset_create" | "workbench.dataset_check" if args["path"].is_null() => {
                client::ui_call(&self.socket, &id, &op, None, None, &args)
            }
            "workbench.model_upload" => {
                let folder = transfer::upload(data, &args)?;
                Ok(json!({"ok":true,"path":folder}))
            }
            "workbench.model_register" | "workbench.model_preview" => {
                let mut args = args;
                let folder = project_path(data, args["path"].as_str().unwrap_or_default(), false)?;
                args["path"] = json!(folder);
                client::ui_call(&self.socket, &id, &op, None, None, &args)
            }
            "workbench.variant_create" => {
                let mut args = args;
                let name = args["path"].as_str().unwrap_or_default();
                let root = data.join("projects");
                if root.canonicalize()? != root
                    || name.is_empty()
                    || name.starts_with('.')
                    || name.contains(['/', ':', '\\'])
                    || name.chars().any(char::is_control)
                {
                    return Err(io::Error::other(
                        "Choose a new folder name in this workspace",
                    ));
                }
                args["path"] = json!(root.join(name));
                client::ui_call(&self.socket, &id, &op, None, None, &args)
            }
            "workbench.model_build"
            | "workbench.model_remove"
            | "workbench.variant_source"
            | "workbench.variant_draft_save"
            | "workbench.variant_drafts"
            | "workbench.variant_draft_discard"
            | "workbench.variant_review"
            | "workbench.variant_check"
            | "workbench.optimizer_preview"
            | "workbench.tile"
            | "workbench.roads" => client::ui_call(&self.socket, &id, &op, None, None, &args),
            #[cfg(target_os = "linux")]
            "project.download" => archive::project(data, args["path"].as_str().unwrap_or_default()),
            "project.upload" => {
                client::open_project(Path::new(SERVICE), &transfer::upload(data, &args)?)
            }
            "directory.select" => {
                let folder = transfer::upload(data, &args)?;
                client::ui_call(&self.socket, &id, &op, None, None, &json!({"path":folder}))
            }
            "workbench.export_dispatch"
            | "workbench.export_optimizer"
            | "workbench.profile_export"
            | "workbench.export" => transfer::export(&self.socket, &id, &op, args),
            "check.import" | "workbench.profile_import" => transfer::import(
                &self.socket,
                &id,
                &op,
                project.as_deref(),
                revision.as_deref(),
                args,
            ),
            "project.sample" => client::open_sample_in(Path::new(SERVICE), &data.join("projects")),
            "project.open" | "project.create" => {
                let folder = project_path(
                    data,
                    args["path"].as_str().unwrap_or_default(),
                    op == "project.create",
                )?;
                client::open_project(Path::new(SERVICE), &folder)
            }
            op if client::is_investigation(op) => client::investigate(
                &self.socket,
                &id,
                project.as_deref().unwrap_or_default(),
                revision.as_deref().unwrap_or_default(),
                op,
                &args,
            ),
            "project.list"
            | "project.rename"
            | "conversation.list"
            | "formulation.list"
            | "formulation.versions"
            | "formulation.link"
            | "artifact.list"
            | "artifact.get"
            | "problem.list"
            | "problem.get"
            | "problem.create"
            | "problem.update"
            | "problem.delete"
            | "problem.activity"
            | "problem.link"
            | "problem.unlink"
            | "problem.prefer"
            | "problem.targets"
            | "settings.get"
            | "settings.set"
            | "settings.reset"
            | "settings.keyboard"
            | "settings.dismiss_archive"
            | "settings.set_map_style"
            | "settings.map_style"
            | "workbench.status"
            | "workbench.watch"
            | "workbench.models"
            | "workbench.model"
            | "workbench.runs"
            | "workbench.run"
            | "workbench.run_update"
            | "workbench.solve"
            | "workbench.cancel"
            | "workbench.datasets"
            | "workbench.dataset"
            | "workbench.dataset_table"
            | "workbench.dataset_update"
            | "workbench.dataset_delete"
            | "workbench.dataset_patch"
            | "workbench.explain"
            | "workbench.impact"
            | "workbench.compare"
            | "workbench.compatible"
            | "workbench.related"
            | "workbench.trends"
            | "workbench.settings"
            | "workbench.view"
            | "workbench.draft_save"
            | "workbench.draft_delete"
            | "workbench.drafts"
            | "workbench.draft_submit"
            | "workbench.experiments"
            | "workbench.experiment"
            | "workbench.experiment_plan"
            | "workbench.experiment_create"
            | "workbench.experiment_cancel"
            | "workbench.experiment_delete"
            | "workbench.profile_default"
            | "workbench.profile_save"
            | "workbench.profile_delete"
            | "workbench.fill"
            | "workbench.fill_apply"
            | "workbench.move_apply"
            | "workbench.move_preview"
            | "workbench.changes"
            | "workbench.edits"
            | "workbench.evaluate" => client::ui_call(&self.socket, &id, &op, None, None, &args),
            _ => Err(io::Error::other("Unavailable in this browser workspace")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn browser_storage_follows_the_volume() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let id = volume_id(a.path()).unwrap();
        assert_eq!(id, volume_id(a.path()).unwrap());
        assert_ne!(id, volume_id(b.path()).unwrap());
    }
    #[test]
    fn exclusive_volume_until_last_owner_exits() {
        let root = tempfile::tempdir().unwrap();
        let owner = claim(root.path()).unwrap();
        assert!(claim(root.path()).is_err());
        drop(owner);
        assert!(claim(root.path()).is_ok());
        std::fs::write(root.path().join("service.db"), b"legacy").unwrap();
        assert!(claim(root.path()).is_err());
    }
    #[test]
    fn projects_stay_under_the_volume() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().canonicalize().unwrap();
        for path in ["", "..", "/etc", "../a", "a/b"] {
            assert!(project_path(&data, path, true).is_err())
        }
        let folder = project_path(&data, "Vans", true).unwrap();
        assert_eq!(
            project_path(&data, folder.to_str().unwrap(), false).unwrap(),
            folder
        );
        assert!(project_path(&data, "Vans", true).is_err());
        assert!(project_path(&data, data.to_str().unwrap(), false).is_err());
        #[cfg(unix)]
        {
            let escape = folder.join("link");
            std::os::unix::fs::symlink(&data, &escape).unwrap();
            assert!(project_path(&data, escape.to_str().unwrap(), false).is_err());
        }
    }
}
