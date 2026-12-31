//! View models exposed to QML. QML owns no SQL, no solver logic, no provider
//! secrets. The controller only surfaces service state.

// Keep pasted JSON out of JavaScript's number conversion, including integer IDs.
fn workbench_args(op: &str, text: &str) -> Result<serde_json::Value, String> {
    use serde_json::Value;
    if text.trim().is_empty() {
        return Err(format!("The desktop supplied no arguments for {op}"));
    }
    let mut args: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if matches!(op, "workbench.dataset_check" | "workbench.dataset_create")
        && let Some(raw) = args.as_object_mut().and_then(|obj| obj.remove("plan_text"))
    {
        if ["plan", "path", "demo"]
            .iter()
            .any(|key| args.get(key).is_some())
        {
            return Err("Choose one dataset source".into());
        }
        let plan: Value = serde_json::from_str(raw.as_str().ok_or("Expected JSON text")?)
            .map_err(|e| format!("Invalid JSON: {e}"))?;
        if !plan.is_object() {
            return Err("A dataset must be a JSON object".into());
        }
        args["plan"] = plan;
    }
    Ok(args)
}

#[test]
fn pasted_plan_preserves_integer_ids_and_cannot_replace_another_source() {
    let text = r#"{"plan_text":"{\"id\":9007199254740993}"}"#;
    for op in ["workbench.dataset_check", "workbench.dataset_create"] {
        let args = workbench_args(op, text).unwrap();
        assert_eq!(args["plan"]["id"].as_u64(), Some(9007199254740993));
        assert!(args.get("plan_text").is_none());
        assert!(workbench_args(op, r#"{"plan_text":"{}","path":"x"}"#).is_err());
        assert!(workbench_args(op, r#"{"plan_text":"[]"}"#).is_err());
        assert!(
            workbench_args(op, r#"{"plan_text":"{"}"#)
                .unwrap_err()
                .contains("line 1")
        );
    }
}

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
        #[qproperty(QString, formulations)]
        #[qproperty(QString, review)]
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
        #[qproperty(bool, inspector_collapsed, cxx_name = "inspectorCollapsed")]
        #[qproperty(i32, inspector_width, cxx_name = "inspectorWidth")]
        #[qproperty(bool, rail_collapsed, cxx_name = "railCollapsed")]
        #[qproperty(bool, reduce_motion, cxx_name = "reduceMotion")]
        #[qproperty(QString, density)]
        #[qproperty(i32, interface_scale, cxx_name = "interfaceScale")]
        #[qproperty(i32, launch_scale, cxx_name = "launchScale")]
        #[qproperty(i32, text_scale, cxx_name = "textScale")]
        #[qproperty(QString, keymap)]
        #[qproperty(QStringList, user_settings, cxx_name = "userSettings")]
        #[qproperty(bool, checking_model, cxx_name = "checkingModel")]
        #[qproperty(bool, needs_rust, cxx_name = "needsRust")]
        #[qproperty(QString, model_error, cxx_name = "modelError")]
        #[qproperty(bool, pi_busy, cxx_name = "piBusy")]
        #[qproperty(QString, pi_detail, cxx_name = "piDetail")]
        #[qproperty(QString, gateway_host, cxx_name = "gatewayHost")]
        #[qproperty(QString, gateway_detail, cxx_name = "gatewayDetail")]
        #[qproperty(QString, gateway_methods, cxx_name = "gatewayMethods")]
        #[qproperty(bool, gateway_busy, cxx_name = "gatewayBusy")]
        #[qproperty(bool, gateway_remembered, cxx_name = "gatewayRemembered")]
        #[namespace = "studio"]
        type AppController = super::AppControllerRust;

        /// Apply launcher options (--data-dir, --project) before bindings read state.
        #[qinvokable]
        fn initialize(self: Pin<&mut Self>) -> QString;

        #[qinvokable]
        #[cxx_name = "openProject"]
        fn open_project(self: Pin<&mut Self>, path: &QUrl);

        #[qinvokable]
        #[cxx_name = "selectFolder"]
        fn select_folder(self: Pin<&mut Self>, path: &QString);

        #[qinvokable]
        #[cxx_name = "createFolder"]
        fn create_folder(self: Pin<&mut Self>, name: &QString, parent: &QUrl) -> QString;

        #[qinvokable]
        #[cxx_name = "rememberWorkspace"]
        fn remember_workspace(self: Pin<&mut Self>, id: &QString, page: &QString);

        #[qinvokable]
        #[cxx_name = "rememberAnalysis"]
        fn remember_analysis(self: Pin<&mut Self>, bookmark: &QString);
        #[qinvokable]
        #[cxx_name = "lastWorkspace"]
        fn last_workspace(self: &Self) -> QString;

        #[qinvokable]
        #[cxx_name = "checkModeling"]
        fn check_modeling(self: Pin<&mut Self>, pi: bool);
        #[qinvokable]
        #[cxx_name = "modelBriefFor"]
        fn model_brief_for(self: &Self, problem: &QString) -> QString;
        #[qinvokable]
        #[cxx_name = "configurePi"]
        fn configure_pi(self: Pin<&mut Self>, provider: &QString, key: &QString, logout: bool);
        #[qinvokable]
        #[cxx_name = "preferPi"]
        fn prefer_pi(self: Pin<&mut Self>, enabled: bool);
        #[qinvokable]
        #[cxx_name = "resumePi"]
        fn resume_pi(self: Pin<&mut Self>, project: &QString, enabled: bool);
        #[qinvokable]
        #[cxx_name = "forgetGateway"]
        fn forget_gateway(self: Pin<&mut Self>);
        #[qinvokable]
        #[cxx_name = "chooseGateway"]
        fn choose_gateway(
            self: Pin<&mut Self>,
            host: &QString,
            method: &QString,
            user: &QString,
            secret: &QString,
            remember: bool,
        );

        #[qinvokable]
        #[cxx_name = "clipboardImage"]
        fn clipboard_image(self: &Self) -> QString;

        #[qinvokable]
        #[cxx_name = "copyText"]
        fn copy_text(self: &Self, text: &QString);

        /// Shows a local folder in the file manager, or answers `folderMissing`.
        #[qinvokable]
        #[cxx_name = "openFolder"]
        fn open_folder(self: Pin<&mut Self>, path: &QString);

        #[qinvokable]
        #[cxx_name = "localPath"]
        fn local_path(self: &Self, url: &QUrl) -> QString;

        #[qinvokable]
        #[cxx_name = "enableHermes"]
        fn enable_hermes(self: Pin<&mut Self>, project: &QString, enabled: bool);

        #[qinvokable]
        #[cxx_name = "resumeAddress"]
        fn resume_address(self: &Self, project: &QString) -> QString;

        /// Use an installed family for the interface; empty restores the
        /// bundled faces.
        #[qinvokable]
        #[cxx_name = "chooseFont"]
        fn choose_font(self: Pin<&mut Self>, family: &QString);

        #[qinvokable]
        #[cxx_name = "collapseInspector"]
        fn collapse_inspector(self: Pin<&mut Self>, collapsed: bool);

        #[qinvokable]
        #[cxx_name = "resizeInspector"]
        fn resize_inspector(self: Pin<&mut Self>, width: i32);

        /// Collapse the rail to its icons, or expand it; remembered per user.
        #[qinvokable]
        #[cxx_name = "collapseRail"]
        fn collapse_rail(self: Pin<&mut Self>, collapsed: bool);

        #[qinvokable]
        #[cxx_name = "pinSession"]
        fn pin_session(self: Pin<&mut Self>, binding: &QString, pinned: bool);

        /// Swap states directly instead of animating them; remembered per user.
        #[qinvokable]
        #[cxx_name = "chooseReduceMotion"]
        fn choose_reduce_motion(self: Pin<&mut Self>, reduce: bool);

        /// Interface density, "comfortable" or "compact"; remembered per user.
        #[qinvokable]
        #[cxx_name = "chooseDensity"]
        fn choose_density(self: Pin<&mut Self>, density: &QString);

        /// Whole-window size in percent; Qt applies it when Studio next starts.
        #[qinvokable]
        #[cxx_name = "chooseInterfaceScale"]
        fn choose_interface_scale(self: Pin<&mut Self>, percent: i32);

        /// Text size in percent, applied at once; remembered per user.
        #[qinvokable]
        #[cxx_name = "chooseTextScale"]
        fn choose_text_scale(self: Pin<&mut Self>, percent: i32);

        /// Starts a new desktop with the same arguments; the caller then quits.
        /// The project service keeps running, so no job is interrupted.
        #[qinvokable]
        fn relaunch(self: &Self) -> bool;

        /// Forgets one desktop preference, or all appearance preferences when empty.
        #[qinvokable]
        #[cxx_name = "resetSetting"]
        fn reset_setting(self: Pin<&mut Self>, key: &QString);

        /// Every keyboard action with its defaults and current sequences.
        #[qinvokable]
        #[cxx_name = "keyActions"]
        fn key_actions(self: &Self) -> QString;

        /// Binds a JSON array of sequences to an action; answers why not,
        /// or an empty string.
        #[qinvokable]
        #[cxx_name = "bindKeys"]
        fn bind_keys(self: Pin<&mut Self>, action: &QString, sequences: &QString) -> QString;

        /// Restores an action's default sequences, or every action's when
        /// empty; answers why not, or an empty string.
        #[qinvokable]
        #[cxx_name = "resetKeys"]
        fn reset_keys(self: Pin<&mut Self>, action: &QString) -> QString;

        /// The stroke a key press makes ("Ctrl+P"), empty for a modifier.
        #[qinvokable]
        #[cxx_name = "keyStroke"]
        fn key_stroke(self: &Self, key: i32, modifiers: i32) -> QString;

        /// Version, license and notices for Settings → About.
        #[qinvokable]
        fn about(self: &Self) -> QString;

        #[qinvokable]
        #[cxx_name = "openSample"]
        fn open_sample(self: Pin<&mut Self>);
        #[qinvokable]
        fn investigate(self: Pin<&mut Self>, operation: &QString, args: &QString);

        /// One Workbench or settings operation, answered by `workbenchReply`
        /// with the caller's `tag`. Only `project.list`, `workbench.*` and `settings.*`
        /// operations pass.
        #[qinvokable]
        fn workbench(self: Pin<&mut Self>, tag: &QString, operation: &QString, args: &QString);

        /// Ranks palette `items` (a JSON array) for `query`: every term must
        /// match a title, group or detail. Answers `[{item, score, hits}]`.
        #[qinvokable]
        fn search(self: &Self, query: &QString, items: &QString) -> QString;

        /// The folder is gone, or no file manager took it.
        #[qsignal]
        #[cxx_name = "folderMissing"]
        fn folder_missing(self: Pin<&mut Self>, path: QString);

        #[qsignal]
        #[cxx_name = "projectLoaded"]
        fn project_loaded(self: Pin<&mut Self>, success: bool);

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
    mapped_files: serde_json::Value,
    formulations: QString,
    review: QString,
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
    inspector_collapsed: bool,
    inspector_width: i32,
    rail_collapsed: bool,
    reduce_motion: bool,
    density: QString,
    interface_scale: i32,
    launch_scale: i32,
    text_scale: i32,
    keymap: QString,
    user_settings: QStringList,
    checking_model: bool,
    needs_rust: bool,
    model_error: QString,
    pi_busy: bool,
    pi_detail: QString,
    gateway_host: QString,
    gateway_detail: QString,
    gateway_methods: QString,
    gateway_busy: bool,
    gateway_remembered: bool,
    project_id: QString,
    data_dir: QString,
    data_path: Option<PathBuf>,
}

impl qobject::AppController {
    pub fn initialize(mut self: Pin<&mut Self>) -> QString {
        let (data_dir, project) = launcher_options();
        let faces = crate::fonts::Faces::new(crate::fonts::saved_family(&data_dir));
        self.as_mut()
            .set_data_dir(QString::from(data_dir.to_string_lossy().as_ref()));
        self.as_mut().rust_mut().data_path = Some(data_dir);
        self.as_mut().show_faces(faces);
        self.as_mut()
            .set_mono_family(QString::from(crate::fonts::MONO));
        self.as_mut().set_font_families(crate::fonts::families());
        self.as_mut().show_settings();
        self.as_mut().set_execution_host(QString::from("local"));
        QString::from(project.unwrap_or_default().to_string_lossy().as_ref())
    }

    pub fn open_project(mut self: Pin<&mut Self>, url: &cxx_qt_lib::QUrl) {
        if let Some(path) = url.to_local_file() {
            self.load(Some(PathBuf::from(path.to_string())));
        } else {
            self.as_mut()
                .set_project_status(QString::from("Select a local folder"));
        }
    }

    pub fn clipboard_image(&self) -> QString {
        let Some(data) = &self.data_path else {
            return QString::default();
        };
        let folder = data.join("draft-images");
        if std::fs::create_dir_all(&folder).is_err() {
            return QString::default();
        }
        let path = folder.join(format!(
            "paste-{}.png",
            studio_project::RequestId::generate()
        ));
        let name = QString::from(path.to_string_lossy().as_ref());
        if crate::native::ffi::save_clipboard_image(&name) {
            name
        } else {
            QString::default()
        }
    }

    pub fn copy_text(&self, text: &QString) {
        crate::native::ffi::copy_text(text);
    }

    pub fn open_folder(self: Pin<&mut Self>, path: &QString) {
        if !crate::native::ffi::open_folder(path) {
            self.folder_missing(path.clone());
        }
    }

    pub fn local_path(&self, url: &cxx_qt_lib::QUrl) -> QString {
        url.to_local_file().unwrap_or_default()
    }

    pub fn prefer_pi(self: Pin<&mut Self>, enabled: bool) {
        self.remember("prefer_pi", enabled.into());
    }
    pub fn resume_pi(self: Pin<&mut Self>, project: &QString, enabled: bool) {
        if !project.is_empty() {
            self.remember(&format!("pi:{project}"), enabled.into());
        }
    }
    pub fn check_modeling(mut self: Pin<&mut Self>, pi: bool) {
        use studio_agent::modeling::{RUST, Toolkit};
        if self.checking_model {
            return;
        }
        self.as_mut().set_checking_model(true);
        self.as_mut().set_model_error(QString::default());
        self.as_mut().set_needs_rust(false);
        let qt = self.qt_thread();
        let data = PathBuf::from(self.data_dir.to_string());
        let host = self.gateway_host.to_string();
        std::thread::spawn(move || {
            let result = Toolkit::installed().and_then(|tools| tools.check()).and_then(|()| {
                if pi {
                    studio_agent::pi::executable()
                        .map(|_| ())
                        .map_err(|_| "Pi is missing. Repair the Studio installation.")
                } else {
                    crate::gateways::connect(&data, &host)
                        .map(studio_agent::Gateway::close)
                        .map_err(|_| "Connect Hermes in Settings → Connections or choose Pi for a new model.")
                }
            });
            let _ = qt.queue(move |mut app| {
                app.as_mut().set_needs_rust(result == Err(RUST));
                app.as_mut()
                    .set_model_error(QString::from(result.err().unwrap_or_default()));
                app.set_checking_model(false);
            });
        });
    }
    pub fn model_brief_for(&self, problem: &QString) -> QString {
        let Ok(tools) = studio_agent::modeling::Toolkit::installed() else {
            return QString::default();
        };
        QString::from(
            tools
                .brief(
                    &problem.to_string(),
                    &PathBuf::from(self.data_dir.to_string()),
                )
                .as_str(),
        )
    }
    pub fn configure_pi(mut self: Pin<&mut Self>, provider: &QString, key: &QString, logout: bool) {
        if self.pi_busy {
            return;
        }
        let Some(data) = self.data_path.clone() else {
            return;
        };
        let provider = provider.to_string();
        let key = key.to_string();
        self.as_mut().set_pi_busy(true);
        self.as_mut().set_pi_detail(QString::default());
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            use studio_agent::pi;
            let status = pi::executable()
                .and_then(|path| pi::login::configure(&path, &data, &provider, key, logout));
            let message = match status {
                Ok(()) if logout => format!("Pi removed the {provider} key."),
                Ok(()) => format!("Pi saved the {provider} key. Start or reconnect a Pi chat."),
                Err(err) => err.to_string(),
            };
            let _ = qt.queue(move |mut app| {
                app.as_mut().set_pi_busy(false);
                app.set_pi_detail(QString::from(message.as_str()));
            });
        });
    }
    pub fn forget_gateway(mut self: Pin<&mut Self>) {
        if self.gateway_busy || !self.gateway_remembered {
            return;
        }
        let Some(data) = self.data_path.clone() else {
            return;
        };
        self.as_mut().set_gateway_busy(true);
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let result =
                crate::gateways::forget(crate::settings::read(&data)["gateway_host"].take());
            let _ = thread.queue(move |mut app| {
                app.as_mut().set_gateway_busy(false);
                match result {
                    Ok(saved) => {
                        app.as_mut().remember("gateway_host", saved);
                        app.set_gateway_detail(QString::from(
                            "Saved sign-in removed. Current sessions stay connected.",
                        ));
                    }
                    Err(error) => app.set_gateway_detail(QString::from(error.to_string().as_str())),
                }
            });
        });
    }
    pub fn choose_gateway(
        mut self: Pin<&mut Self>,
        host: &QString,
        method: &QString,
        user: &QString,
        secret: &QString,
        remember: bool,
    ) {
        if self.gateway_busy {
            return;
        }
        let Some(data) = self.data_path.clone() else {
            return;
        };
        let host = host.to_string().trim().to_owned();
        let method = method.to_string();
        let user = user.to_string();
        let secret = secret.to_string();
        self.as_mut().set_gateway_busy(true);
        self.as_mut()
            .set_gateway_detail(QString::from("Connecting…"));
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let result = if !host.is_empty() && method.is_empty() {
                crate::gateways::discover(&host).map(|methods| {
                    (
                        None,
                        methods.to_string(),
                        "Sign in to this gateway".to_owned(),
                    )
                })
            } else {
                let saved = crate::settings::read(&data)["gateway_host"].take();
                crate::gateways::authenticate(saved, &host, &method, &user, secret, remember)
                    .map(|(value, detail)| (Some(value), String::new(), detail))
            };
            let _ = thread.queue(move |mut app| {
                app.as_mut().set_gateway_busy(false);
                match result {
                    Ok((value, methods, detail)) => {
                        if let Some(value) = value {
                            app.as_mut().remember("gateway_host", value);
                        }
                        app.as_mut()
                            .set_gateway_methods(QString::from(methods.as_str()));
                        app.set_gateway_detail(QString::from(detail.as_str()));
                    }
                    Err(error) => app.set_gateway_detail(QString::from(error.to_string().as_str())),
                }
            });
        });
    }

    pub fn last_workspace(&self) -> QString {
        let Some(data) = self.data_path.as_deref() else {
            return QString::default();
        };
        let settings = crate::settings::read(data);
        let mut workspace = settings["workspace"].clone();
        if settings["detached_analysis"].is_object() {
            if !workspace.is_object() {
                workspace = serde_json::json!({});
            }
            workspace["detached"] = settings["detached_analysis"].clone();
        }
        QString::from(workspace.to_string().as_str())
    }

    pub fn remember_analysis(self: Pin<&mut Self>, bookmark: &QString) {
        let Some(data) = self.data_path.as_deref() else {
            return;
        };
        let result = if bookmark.is_empty() {
            crate::settings::remove(data, "detached_analysis")
        } else {
            let Ok(value @ serde_json::Value::Object(_)) =
                serde_json::from_str(&bookmark.to_string())
            else {
                return;
            };
            crate::settings::write(data, "detached_analysis", value)
        };
        if let Err(error) = result {
            self.set_project_status(QString::from(
                format!("Analysis position not saved: {error}").as_str(),
            ));
        }
    }

    pub fn remember_workspace(self: Pin<&mut Self>, id: &QString, page: &QString) {
        let value = if id.is_empty() {
            serde_json::json!(false)
        } else {
            serde_json::json!({"id":id.to_string(),"page":page.to_string()})
        };
        self.remember("workspace", value);
    }

    pub fn create_folder(
        self: Pin<&mut Self>,
        name: &QString,
        parent: &cxx_qt_lib::QUrl,
    ) -> QString {
        let name = name.to_string();
        let name = name.trim();
        if matches!(name, "" | "." | "..")
            || name.contains(['/', '\\', ':'])
            || name.chars().any(char::is_control)
        {
            return QString::from("Use a project name, not a path.");
        }
        let base = if parent.is_empty() {
            let Some(data) = self.data_path.as_deref() else {
                return QString::from("Studio isn't ready.");
            };
            data.join("projects").join("managed")
        } else if let Some(path) = parent.to_local_file() {
            PathBuf::from(path.to_string())
        } else {
            return QString::from("Select a local folder.");
        };
        let path = base.join(name);
        if let Err(e) = std::fs::create_dir_all(&base).and_then(|_| std::fs::create_dir(&path)) {
            return QString::from(format!("Cannot create {name}: {e}").as_str());
        }
        self.load(Some(path));
        QString::default()
    }

    pub fn select_folder(self: Pin<&mut Self>, path: &QString) {
        self.load(Some(PathBuf::from(path.to_string())));
    }

    pub fn resume_address(&self, project: &QString) -> QString {
        let Some(data) = self.data_path.as_deref() else {
            return self.gateway_host.clone();
        };
        let preferences = crate::settings::read(data);
        let saved = &preferences[format!("hermes:{project}")];
        match saved.as_str() {
            Some("") => QString::default(),
            Some(origin) if studio_agent::GatewayAddress::parse(origin).is_ok() => {
                QString::from(origin)
            }
            Some(_) => QString::from("legacy"),
            None if saved == true && !self.gateway_host.is_empty() => QString::from("legacy"),
            None => self.gateway_host.clone(),
        }
    }

    pub fn enable_hermes(self: Pin<&mut Self>, project: &QString, enabled: bool) {
        let id = project.to_string();
        if !id.is_empty() {
            let value = if enabled {
                self.gateway_host.to_string().into()
            } else {
                false.into()
            };
            self.remember(&format!("hermes:{id}"), value);
        }
    }

    /// Shows the desktop settings as stored: each one's value, which the
    /// user set, and the keymap.
    fn show_settings(mut self: Pin<&mut Self>) {
        let Some(data) = self.data_path.as_deref().map(std::path::Path::to_path_buf) else {
            return;
        };
        let settings = crate::settings::read(&data);
        self.as_mut()
            .set_gateway_host(QString::from(crate::gateways::selected(&settings)));
        self.as_mut()
            .set_gateway_remembered(settings["gateway_host"]["remember"] == true);
        let mut set = QStringList::default();
        for key in settings.as_object().into_iter().flat_map(|s| s.keys()) {
            set.append(QString::from(key.as_str()));
        }
        self.as_mut()
            .set_inspector_collapsed(settings["inspector_collapsed"] == true);
        self.as_mut().set_inspector_width(
            settings["inspector_width"]
                .as_i64()
                .unwrap_or(420)
                .clamp(300, 800) as i32,
        );
        self.as_mut()
            .set_rail_collapsed(settings["rail_collapsed"] == true);
        self.as_mut()
            .set_reduce_motion(settings["reduce_motion"] == true);
        self.as_mut().set_density(QString::from(
            settings["density"].as_str().unwrap_or("comfortable"),
        ));
        self.as_mut().set_interface_scale(crate::settings::scale(
            &settings,
            crate::settings::INTERFACE_SCALE,
        ));
        self.as_mut()
            .set_launch_scale(crate::settings::launch_scale());
        self.as_mut().set_text_scale(crate::settings::scale(
            &settings,
            crate::settings::TEXT_SCALE,
        ));
        self.as_mut().set_user_settings(set);
        self.set_keymap(QString::from(
            crate::keys::keymap(&data).to_string().as_str(),
        ));
    }

    /// Stores a desktop setting; its default is forgotten instead, so the
    /// setting reads as default again.
    fn remember(mut self: Pin<&mut Self>, key: &str, value: serde_json::Value) {
        let default = match key {
            "inspector_width" => serde_json::json!(420),
            "density" => serde_json::json!("comfortable"),
            crate::settings::INTERFACE_SCALE | crate::settings::TEXT_SCALE => {
                serde_json::json!(100)
            }
            _ => serde_json::json!(false),
        };
        let saved = self.data_path.as_deref().map(|data| {
            if value == default {
                crate::settings::remove(data, key)
            } else {
                crate::settings::write(data, key, value)
            }
        });
        if let Some(Err(err)) = saved {
            let message = format!("Setting not saved: {err}");
            self.as_mut()
                .set_project_status(QString::from(message.as_str()));
        }
        self.show_settings();
    }

    pub fn pin_session(self: Pin<&mut Self>, binding: &QString, pinned: bool) {
        if !binding.is_empty() {
            self.remember(&format!("pin:{binding}"), pinned.into());
        }
    }

    pub fn collapse_inspector(self: Pin<&mut Self>, collapsed: bool) {
        self.remember("inspector_collapsed", collapsed.into());
    }

    pub fn resize_inspector(self: Pin<&mut Self>, width: i32) {
        self.remember("inspector_width", width.clamp(300, 800).into());
    }

    pub fn collapse_rail(self: Pin<&mut Self>, collapsed: bool) {
        self.remember("rail_collapsed", collapsed.into());
    }

    pub fn choose_reduce_motion(self: Pin<&mut Self>, reduce: bool) {
        self.remember("reduce_motion", reduce.into());
    }

    pub fn choose_density(self: Pin<&mut Self>, density: &QString) {
        let density = density.to_string();
        if matches!(density.as_str(), "comfortable" | "compact") {
            self.remember("density", density.into());
        }
    }

    pub fn choose_interface_scale(self: Pin<&mut Self>, percent: i32) {
        let key = crate::settings::INTERFACE_SCALE;
        self.remember(key, crate::settings::held(key, percent.into()).into());
    }

    pub fn choose_text_scale(self: Pin<&mut Self>, percent: i32) {
        let key = crate::settings::TEXT_SCALE;
        self.remember(key, crate::settings::held(key, percent.into()).into());
    }

    pub fn relaunch(&self) -> bool {
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        std::process::Command::new(exe)
            .args(std::env::args_os().skip(1))
            .spawn()
            .is_ok()
    }

    pub fn reset_setting(mut self: Pin<&mut Self>, key: &QString) {
        let Some(data) = self.data_path.as_deref().map(std::path::Path::to_path_buf) else {
            return;
        };
        let key = key.to_string();
        if key == "connections" {
            let settings = crate::settings::read(&data);
            for name in settings
                .as_object()
                .into_iter()
                .flat_map(|s| s.keys())
                .filter(|k| k.starts_with("hermes:") || k.starts_with("pi:") || *k == "prefer_pi")
            {
                if let Err(error) = crate::settings::remove(&data, name) {
                    self.as_mut().set_project_status(QString::from(
                        format!("Reset failed: {error}").as_str(),
                    ));
                    break;
                }
            }
        }
        let single = [key.as_str()];
        let keys: &[&str] = match key.as_str() {
            "" => &[
                "font_family",
                "density",
                "interface_scale",
                "text_scale",
                "reduce_motion",
                "rail_collapsed",
                "inspector_width",
                "inspector_collapsed",
            ],
            "font_family"
            | "density"
            | "interface_scale"
            | "text_scale"
            | "reduce_motion"
            | "rail_collapsed"
            | "inspector_width"
            | "inspector_collapsed" => &single,
            _ => &[],
        };
        for key in keys {
            let _ = crate::settings::remove(&data, key);
        }
        if keys.contains(&"font_family") {
            self.as_mut().choose_font(&QString::default());
        }
        self.show_settings();
    }

    pub fn key_actions(&self) -> QString {
        self.data_path
            .as_deref()
            .map_or_else(QString::default, |data| {
                QString::from(crate::keys::actions(data).to_string().as_str())
            })
    }

    pub fn bind_keys(self: Pin<&mut Self>, action: &QString, sequences: &QString) -> QString {
        let Some(data) = self.data_path.as_deref().map(std::path::Path::to_path_buf) else {
            return QString::default();
        };
        let sequences: Vec<String> =
            serde_json::from_str(&sequences.to_string()).unwrap_or_default();
        let outcome = crate::keys::bind(&data, &action.to_string(), &sequences);
        self.show_settings();
        QString::from(outcome.err().unwrap_or_default().as_str())
    }

    pub fn reset_keys(self: Pin<&mut Self>, action: &QString) -> QString {
        let Some(data) = self.data_path.as_deref().map(std::path::Path::to_path_buf) else {
            return QString::default();
        };
        let outcome = crate::keys::reset(&data, &action.to_string());
        self.show_settings();
        QString::from(outcome.err().unwrap_or_default().as_str())
    }

    pub fn key_stroke(&self, key: i32, modifiers: i32) -> QString {
        QString::from(crate::keys::stroke_of(key, modifiers).as_str())
    }

    pub fn about(&self) -> QString {
        let about = serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"),
            "service": studio_service::server::BUILD,
            "schema": studio_service::store::SCHEMA_VERSION,
            "data_dir_option": std::env::args().any(|a| a == "--data-dir"),
            "license": include_str!("../../../LICENSE"),
            "notice": include_str!("../../../NOTICE"),
            "fonts": [
                {"name": "Mona Sans", "license": include_str!("../fonts/licenses/MonaSans-OFL.txt")},
                {"name": "JetBrains Mono", "license": include_str!("../fonts/licenses/JetBrainsMono-OFL.txt")},
            ],
            "icons": include_str!("../assets/icons/LICENSE"),
        });
        QString::from(about.to_string().as_str())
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

    pub fn open_sample(self: Pin<&mut Self>) {
        self.load(None);
    }

    pub fn investigate(mut self: Pin<&mut Self>, operation: &QString, args: &QString) {
        use serde_json::{Value, json};
        use studio_service::client;
        let op = operation.to_string();
        let review = op.starts_with("formulation.");
        if self.inspecting || (!review && !self.dispatch_case) {
            return;
        }
        if !matches!(
            op.as_str(),
            "formulation.review"
                | "formulation.current"
                | "formulation.save_candidate"
                | "formulation.source"
                | "formulation.capture"
                | "formulation.replay"
                | "formulation.compare"
                | "check.inspect"
                | "check.import"
                | "check.current"
                | "check.preview"
                | "check.apply"
                | "check.discard"
                | "check.capture"
                | "check.correct_sample"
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
        let mapped_files = self.mapped_files.clone();
        self.as_mut().set_inspecting(true);
        if review {
            self.as_mut().set_review(QString::default());
        }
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
                let context = args
                    .get("file")
                    .map_or_else(|| json!({}), |file| json!({"file":file}));
                if op == "check.correct_sample" {
                    let current = request("check.current", &context)?;
                    if current["ok"] != true || current["regression"] != args["regression"] {
                        return Ok(current);
                    }
                    let result = studio_service::optimizer::replay::compare(&current);
                    let mut now = request("check.current", &context)?;
                    if now["ok"] == true
                        && now["regression"] == current["regression"]
                        && now["revision"] == current["revision"]
                    {
                        match result {
                            Ok(report) => now["comparison"] = report,
                            Err(error) => now["comparison_error"] = json!(error.to_string()),
                        }
                    }
                    return Ok(now);
                }
                let reply = request(&op, &args)?;
                if op == "check.import" && reply["ok"] != true {
                    let mut now = request("check.current", &context)?;
                    if let Some(violations) = reply["error"]
                        .as_str()
                        .and_then(|text| serde_json::from_str::<Vec<Value>>(text).ok())
                        .filter(|rows| {
                            rows.iter().all(|row| {
                                row["contributors"].is_array() && row["constraint"].is_string()
                            })
                        })
                    {
                        now["import_violations"] = Value::Array(violations);
                    } else {
                        now["import_error"] = reply["error"].clone();
                    }
                    return Ok(now);
                }
                if op == "formulation.current" && reply["restored"] == false {
                    return request(
                        "formulation.review",
                        &json!({"file":args["file"],"mode":"inspect"}),
                    );
                }
                if review
                    || reply["ok"] != true
                    || matches!(op.as_str(), "check.inspect" | "check.current")
                {
                    return Ok(reply);
                }
                let mut now = request("check.current", &context)?;
                if op == "check.preview" && reply["diff"]["parent"] == now["active"] {
                    now["proposal"] = reply;
                }
                Ok(now)
            };
            let mut response = run().unwrap_or_else(|e| json!({"error":e.to_string()}));
            if !review && response["ok"] != true {
                response["mapped_files"] = mapped_files;
                response["file"] = args["file"].clone();
            }
            let response = response.to_string();
            let _ = thread.queue(move |mut app| {
                if generation == app.generation {
                    if review {
                        app.as_mut().set_review(QString::from(response.as_str()));
                    } else {
                        app.as_mut()
                            .set_investigation(QString::from(response.as_str()));
                    }
                    app.set_inspecting(false);
                }
            });
        });
    }

    pub fn workbench(self: Pin<&mut Self>, tag: &QString, operation: &QString, args: &QString) {
        use serde_json::{Value, json};
        use studio_service::client;
        let op = operation.to_string();
        if !(matches!(
            op.as_str(),
            "project.list"
                | "formulation.list"
                | "formulation.versions"
                | "formulation.link"
                | "directory.select"
                | "project.rename"
                | "conversation.list"
                | "artifact.list"
                | "artifact.get"
        ) || op.starts_with("workbench.")
            || op.starts_with("problem.")
            || op.starts_with("settings."))
        {
            return;
        }
        let Some(data) = self.data_path.as_deref().map(std::path::Path::to_path_buf) else {
            return;
        };
        let args = args.to_string();
        let tag = tag.to_string();
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let reply = match workbench_args(&op, &args) {
                Err(message) => Ok(json!({"ok":false,"code":"invalid_argument","error":message})),
                Ok(body @ Value::Object(_)) => client::request(&data, &op, None, body),
                _ => Ok(
                    json!({"ok":false,"code":"invalid_argument","error":"Expected a JSON object"}),
                ),
            }
            .unwrap_or_else(|e| json!({"ok":false,"code":"service","error":e.to_string()}));
            // The status bar's job count follows the Workbench queue.
            let jobs = (op == "workbench.watch")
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
        self.as_mut().set_inspecting(true);

        self.as_mut()
            .set_project_status(QString::from("Opening directory…"));
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let result = match path {
                Some(folder) => studio_service::client::open_project(&data, &folder),
                None => studio_service::client::open_sample(&data),
            };
            let _ = thread.queue(move |mut app| {
                if app.generation != generation {
                    return;
                }
                app.as_mut().set_inspecting(false);
                let message = match result {
                    Ok(reply)
                        if reply["ok"] == true
                            && !app.project_id.is_empty()
                            && reply["project"]["id"] != app.project_id.to_string() =>
                    {
                        "Directory identity changed".to_owned()
                    }
                    Ok(reply)
                        if reply["ok"] == true
                            && reply["revision"]["id"] == app.project_revision.to_string() =>
                    {
                        String::new()
                    }
                    Ok(reply) if reply["ok"] == true => {
                        app.as_mut().rust_mut().mapped_files = reply["mapped_files"].clone();
                        app.as_mut().set_dispatch_case(false);
                        app.as_mut().set_investigation(QString::default());
                        app.as_mut().set_review(QString::default());
                        app.as_mut().set_formulations(QString::from(
                            reply["formulations"].to_string().as_str(),
                        ));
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
                        app.as_mut().set_project_files(
                            reply["formulations"]
                                .as_array()
                                .map_or(0, |files| files.len() as i32),
                        );
                        if reply["dispatch_case"] == true {
                            app.as_mut().set_dispatch_case(true);
                            app.as_mut()
                                .investigate(&QString::from("check.inspect"), &QString::from("{}"));
                        }
                        String::new()
                    }
                    Ok(reply) => format!("Open failed: {}", reply["error"]),
                    Err(e) => format!("Open failed: {e}"),
                };
                app.as_mut()
                    .set_project_status(QString::from(message.as_str()));
                app.project_loaded(message.is_empty());
            });
        });
    }
}

/// Launcher options: --data-dir and --project are real options.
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
