pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

ColumnLayout {
    id: view
    required property AppController app
    required property bool artifacts
    property var records: []
    property bool more: false
    property int offset: 0
    property string error: ""
    property string pending: ""
    signal request(string operation, string args)
    signal inspect(string modelId, string runId)
    property bool detail: false
    function openTrial(id: string) {
        detail = true
        trial.begin(id)
    }
    spacing: Theme.space(3)

    function load(start: int) {
        offset = start
        error = ""
        request(artifacts ? "artifact.list" : "workbench.experiments",
                JSON.stringify({offset: start, query: filter.text.trim()}))
    }
    function receive(text: string) {
        const reply = JSON.parse(text)
        pending = ""
        error = reply.ok ? "" : reply.error
        records = reply.artifacts ?? reply.experiments ?? []
        more = !!reply.more
        history.positionViewAtBeginning()
    }
    onArtifactsChanged: if (visible && app) { detail = false; filter.clear(); load(0) }
    onVisibleChanged: if (visible && app) { filter.clear(); load(0) }
    Connections {
        target: view.app
        function onWorkbenchReply(tag: string, text: string) {
            if (tag === view.pending) view.receive(text)
        }
    }
    ExperimentPane {
        id: trial
        Layout.fillWidth: true
        Layout.fillHeight: true
        visible: view.detail && !view.artifacts
        app: view.app
        onClosed: { view.detail = false; view.load(0) }
        onInspect: (modelId, runId) => view.inspect(modelId,runId)
    }
    Heading { visible: !trial.visible; text: view.artifacts ? qsTr("Artifacts") : qsTr("Experiments") }
    RowLayout {
        visible: !trial.visible
        TextField {
            id: filter
            Layout.fillWidth: true
            placeholderText: view.artifacts ? qsTr("Filter by SHA-256") : qsTr("Filter by name, model or ID")
            Accessible.name: placeholderText
            onTextChanged: if (view.artifacts && view.visible) view.load(0)
        }
        StudioButton { visible: !view.artifacts; text: qsTr("New experiment"); onClicked: view.openTrial("") }
        StudioButton {
            kind: "secondary"
            text: qsTr("Refresh")
            onClicked: view.load(0)
        }
    }
    Caption {
        visible: !trial.visible && history.count === 0
        text: view.error || (view.pending ? qsTr("Loading…") : filter.text ? qsTr("No matches")
              : view.artifacts ? qsTr("No saved artifacts yet.") : qsTr("No experiments yet."))
    }
    ListView {
        id: history
        visible: !trial.visible
        Layout.fillWidth: true
        Layout.fillHeight: true
        clip: true
        spacing: Theme.space(2)
        model: {
            if (view.artifacts || !filter.text.trim()) return view.records
            const items = view.records.map(r => ({title:r.name, group:r.model, detail:r.id, record:r}))
            return JSON.parse(view.app.search(filter.text, JSON.stringify(items))).map(hit => hit.item.record)
        }
        ScrollBar.vertical: ScrollBar {}
        delegate: RowLayout {
            id: row
            required property var modelData
            width: ListView.view.width - Theme.space(4)
            Meta { text: Theme.when(row.modelData.created_at) }
            TextInput {
                Layout.fillWidth: true
                readOnly: true
                selectByMouse: true
                clip: true
                color: Theme.muted
                font.family: view.app.monoFamily
                font.pixelSize: Theme.sizeMeta
                text: view.artifacts ? row.modelData.sha256 : [row.modelData.name, row.modelData.model, row.modelData.id].join(" · ")
            }
            Caption {
                text: view.artifacts ? qsTr("%1 bytes").arg(row.modelData.size)
                      : qsTr("%1 of %2 runs finished").arg(row.modelData.finished).arg(row.modelData.runs)
            }
            StudioButton { visible: !view.artifacts; text: qsTr("Open"); onClicked: view.openTrial(row.modelData.id) }
        }
    }
    RowLayout {
        visible: view.artifacts && (view.offset > 0 || view.more)
        StudioButton { text: qsTr("Newer"); enabled: view.offset > 0 && !view.pending; onClicked: view.load(view.offset - 100) }
        Meta { text: qsTr("%1–%2").arg(view.offset + 1).arg(view.offset + history.count) }
        StudioButton { text: qsTr("Older"); enabled: view.more && !view.pending; onClicked: view.load(view.offset + 100) }
    }
}
