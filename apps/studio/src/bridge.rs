//! View models exposed to QML. QML owns no SQL, no solver logic, no provider
//! secrets (PLAN §3). The controller only surfaces service state.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, project_status, cxx_name = "projectStatus")]
        #[qproperty(QString, execution_host, cxx_name = "executionHost")]
        #[qproperty(i32, active_jobs, cxx_name = "activeJobs")]
        #[qproperty(i32, queued_jobs, cxx_name = "queuedJobs")]
        #[qproperty(QString, investigation)]
        #[qproperty(bool, inspecting)]
        #[qproperty(bool, dispatch_case, cxx_name = "dispatchCase")]
        #[qproperty(QString, project_path, cxx_name = "projectPath")]
        #[qproperty(QString, project_name, cxx_name = "projectName")]
        #[qproperty(QString, project_revision, cxx_name = "projectRevision")]
        #[qproperty(QString, project_id, cxx_name = "projectId")]
        #[qproperty(QString, data_dir, cxx_name = "dataDir")]
        #[qproperty(i32, project_files, cxx_name = "projectFiles")]
        #[qproperty(QString, font_choice, cxx_name = "fontChoice")]
        #[qproperty(QString, body_family, cxx_name = "bodyFamily")]
        #[qproperty(QString, mono_family, cxx_name = "monoFamily")]
        #[qproperty(QStringList, font_families, cxx_name = "fontFamilies")]
        #[qproperty(bool, rail_collapsed, cxx_name = "railCollapsed")]
        #[qproperty(bool, reduce_motion, cxx_name = "reduceMotion")]
        #[namespace = "studio"]
        type AppController = super::AppControllerRust;

        /// Apply launcher options (--data-dir, --project) before bindings read state.
        #[qinvokable]
        fn initialize(self: Pin<&mut Self>);

        #[qinvokable]
        #[cxx_name = "openProject"]
        fn open_project(self: Pin<&mut Self>, path: &QUrl);

        /// Use an installed family for the interface; empty restores the
        /// bundled faces.
        #[qinvokable]
        #[cxx_name = "chooseFont"]
        fn choose_font(self: Pin<&mut Self>, family: &QString);

        /// Collapse the rail to its icons, or expand it; remembered per user.
        #[qinvokable]
        #[cxx_name = "collapseRail"]
        fn collapse_rail(self: Pin<&mut Self>, collapsed: bool);

        /// Swap states directly instead of animating them; remembered per user.
        #[qinvokable]
        #[cxx_name = "chooseReduceMotion"]
        fn choose_reduce_motion(self: Pin<&mut Self>, reduce: bool);

        #[qinvokable]
        #[cxx_name = "tryDispatch"]
        fn try_dispatch(self: Pin<&mut Self>);
        #[qinvokable]
        fn investigate(self: Pin<&mut Self>, operation: &QString, args: &QString);

        /// One Workbench operation, answered by `workbenchReply` with the
        /// caller's `tag`. Only `workbench.*` operations pass.
        #[qinvokable]
        fn workbench(self: Pin<&mut Self>, tag: &QString, operation: &QString, args: &QString);

        /// Ranks palette `items` (a JSON array) for `query`: every term must
        /// match a title, group or detail. Answers `[{item, score, hits}]`.
        #[qinvokable]
        fn search(self: &Self, query: &QString, items: &QString) -> QString;

        #[qsignal]
        #[cxx_name = "workbenchReply"]
        fn workbench_reply(self: Pin<&mut Self>, tag: QString, reply: QString);
    }
    impl cxx_qt::Threading for AppController {}
}

use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt::Threading;
use cxx_qt_lib::{QString, QStringList};
use std::path::PathBuf;

/// Property fields live here; CXX-Qt generates getters/setters/notify.
#[derive(Default)]
pub struct AppControllerRust {
    project_status: QString,
    generation: u64,
    execution_host: QString,
    active_jobs: i32,
    queued_jobs: i32,
    investigation: QString,
    inspecting: bool,
    dispatch_case: bool,
    project_path: QString,
    project_name: QString,
    project_revision: QString,
    project_files: i32,
    font_choice: QString,
    body_family: QString,
    mono_family: QString,
    font_families: QStringList,
    rail_collapsed: bool,
    reduce_motion: bool,
    project_id: QString,
    data_dir: QString,
    data_path: Option<PathBuf>,
}

