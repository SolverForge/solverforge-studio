use super::*;
use crate::web::request;
use serde_json::json;

impl qobject::AppController {
    pub fn create_folder(
        self: Pin<&mut Self>,
        name: &QString,
        parent: &cxx_qt_lib::QUrl,
    ) -> QString {
        let name = name.to_string();
        let name = name.trim();
        if !parent.is_empty()
            || matches!(name, "" | "." | "..")
            || name.contains(['/', ':', '\\'])
            || name.chars().any(char::is_control)
        {
            return QString::from("Choose a project name within this workspace.");
        }
        self.load(Some(PathBuf::from(name)));
        QString::default()
    }
    pub fn check_modeling(mut self: Pin<&mut Self>, _pi: bool) {
        self.as_mut().set_checking_model(true);
        let qt = self.qt_thread();
        request("pi.modeling", "", "", json!({}), move |reply| {
            let _ = qt.queue(move |mut app| {
                app.as_mut()
                    .set_model_error(QString::from(reply["error"].as_str().unwrap_or_default()));
                app.set_checking_model(false);
            });
        });
    }
    pub fn model_brief_for(&self, problem: &QString) -> QString {
        QString::from(format!("Build a SolverForge model using the bundled solverforge CLI and solverforge-modeling skill. Use /usr/local/bin/studio-service --data-dir /data/state for Studio operations. Project: {problem}").as_str())
    }
    pub fn configure_pi(mut self: Pin<&mut Self>, provider: &QString, key: &QString, logout: bool) {
        if self.pi_busy {
            return;
        }
        self.as_mut().set_pi_busy(true);
        let qt = self.qt_thread();
        request(
            "pi.configure",
            "",
            "",
            json!({"provider":provider.to_string(),"key":key.to_string(),"logout":logout}),
            move |reply| {
                let _ = qt.queue(move |mut app| {
                    app.as_mut().set_pi_busy(false);
                    app.set_pi_detail(QString::from(
                        reply["error"]
                            .as_str()
                            .unwrap_or("Reconnect Pi to use the updated settings."),
                    ));
                });
            },
        );
    }
    pub fn resume_address(&self, _project: &QString) -> QString {
        QString::default()
    }
    pub fn forget_gateway(self: Pin<&mut Self>) {
        self.set_gateway_detail(QString::from("This workspace uses Pi."));
    }
    pub fn choose_gateway(
        self: Pin<&mut Self>,
        _host: &QString,
        _method: &QString,
        _user: &QString,
        _secret: &QString,
        _remember: bool,
    ) {
        self.set_gateway_detail(QString::from("This workspace uses Pi."));
    }
}
