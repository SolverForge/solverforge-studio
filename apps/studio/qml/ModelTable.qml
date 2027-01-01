pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// Every model in one table; below it, what the selected one is for and the
// rules it scores.
SplitView {
    id: pane
    required property AppController app
    property var records: []
    property bool active: false
    property alias selected: table.selected
    readonly property var row: table.row
    signal openModel(var record)
    signal compose(var args)
    /// Another page of the model: its "profiles", a "dataset" to add, or its
    /// project to "rebuild" or "remove".
    signal turnTo(var record, string page)
    readonly property var act: {
        const r = row, custom = r?.kind === "custom"
        return {
            open: {text: qsTr("Open"), icon: "maximize-2", sequence: "Return", applies: !!r, run: () => openModel(r)},
            begin: {text: qsTr("New run"), icon: "play", applies: !!r, run: () => compose({model: r.id})},
            profiles: {text: qsTr("Profiles"), icon: "sliders-horizontal", run: () => turnTo(r, "profiles")},
            dataset: {text: qsTr("New dataset…"), icon: "database", run: () => turnTo(r, "dataset")},
            reveal: {text: Qt.platform.os === "wasm" ? qsTr("Download project copy…") : qsTr("Show project folder"), icon: "folder-open", applies: custom && !!r.source, run: () => app.openFolder(r.source)},
            rebuild: {text: qsTr("Build again…"), icon: "box", applies: custom && !!r.source, run: () => turnTo(r, "rebuild")},
            copy: {text: qsTr("Copy ID"), icon: "copy", sequence: "Ctrl+C", run: () => app.copyText(r.id)},
            remove: {text: qsTr("Remove…"), icon: "trash-2", sequence: "Del", danger: true, applies: custom, run: () => turnTo(r, "remove")}
        }
    }

    orientation: Qt.Vertical
    function grab() { table.grab() }

    property int serial: 0
    property var card: null
    readonly property string wanted: active ? selected : ""
    onWantedChanged: { card = null; readLater.restart() }
    Timer {
        id: readLater
        interval: 70
        onTriggered: if (pane.wanted) pane.app.workbench("models:card:" + (++pane.serial), "workbench.model", JSON.stringify({model: pane.wanted}))
    }
    Connections {
        target: pane.app
        function onWorkbenchReply(tag: string, text: string) {
            if (tag !== "models:card:" + pane.serial) return
            const reply = JSON.parse(text)
            if (reply.ok === true && reply.model.id === pane.wanted) pane.card = reply.model
        }
    }

    RecordTable {
        id: table
        SplitView.preferredHeight: Math.min(pane.height * 0.5, table.wanted)
        SplitView.minimumHeight: 28 + 3 * line
        name: qsTr("Models")
        columns: [
            {key: "name", title: qsTr("Model"), width: 210, fill: true},
            {key: "mix", title: qsTr("Constraints"), width: table.width > 1100 ? 300 : 190, kind: "mix", sort: r => r.constraints},
            {key: "datasets", title: qsTr("Datasets"), width: 90, end: true, mono: true},
            {key: "score", title: qsTr("Latest solve"), width: 260, kind: "score", above: 860, sort: r => Number(r.latest_run?.created_at ?? 0)},
            {key: "from", title: qsTr("From"), width: 260, quiet: true, above: 1240}
        ]
        rows: pane.records.map(r => Object.assign({}, r, {
            mix: r.levels,
            score: r.latest_run?.score ?? "",
            from: r.kind === "custom" ? r.source ?? "" : "SolverForge " + (r.version ?? ""),
            tails: {name: r.kind !== "custom" ? "" : r.build === "" ? qsTr("Engine unavailable") : r.changed ? qsTr("Project changed") : ""},
            inks: r.kind === "custom" && (r.build === "" || r.changed) ? {tail: Theme.amber} : {}
        }))
        onActivated: record => pane.openModel(record)
        onMarkToggled: record => pane.openModel(record)
        actions: [pane.act.open, pane.act.begin, "-", pane.act.profiles, pane.act.dataset, "-",
                  pane.act.reveal, pane.act.rebuild, pane.act.copy, "-", pane.act.remove]
    }
    Rectangle {
        SplitView.fillHeight: true
        SplitView.minimumHeight: 120
        color: Theme.canvas
        ColumnLayout {
            anchors.fill: parent
            spacing: 0
            Caption {
                Layout.fillWidth: true
                Layout.margins: Theme.space(3)
                visible: text !== ""
                color: Theme.text
                text: pane.row?.summary ?? ""
            }
            ListView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                activeFocusOnTab: true
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: ScrollBar {}
                Accessible.role: Accessible.List
                Accessible.name: qsTr("Constraints")
                model: pane.card?.constraints ?? []
                delegate: RuleRow { width: ListView.view?.width ?? 0 }
            }
        }
    }
}