impl qobject::AppController {
    pub fn initialize(mut self: Pin<&mut Self>) {
        let (data_dir, project) = launcher_options();
        let faces = crate::fonts::Faces::new(crate::fonts::saved_family(&data_dir));
        let settings = crate::settings::read(&data_dir);
        let collapsed = settings["rail_collapsed"] == true;
        let reduce_motion = settings["reduce_motion"] == true;
        self.as_mut()
            .set_data_dir(QString::from(data_dir.to_string_lossy().as_ref()));
        self.as_mut().rust_mut().data_path = Some(data_dir);
        self.as_mut().show_faces(faces);
        self.as_mut()
            .set_mono_family(QString::from(crate::fonts::MONO));
        self.as_mut().set_font_families(crate::fonts::families());
        self.as_mut().set_rail_collapsed(collapsed);
        self.as_mut().set_reduce_motion(reduce_motion);
        self.as_mut().set_execution_host(QString::from("local"));
        if let Some(path) = project {
            self.load(Some(path));
        }
    }

    pub fn open_project(mut self: Pin<&mut Self>, url: &cxx_qt_lib::QUrl) {
        if let Some(path) = url.to_local_file() {
            self.load(Some(PathBuf::from(path.to_string())));
        } else {
            self.as_mut()
                .set_project_status(QString::from("Select a local folder"));
        }
    }

    pub fn collapse_rail(mut self: Pin<&mut Self>, collapsed: bool) {
        if let Some(data) = self.data_path.as_deref() {
            let _ = crate::settings::write(data, "rail_collapsed", collapsed.into());
        }
        self.as_mut().set_rail_collapsed(collapsed);
    }

    pub fn choose_reduce_motion(mut self: Pin<&mut Self>, reduce: bool) {
        if let Some(data) = self.data_path.as_deref() {
            let _ = crate::settings::write(data, "reduce_motion", reduce.into());
        }
        self.as_mut().set_reduce_motion(reduce);
    }

    pub fn choose_font(self: Pin<&mut Self>, family: &QString) {
        let Some(data) = self.data_path.as_deref() else {
            return;
        };
        match crate::fonts::choose(data, &family.to_string()) {
            Ok(faces) => self.show_faces(faces),
            Err(err) => {
                self.set_project_status(QString::from(format!("Font not saved: {err}").as_str()))
            }
        }
    }

    fn show_faces(mut self: Pin<&mut Self>, faces: crate::fonts::Faces) {
        self.as_mut()
            .set_font_choice(QString::from(faces.chosen.as_str()));
        self.set_body_family(QString::from(faces.body.as_str()));
    }

    pub fn try_dispatch(self: Pin<&mut Self>) {
        self.load(None);
    }

