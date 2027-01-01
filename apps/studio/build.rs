use cxx_qt_build::{CxxQtBuilder, QmlFile, QmlModule};

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rustc-link-lib=dxgi");
        windows_resources();
    }
    let mut bridges = vec!["src/native.rs"];
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("emscripten") {
        bridges.extend(["src/bridge.rs", "src/conversation.rs"]);
    }
    let builder = CxxQtBuilder::new_qml_module(
        QmlModule::new("ai.solverforge.studio")
            // Conversation derives QAbstractListModel, declared by QtQml.Models.
            .depend("QtQml.Models")
            .depend("QtQuick")
            .qml_file(QmlFile::from("qml/Theme.qml").singleton(true))
            .qml_files([
                "qml/Main.qml",
                "qml/PageHeader.qml",
                "qml/WorkDeck.qml",
                "qml/WorkPage.qml",
                "qml/InspectorSplit.qml",
                "qml/InspectorToggle.qml",
                "qml/Crumb.qml",
                "qml/HarnessIcon.qml",
                "qml/HarnessPicker.qml",
                "qml/ChatSurface.qml",
                "qml/TranscriptView.qml",
                "qml/ChatMessage.qml",
                "qml/ToolActivity.qml",
                "qml/TurnHistory.qml",
                "qml/RunningBorder.qml",
                "qml/RecordHistory.qml",
                "qml/TrendsPane.qml",
                "qml/ExperimentPane.qml",
                "qml/ExperimentMatrix.qml",
                "qml/VersionTraces.qml",
                "qml/CheckView.qml",
                "qml/PageViewport.qml",
                "qml/LoadCheck.qml",
                "qml/FormulationView.qml",
                "qml/CandidateCheck.qml",
                "qml/SnapshotSource.qml",
                "qml/CoefficientMatrix.qml",
                "qml/AllocationTrace.qml",
                "qml/CapacityVolume.qml",
                "qml/LoadTable.qml",
                "qml/ProblemsView.qml",
                "qml/ProblemPicker.qml",
                "qml/ProblemFilter.qml",
                "qml/WorkbenchView.qml",
                "qml/PlanInspector.qml",
                "qml/AssignmentChanges.qml",
                "qml/SearchTrace.qml",
                "qml/PlanDrawing.qml",
                "qml/RouteDrawing.qml",
                "qml/StreetTiles.qml",
                "qml/RunCard.qml",
                "qml/RunsPane.qml",
                "qml/DatasetsPane.qml",
                "qml/ProfileTable.qml",
                "qml/ModelTable.qml",
                "qml/RuleRow.qml",
                "qml/ResultPane.qml",
                "qml/ResultFacts.qml",
                "qml/ComparePane.qml",
                "qml/RoadNotice.qml",
                "qml/DraftSettings.qml",
                "qml/RecordTable.qml",
                "qml/ColumnHead.qml",
                "qml/CellEditor.qml",
                "qml/Octagon.qml",
                "qml/IconButton.qml",
                "qml/CommandPalette.qml",
                "qml/NavItem.qml",
                "qml/StudioButton.qml",
                "qml/StatusItem.qml",
                "qml/ApprovalPicker.qml",
                "qml/SettingsView.qml",
                "qml/MapStorage.qml",
                "qml/SettingRow.qml",
                "qml/PercentSlider.qml",
                "qml/Toggle.qml",
                "qml/Caption.qml",
                "qml/Meta.qml",
                "qml/Heading.qml",
                "qml/Rule.qml",
                "qml/FieldEditor.qml",
                "qml/DataEditor.qml",
                "qml/DatasetPane.qml",
                "qml/RemovalImpact.qml",
                "qml/ProfilesPane.qml",
                "qml/RegisterPopup.qml",
                "qml/BuildIdentity.qml",
                "qml/VariantEditor.qml",
                "qml/Sigil.qml",
                "qml/Digest.qml",
                "qml/Witness.qml",
                "qml/SpecRow.qml",
                "qml/ScoreLevel.qml",
                "qml/ScoreReadout.qml",
                "qml/Meter.qml",
                "qml/Vacancy.qml",
                "qml/Comb.qml",
                "qml/EquationText.qml",
                "qml/ConstraintMix.qml",
                "qml/RuleList.qml",
                "qml/Keycap.qml",
                "qml/SearchField.qml",
                "qml/Segments.qml",
                "qml/ActionMenu.qml",
                "qml/ActionItem.qml",
                "qml/ContextArea.qml",
                "qml/TextActions.qml",
                "qml/NameEditor.qml",
                "qml/RemovalBar.qml",
            ]),
    )
    .files(bridges)
    .include_dir("cpp")
    .qt_module("Quick")
    .qt_module("QuickControls2")
    .cpp_file("cpp/loadsurface.h")
    .cpp_file("cpp/loadsurface.cpp")
    .cpp_file("cpp/native.cpp")
    .qrc_resources([
        "fonts/MonaSans.ttf",
        "fonts/JetBrainsMono-Regular.ttf",
        "fonts/JetBrainsMono-Bold.ttf",
        "fonts/JetBrainsMono-Italic.ttf",
        "fonts/JetBrainsMono-BoldItalic.ttf",
        "fonts/STIXTwoMath-Regular.ttf",
        "assets/brand/horizontal-dark.svg",
        "assets/brand/symbol-dark.svg",
        "assets/brand/icon-16.png",
        "assets/brand/icon-32.png",
        "assets/brand/icon-48.png",
        "assets/brand/icon-64.png",
        "assets/brand/icon-128.png",
        "assets/brand/icon-256.png",
        "assets/brand/icon-512.png",
        "assets/wallpaper/serio.jpg",
        "assets/wallpaper/serio-frost.jpg",
        "assets/icons/level-hard.svg",
        "assets/icons/level-medium.svg",
        "assets/icons/level-soft.svg",
        "assets/icons/hermes.svg",
        "assets/icons/pi.svg",
        "assets/icons/activity.svg",
        "assets/icons/search.svg",
        "assets/icons/arrow-up.svg",
        "assets/icons/paperclip.svg",
        "assets/icons/square.svg",
        "assets/icons/maximize-2.svg",
        "assets/icons/minus.svg",
        "assets/icons/plus.svg",
        "assets/icons/copy.svg",
        "assets/icons/play.svg",
        "assets/icons/trash-2.svg",
        "assets/icons/columns-2.svg",
        "assets/icons/panels-top-left.svg",
        "assets/icons/list-filter.svg",
        "assets/icons/archive.svg",
        "assets/icons/box.svg",
        "assets/icons/database.svg",
        "assets/icons/flask-conical.svg",
        "assets/icons/folder.svg",
        "assets/icons/messages-square.svg",
        "assets/icons/palette.svg",
        "assets/icons/panel-left-close.svg",
        "assets/icons/panel-left-open.svg",
        "assets/icons/shapes.svg",
        "assets/icons/sliders-horizontal.svg",
        "assets/icons/settings.svg",
        "assets/icons/keyboard.svg",
        "assets/icons/globe.svg",
        "assets/icons/hard-drive.svg",
        "assets/icons/plug.svg",
        "assets/icons/info.svg",
        "assets/icons/chevron-down.svg",
        "assets/icons/chevron-up.svg",
        "assets/icons/check.svg",
        "assets/icons/download.svg",
        "assets/icons/external-link.svg",
        "assets/icons/folder-open.svg",
        "assets/icons/history.svg",
        "assets/icons/link.svg",
        "assets/icons/lock.svg",
        "assets/icons/map-pin.svg",
        "assets/icons/pencil.svg",
        "assets/icons/pin-off.svg",
        "assets/icons/pin.svg",
        "assets/icons/star.svg",
        "assets/icons/unlink.svg",
        "style/CheckBox.qml",
        "style/ComboBox.qml",
        "style/EditMenu.qml",
        "style/FieldFrame.qml",
        "style/Menu.qml",
        "style/MenuItem.qml",
        "style/MenuSeparator.qml",
        "style/ScrollBar.qml",
        "style/ScrollView.qml",
        "style/ScrollIndicator.qml",
        "style/Slider.qml",
        "style/SpinBox.qml",
        "style/SplitView.qml",
        "style/Switch.qml",
        "style/TextArea.qml",
        "style/TextField.qml",
        "style/ToolTip.qml",
        "style/qmldir",
    ]);
    // The C++ generated from QML is UTF-8; MSVC otherwise reads it in the
    // system code page and garbles every arrow, dot and ellipsis.
    // SAFETY: the closure only adds a compiler flag.
    unsafe { builder.cc_builder(|cc| _ = cc.flag_if_supported("/utf-8")) }.build();
    println!("cargo::rerun-if-changed=cpp/native.h");
}

