use cxx_qt_build::{CxxQtBuilder, QmlFile, QmlModule};

fn main() {
    CxxQtBuilder::new_qml_module(
        QmlModule::new("ai.solverforge.studio")
            // Conversation derives QAbstractListModel, declared by QtQml.Models.
            .depend("QtQml.Models")
            .qml_file(QmlFile::from("qml/Theme.qml").singleton(true))
            .qml_files([
                "qml/Main.qml",
                "qml/NavItem.qml",
                "qml/StudioButton.qml",
                "qml/StatusItem.qml",
                "qml/AppearancePopup.qml",
            ]),
    )
    .files(["src/bridge.rs", "src/conversation.rs", "src/native.rs"])
    .include_dir("cpp")
    .cpp_file("cpp/native.cpp")
    .qrc_resources([
        "fonts/MonaSans.ttf",
        "fonts/JetBrainsMono-Regular.ttf",
        "fonts/JetBrainsMono-Bold.ttf",
        "fonts/JetBrainsMono-Italic.ttf",
        "fonts/JetBrainsMono-BoldItalic.ttf",
        "assets/brand/horizontal-dark.svg",
        "assets/brand/symbol-dark.svg",
        "assets/brand/icon-16.png",
        "assets/brand/icon-32.png",
        "assets/brand/icon-48.png",
        "assets/brand/icon-64.png",
        "assets/brand/icon-128.png",
        "assets/brand/icon-256.png",
        "assets/brand/icon-512.png",
    ])
    .build();
    println!("cargo::rerun-if-changed=cpp/native.h");
}