    pub fn investigate(mut self: Pin<&mut Self>, operation: &QString, args: &QString) {
        use serde_json::{Value, json};
        use studio_service::client;
        if self.inspecting || !self.dispatch_case {
            return;
        }
        let op = operation.to_string();
        if !matches!(
            op.as_str(),
            "dispatch.inspect" | "preview_move" | "apply" | "discard" | "dispatch.capture"
        ) {
            return;
        }
        let Ok(args) = serde_json::from_str::<Value>(&args.to_string()) else {
            return;
        };
        let Some(data) = self.data_path.as_deref().map(std::path::Path::to_path_buf) else {
            return;
        };
        let generation = self.generation;
        let project = self.project_id.to_string();
        let revision = self.project_revision.to_string();
        self.as_mut().set_inspecting(true);
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let run = || -> std::io::Result<Value> {
                let socket = client::ensure_service(&data)?;
                let request = |name: &str, body: &Value| {
                    client::call(
                        &socket,
                        &json!({"v":1,"actor":"ui","op":name,"project":project,"expected_revision":revision,"id":studio_project::RequestId::generate(),"args":body}),
                    )
                };
                let reply = request(&op, &args)?;
                if reply["ok"] != true || op == "dispatch.inspect" {
                    return Ok(reply);
                }
                let mut now = request("dispatch.current", &json!({}))?;
                if op == "preview_move" && reply["diff"]["parent"] == now["active"] {
                    now["proposal"] = reply;
                }
                Ok(now)
            };
            let response = run()
                .unwrap_or_else(|e| json!({"error":e.to_string()}))
                .to_string();
            let _ = thread.queue(move |mut app| {
                if generation == app.generation {
                    app.as_mut()
                        .set_investigation(QString::from(response.as_str()));
                    app.set_inspecting(false);
                }
            });
        });
    }

    pub fn workbench(self: Pin<&mut Self>, tag: &QString, operation: &QString, args: &QString) {
        use serde_json::{Value, json};
        use studio_service::client;
        let op = operation.to_string();
        if !op.starts_with("workbench.") {
            return;
        }
        let Some(data) = self.data_path.as_deref().map(std::path::Path::to_path_buf) else {
            return;
        };
        let args = serde_json::from_str::<Value>(&args.to_string()).unwrap_or_else(|_| json!({}));
        let tag = tag.to_string();
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let reply = client::ensure_service(&data)
                .and_then(|socket| {
                    client::call(
                        &socket,
                        &json!({"v": 1, "actor": "ui", "op": op,
                                "id": studio_project::RequestId::generate(), "args": args}),
                    )
                })
                .unwrap_or_else(
                    |e| json!({"ok": false, "code": "service", "error": e.to_string()}),
                );
            // The status bar's job count follows the Workbench queue.
            let jobs = (op == "workbench.status")
                .then(|| {
                    let status = &reply["status"];
                    Some((status["solving"].as_i64()?, status["queued"].as_i64()?))
                })
                .flatten();
            let reply = reply.to_string();
            let _ = thread.queue(move |mut app| {
                if let Some((solving, queued)) = jobs {
                    app.as_mut().set_active_jobs(solving as i32);
                    app.as_mut().set_queued_jobs(queued as i32);
                }
                app.workbench_reply(QString::from(tag.as_str()), QString::from(reply.as_str()));
            });
        });
    }

    pub fn search(&self, query: &QString, items: &QString) -> QString {
        let items: Vec<serde_json::Value> =
            serde_json::from_str(&items.to_string()).unwrap_or_default();
        let fields = [("title", 1.0), ("group", 0.6), ("detail", 0.4)];
        let ranked = studio_project::search::search(&items, &query.to_string(), &fields);
        QString::from(serde_json::Value::from(ranked).to_string().as_str())
    }

    fn load(mut self: Pin<&mut Self>, path: Option<PathBuf>) {
        let Some(data) = self.data_path.as_deref().map(std::path::Path::to_path_buf) else {
            return;
        };
        let generation = self.generation + 1;
        self.as_mut().rust_mut().generation = generation;
        self.as_mut().set_inspecting(false);
        self.as_mut().set_dispatch_case(false);
        self.as_mut().set_investigation(QString::default());
        self.as_mut()
            .set_project_status(QString::from("Opening project…"));
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let result = studio_service::client::open_project(&data, path);
            let _ = thread.queue(move |mut app| {
                if app.generation != generation {
                    return;
                }
                let message = match result {
                    Ok(reply) if reply["ok"] == true => {
                        app.as_mut().set_project_name(QString::from(
                            reply["project"]["name"].as_str().unwrap_or_default(),
                        ));
                        app.as_mut().set_project_path(QString::from(
                            reply["project"]["path"].as_str().unwrap_or_default(),
                        ));
                        app.as_mut().set_project_id(QString::from(
                            reply["project"]["id"].as_str().unwrap_or_default(),
                        ));
                        app.as_mut().set_project_revision(QString::from(
                            reply["revision"]["id"].as_str().unwrap_or_default(),
                        ));
                        app.as_mut()
                            .set_project_files(reply["files"].as_i64().unwrap_or_default() as i32);
                        if reply["dispatch_case"] == true {
                            app.as_mut().set_dispatch_case(true);
                            app.as_mut().investigate(
                                &QString::from("dispatch.inspect"),
                                &QString::from("{}"),
                            );
                        }
                        String::new()
                    }
                    Ok(reply) => format!("Open failed: {}", reply["error"]),
                    Err(e) => format!("Open failed: {e}"),
                };
                app.set_project_status(QString::from(message.as_str()));
            });
        });
    }
}

/// Launcher options (PLAN §9 S01): --data-dir and --project are real options.
pub fn launcher_options() -> (PathBuf, Option<PathBuf>) {
    let mut data_dir = default_data_dir();
    let mut project = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--data-dir" => data_dir = args.next().map(PathBuf::from).unwrap_or(data_dir),
            "--project" => project = args.next().map(PathBuf::from),
            _ => {}
        }
    }
    (data_dir, project)
}

fn default_data_dir() -> PathBuf {
    if cfg!(windows) {
        return std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_default()
            .join("SolverForge")
            .join("Studio");
    }
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_default()
        .join("solverforge-studio")
}
