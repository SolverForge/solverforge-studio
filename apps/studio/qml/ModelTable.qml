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
        onMenuRequested: menu.popup()
        Menu {
            id: menu
            MenuItem { text: qsTr("Open"); onTriggered: pane.openModel(pane.row) }
            MenuItem { text: qsTr("New run"); onTriggered: pane.compose({model: pane.row.id}) }
        }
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
                delegate: Item {
                    id: rule
                    required property var modelData
                    width: ListView.view?.width ?? 0
                    height: table.line
                    Accessible.role: Accessible.ListItem
                    Accessible.name: [modelData.name, modelData.level, modelData.description].filter(Boolean).join(", ")
                    Rectangle { anchors.top: parent.top; width: parent.width; height: 1; color: Theme.separator }
                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: Theme.space(3)
                        anchors.rightMargin: Theme.space(4)
                        spacing: Theme.space(3)
                        ScoreLevel { tier: rule.modelData.level }
                        Caption { Layout.preferredWidth: 320; color: Theme.text; text: rule.modelData.name }
                        Caption { Layout.fillWidth: true; Layout.minimumWidth: 0; text: rule.modelData.description ?? "" }
                    }
                }
            }
        }
    }
}
