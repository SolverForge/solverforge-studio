pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import ai.solverforge.studio

// Every dataset in one table, the selected one drawn below it. A held-out
// dataset is not drawn here: looking at it is recorded, so it takes opening.
SplitView {
    id: pane
    required property AppController app
    property var records: []
    property bool active: false
    property alias selected: table.selected
    readonly property var row: table.row

    signal openDataset(var record)
    signal compose(var args)
    signal networkSettings()

    orientation: Qt.Vertical

    property int serial: 0
    property string pending: ""
    property string drawn: ""
    property string subject: ""
    property var drawing: null
    /// Set when drawing the selected input would download roads.
    property var roads: null
    function grab() { table.grab() }
    function draw() {
        const source = active && row && !row.held_out ? row.id + ":" + (row.revision ?? 0) : ""
        if (source === drawn) return
        drawn = source
        drawing = null
        roads = null
        pending = ""
        if (source) ask("view", {dataset: row.id, local_only: true})
    }
    function ask(kind: string, args: var) {
        pending = "inputs:" + kind + ":" + (++serial)
        app.workbench(pending, "workbench." + kind, JSON.stringify(args))
    }
    onRowChanged: drawLater.restart()
    onActiveChanged: drawLater.restart()
    Timer { id: drawLater; interval: 70; onTriggered: pane.draw() }
    Connections {
        target: pane.app
        function onWorkbenchReply(tag: string, text: string) {
            if (!pane.pending || tag !== pane.pending) return
            pane.pending = ""
            const reply = JSON.parse(text)
            if (reply.ok !== true) {
                if (reply.code === "roads_required") pane.ask("roads", {dataset: pane.selected})
                return
            }
            if (reply.roads) { pane.roads = reply.roads; return }
            pane.roads = null
            pane.subject = pane.selected
            pane.drawing = reply
        }
    }
    function contents(size: var): string {
        return (size ?? []).map(s => s.count + " " + (s.count === 1 && s.one ? s.one : s.label)).join("  ·  ")
    }

    RecordTable {
        id: table
        SplitView.preferredHeight: Math.min(pane.height * 0.42, wanted)
        SplitView.minimumHeight: 28 + 3 * line
        name: qsTr("Datasets")
        columns: [
            {key: "name", title: qsTr("Input"), width: 200, fill: true},
            {key: "contents", title: qsTr("Contents"), width: 270, quiet: true, above: 820},
            {key: "model_name", title: qsTr("Model"), width: 190, quiet: true},
            {key: "source", title: qsTr("From"), width: 180, quiet: true, above: 1080},
            {key: "problem", title: qsTr("Problem"), width: 150, quiet: true, above: 1280},
            {key: "runs", title: qsTr("Runs"), width: 70, end: true, mono: true},
            {key: "saved", title: qsTr("Saved"), width: 120, end: true, quiet: true, above: 960, sort: r => Number(r.time ?? 0)}
        ]
        rows: pane.records.map(r => Object.assign({}, r, {
            contents: pane.contents(r.size),
            source: r.filename || r.parent_name || (r.example ? qsTr("Example") : ""),
            problem: (r.problems ?? []).map(p => p.name).join(", "),
            saved: Theme.when(r.time),
            tails: {name: r.held_out ? qsTr("Held out") : (r.tags ?? []).join("  ")},
            inks: r.held_out ? {tail: Theme.heldOut} : {}
        }))
        onActivated: record => pane.openDataset(record)
        onMenuRequested: menu.popup()
        Menu {
            id: menu
            MenuItem { text: qsTr("Open"); onTriggered: pane.openDataset(pane.row) }
            MenuItem { text: qsTr("New run"); onTriggered: pane.compose({dataset: pane.row.id}) }
        }
    }
    Rectangle {
        SplitView.fillHeight: true
        SplitView.minimumHeight: 160
        color: Theme.canvas
        RoadNotice {
            x: Theme.space(3)
            y: Theme.space(3)
            width: Math.min(parent.width - 2 * x, 640)
            roads: pane.roads
            drawable: true
            onDraw: pane.ask("view", {dataset: pane.selected})
            onNetworkSettings: pane.networkSettings()
        }
        PlanDrawing {
            anchors.fill: parent
            anchors.margins: Theme.space(3)
            visible: !!pane.drawing?.view
            subject: pane.subject
            planData: pane.drawing?.view ?? ({})
            searchKeys: []
            app: pane.app
            canRank: false
        }
    }
}