fn windows_resources() {
    use std::{env, path::PathBuf, process::Command};
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let version = env!("CARGO_PKG_VERSION");
    let rc = out.join("studio.rc");
    let icon = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/brand/studio.ico");
    println!("cargo::rerun-if-changed={}", icon.display());
    std::fs::write(
        &rc,
        format!(
            r#"1 ICON "{}"
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
FILETYPE 1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904b0"
  BEGIN
   VALUE "ProductName", "SolverForge Studio"
   VALUE "CompanyName", "SolverForge"
   VALUE "FileDescription", "SolverForge Studio"
   VALUE "FileVersion", "{version}"
   VALUE "ProductVersion", "{version}"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x409, 1200
 END
END
"#,
            icon.to_string_lossy().replace('\\', "/"),
            numbers = version.replace('.', ",")
        ),
    )
    .unwrap();
    let msvc = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc";
    let obj = out.join(if msvc { "studio.res" } else { "studio.o" });
    let mut compiler = if msvc {
        let mut cmd = Command::new("rc.exe");
        cmd.arg("/fo").arg(&obj).arg(&rc);
        cmd
    } else {
        let mut cmd = Command::new("x86_64-w64-mingw32-windres");
        cmd.arg(&rc).arg("-O").arg("coff").arg("-o").arg(&obj);
        cmd
    };
    assert!(
        compiler
            .status()
            .expect("Windows resource compiler")
            .success()
    );
    println!("cargo::rustc-link-arg-bin=studio={}", obj.display());
}
