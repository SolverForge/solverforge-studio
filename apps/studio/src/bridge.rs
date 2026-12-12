//! View models exposed to QML. QML owns no SQL, no solver logic, no provider
//! secrets (PLAN §3). The controller only surfaces service state.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, backend_state, cxx_name = "backendState")]
        #[qproperty(QString, execution_host, cxx_name = "executionHost")]
        #[qproperty(i32, active_jobs, cxx_name = "activeJobs")]
        #[qproperty(QString, project_path, cxx_name = "projectPath")]
        #[qproperty(QString, project_name, cxx_name = "projectName")]
        #[namespace = "studio"]
        type AppController = super::AppControllerRust;

        /// Apply launcher options (--data-dir, --project) before bindings read state.
        #[qinvokable]
        fn initialize(self: Pin<&mut Self>);

        #[qinvokable]
        #[cxx_name = "openProject"]
        fn open_project(self: Pin<&mut Self>, path: &QString);

        /// Gateway discovery arrives with crates/agent; until a handshake
        /// succeeds the state stays honestly "not connected".
        #[qinvokable]
        #[cxx_name = "connectBackend"]
        fn connect_backend(self: Pin<&mut Self>);

        /// First-launch affordance: a throwaway dispatch project in the data dir.
        #[qinvokable]
        #[cxx_name = "tryDispatch"]
        fn try_dispatch(self: Pin<&mut Self>);
    }
}

use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use std::path::PathBuf;

/// Property fields live here; CXX-Qt generates getters/setters/notify.
#[derive(Default)]
pub struct AppControllerRust {
    backend_state: QString,
    execution_host: QString,
    active_jobs: i32,
    project_path: QString,
    project_name: QString,
    data_dir: Option<PathBuf>,
}

impl qobject::AppController {
    pub fn initialize(mut self: Pin<&mut Self>) {
        let (data_dir, project) = launcher_options();
        std::fs::create_dir_all(&data_dir).expect("create data dir");
        self.as_mut().rust_mut().data_dir = Some(data_dir);
        self.as_mut()
            .set_backend_state(QString::from("not connected"));
        self.as_mut().set_execution_host(QString::from("local"));
        self.as_mut().set_active_jobs(0);
        self.as_mut().set_project_path(QString::from(""));
        if let Some(path) = project {
            let path = path.to_string_lossy().into_owned();
            self.as_mut().open_project(&QString::from(&path));
        }
    }

    pub fn open_project(mut self: Pin<&mut Self>, path: &QString) {
        let path = path.to_string();
        if path.is_empty() {
            return;
        }
        let name = PathBuf::from(&path)
            .file_name()
            .map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
        self.as_mut().set_project_path(QString::from(&path));
        self.as_mut().set_project_name(QString::from(&name));
    }

    pub fn connect_backend(mut self: Pin<&mut Self>) {
        let state = studio_service::client::ensure_connected();
        self.as_mut().set_backend_state(QString::from(state));
    }

    pub fn try_dispatch(mut self: Pin<&mut Self>) {
        let dir = self
            .as_mut()
            .rust_mut()
            .data_dir
            .get_or_insert_with(|| PathBuf::from("."))
            .join("projects/dispatch");
        std::fs::create_dir_all(&dir).expect("create dispatch project dir");
        let dir = dir.to_string_lossy().into_owned();
        self.as_mut().open_project(&QString::from(&dir));
        self.as_mut()
            .set_project_name(QString::from("Dispatch example"));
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
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_default()
        .join("solverforge-studio")
}
