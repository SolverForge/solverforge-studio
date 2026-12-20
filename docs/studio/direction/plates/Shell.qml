import QtQuick
import QtQuick.Controls.impl

// The frame every direction plate shares: Serio under the veil, the frosted
// rail, the title strip and the instrument strip.
Item {
    id: shell
    property string section: "Check"
    property string project: "van-loading"
    property string projectDigest: "3e607f70c2"
    property string place: "Check"
    property real veil: 0.93
    default property alias content: stage.data
    property alias headerRight: right.data
    width: 1920; height: 1048

    FontLoader { source: "../../../../apps/studio/fonts/MonaSans.ttf" }
    FontLoader { source: "../../../../apps/studio/fonts/JetBrainsMono-Regular.ttf" }
    FontLoader { source: "../../../../apps/studio/fonts/JetBrainsMono-Bold.ttf" }
    FontLoader { source: "../../../../apps/studio/fonts/STIXTwoMath-Regular.ttf" }

    Image { anchors.fill: parent; source: "../../../../apps/studio/assets/wallpaper/serio.jpg"; fillMode: Image.PreserveAspectCrop }
    Rectangle { anchors.fill: parent; color: Kit.canvas; opacity: shell.veil }

    // Rail -----------------------------------------------------------------
    Item {
        id: rail
        width: 248; height: parent.height - status.height
        clip: true
        Image { width: shell.width; height: shell.height; source: "../../../../apps/studio/assets/wallpaper/serio-frost.jpg"; fillMode: Image.PreserveAspectCrop }
        Rectangle { anchors.fill: parent; color: Kit.rail; opacity: 0.78 }
        Rectangle { anchors.right: parent.right; width: 1; height: parent.height; color: Qt.rgba(1, 1, 1, 0.07) }
        Image { x: 12; y: 8; height: 40; width: 160; source: "../../../../apps/studio/assets/brand/horizontal-dark.svg"; sourceSize.height: 80; fillMode: Image.PreserveAspectFit; mipmap: true }
        Label { x: 148; y: 21; text: "Studio"; color: Kit.muted; font.pixelSize: Kit.sizeUi }
        Rectangle { y: 56; width: parent.width; height: 1; color: Kit.separator }

        // The project is a place, with its own face.
        Item {
            x: 12; y: 68; width: 224; height: 44
            Rectangle { anchors.fill: parent; color: Kit.raised; radius: 5 }
            Sigil { x: 10; anchors.verticalCenter: parent.verticalCenter; digest: shell.projectDigest; cell: 4 }
            Label { x: 42; y: 6; text: shell.project; font.pixelSize: Kit.sizeUi; font.weight: Font.DemiBold }
            Label { x: 42; y: 24; text: "rev " + shell.projectDigest.slice(0, 8); font.family: Kit.mono; font.pixelSize: Kit.sizeMeta; color: Kit.faint }
            Label { anchors.right: parent.right; anchors.rightMargin: 10; anchors.verticalCenter: parent.verticalCenter; text: "Ctrl+E"; font.pixelSize: Kit.sizeMeta; color: Kit.faint; font.family: Kit.mono }
        }

        Column {
            x: 12; y: 126; width: 224; spacing: 2
            Repeater {
                model: [
                    { t: "Check", k: "G, C", g: "box" }, { t: "Formulation", k: "G, F", g: "list-filter" },
                    { t: "Models", k: "G, H", g: "shapes" }, { t: "Datasets", k: "G, D", g: "database" },
                    { t: "Profiles", k: "G, P", g: "sliders-horizontal" }, { t: "Runs", k: "G, R", g: "activity" },
                    { t: "Experiments", k: "G, E", g: "flask-conical" }, { t: "Artifacts", k: "G, A", g: "archive" }
                ]
                Item {
                    id: nav
                    required property var modelData
                    readonly property bool on: modelData.t === shell.section
                    width: 224; height: 32
                    Rectangle { anchors.fill: parent; color: nav.on ? Kit.raised : "transparent" }
                    Rectangle { visible: nav.on; width: 2; height: 16; color: Kit.mint; anchors.verticalCenter: parent.verticalCenter }
                    IconImage { x: 14; width: 18; height: 18; sourceSize: Qt.size(18, 18); anchors.verticalCenter: parent.verticalCenter; source: "../../../../apps/studio/assets/icons/" + nav.modelData.g + ".svg"; color: nav.on ? Kit.mint : Kit.muted }
                    Label { x: 44; anchors.verticalCenter: parent.verticalCenter; text: nav.modelData.t; color: nav.on ? Kit.text : Kit.muted; font.weight: nav.on ? Font.DemiBold : Font.Normal }
                    Label { anchors.right: parent.right; anchors.rightMargin: 10; anchors.verticalCenter: parent.verticalCenter; text: nav.modelData.k; color: Kit.faint; font.pixelSize: Kit.sizeMeta; font.family: Kit.mono }
                }
            }
        }
        Rectangle { x: 12; y: 400; width: 224; height: 1; color: Kit.separator }
        Label { x: 26; y: 414; text: "Sessions"; color: Kit.muted }
        Label { anchors.right: parent.right; anchors.rightMargin: 22; y: 416; text: "Ctrl+J"; color: Kit.faint; font.pixelSize: Kit.sizeMeta; font.family: Kit.mono }
        Repeater {
            model: ["Untitled conversation"]
            Label {
                required property int index
                required property string modelData
                x: 44; y: 446 + index * 30; width: 180; elide: Text.ElideRight
                text: modelData; color: index === 0 ? Kit.text : Kit.faint; font.pixelSize: Kit.sizeUi
                Rectangle { visible: index === 0; x: -14; y: 7; width: 5; height: 5; radius: 3; color: Kit.mint }
            }
        }
        Label { x: 26; anchors.bottom: parent.bottom; anchors.bottomMargin: 16; text: "Settings"; color: Kit.muted }
    }

    // Title strip ------------------------------------------------------------
    Item {
        id: header
        x: 249; width: parent.width - x; height: 56
        Row {
            x: 24; anchors.verticalCenter: parent.verticalCenter; spacing: 10
            Label { text: shell.project; color: Kit.faint; anchors.verticalCenter: parent.verticalCenter }
            Label { text: "/"; color: Kit.separator; anchors.verticalCenter: parent.verticalCenter }
            Label { text: shell.place; color: Kit.text; font.weight: Font.DemiBold; anchors.verticalCenter: parent.verticalCenter }
        }
        Row { id: right; anchors.right: parent.right; anchors.rightMargin: 24; anchors.verticalCenter: parent.verticalCenter; spacing: 8 }
        Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Kit.separator }
    }
    Rectangle { x: 248; width: 1; height: parent.height - status.height; color: Kit.separator }

    Item { id: stage; x: 249; y: 57; width: parent.width - x; height: parent.height - y - status.height }

    // Instrument strip ------------------------------------------------------
    Rectangle {
        id: status
        anchors.bottom: parent.bottom; width: parent.width; height: 30
        color: Kit.rail
        Rectangle { width: parent.width; height: 1; color: Kit.separator }
        Row {
            x: 16; anchors.verticalCenter: parent.verticalCenter; spacing: 22
            Repeater {
                model: [
                    { c: Kit.mint, t: "Hermes", s: "ready" },
                    { c: Kit.mint, t: "Solver host", s: "local" },
                    { c: Kit.faint, t: "Jobs", s: "0" }
                ]
                Row {
                    required property var modelData
                    spacing: 7
                    Rectangle { width: 6; height: 6; radius: 3; color: modelData.c; anchors.verticalCenter: parent.verticalCenter }
                    Label { text: modelData.t; color: Kit.muted; font.pixelSize: Kit.sizeMeta }
                    Label { text: modelData.s; color: Kit.faint; font.pixelSize: Kit.sizeMeta; font.family: Kit.mono }
                }
            }
        }
        Row {
            anchors.right: parent.right; anchors.rightMargin: 16; anchors.verticalCenter: parent.verticalCenter; spacing: 10
            Label { text: "Budget"; color: Kit.muted; font.pixelSize: Kit.sizeMeta; anchors.verticalCenter: parent.verticalCenter }
            Item {
                width: 120; height: 4; anchors.verticalCenter: parent.verticalCenter
                Rectangle { anchors.fill: parent; color: Kit.separator }
            }
            Label { text: "none set"; color: Kit.faint; font.pixelSize: Kit.sizeMeta; font.family: Kit.mono }
        }
    }
}
