#![cfg_attr(windows, windows_subsystem = "windows")]

pub mod bridge;
pub mod conversation;
pub mod fonts;
mod gateways;
pub mod keys;
mod markdown;
pub mod native;
pub mod settings;

use cxx_qt::casting::Upcast;
use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QQmlEngine, QUrl};
use std::pin::Pin;

fn main() {
    // Qt reads its scale factor once, when the application is created.
    let (data_dir, _) = bridge::launcher_options();
    settings::apply_interface_scale(&data_dir);
    let mut app = QGuiApplication::new();
    native::ffi::configure_renderer();
    // Faces are registered and applied before any QML window exists.
    fonts::install(&data_dir);
    native::ffi::set_application_icon();
    // Studio draws its own controls; Qt's platform styles never show.
    native::ffi::apply_controls_style(&cxx_qt_lib::QString::from("ai.solverforge.studio.style"));
    let mut engine = QQmlApplicationEngine::new();

    if let Some(engine) = engine.as_mut() {
        engine.load(&QUrl::from(
            "qrc:/qt/qml/ai/solverforge/studio/qml/Main.qml",
        ));
    }

    if let Some(engine) = engine.as_mut() {
        let engine: Pin<&mut QQmlEngine> = engine.upcast_pin();
        engine
            .on_quit(|_| {
                println!("studio: quit");
            })
            .release();
    }

    if let Some(app) = app.as_mut() {
        app.exec();
    }
}
