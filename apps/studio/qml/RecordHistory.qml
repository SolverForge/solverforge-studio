pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

Item {
    id: view
    required property AppController app
    required property AppController workspace
    WorkDeck { id: tools }
    StudyEditor { id: study; deck: tools; app: view.workspace }
    required property bool artifacts
    property var records: []
    property bool more: false
    property int offset: 0
    property string error: ""
    property string pending: ""
    signal request(string operation, string args)
    signal inspect(string modelId, string runId)
    property string digest: ""
    property var preview: null
    function inspectArtifact(sha: string) {
        digest = sha
        preview = null
        error = ""
        request("artifact.get", JSON.stringify({sha256: sha, preview: true}))
    }
    property bool detail: false
    function openTrial(id: string) {
        detail = true
        trial.begin(id)
    }
    readonly property var searchKeys: JSON.parse(view.app.keymap || "{}")["page.search"] ?? []
    Shortcut {
        sequences: view.searchKeys
        enabled: filter.visible && !(view.Window.activeFocusItem instanceof TextInput) && !(view.Window.activeFocusItem instanceof TextEdit)
        onActivated: filter.forceActiveFocus()
    }

    function load(start: int) {
        digest = ""
        preview = null
        offset = start
        error = ""
        request(artifacts ? "artifact.list" : "workbench.experiments",
                JSON.stringify({offset: start, query: filter.text.trim()}))
    }
    function receive(text: string) {
        const reply = JSON.parse(text)
        pending = ""
        error = reply.ok ? "" : reply.error
        if (digest) {
            if (reply.sha256 === digest) preview = reply
            return
        }
        records = reply.artifacts ?? reply.experiments ?? []
        more = !!reply.more
        history.positionViewAtBeginning()
    }
    function arrive() {
        if (artifacts) tools.leave()
        detail = false
        filter.clear()
        load(0)
    }
    onArtifactsChanged: if (selected && app) arrive()
    required property bool selected
    visible: selected
    onSelectedChanged: if (selected && app) arrive()
    Connections {
        target: view.app
        function onWorkbenchReply(tag: string, text: string) {
            if (tag === view.pending) view.receive(text)
        }
    }
    ColumnLayout {
        anchors.fill: parent
        anchors.leftMargin: Theme.space(6)
        anchors.rightMargin: Theme.space(6)
        anchors.bottomMargin: Theme.space(6)
        visible: !tools.current
        spacing: Theme.space(3)
        PageHeader {
            Layout.leftMargin: -Theme.space(6)
            Layout.rightMargin: -Theme.space(6)
            Crumb {
                id: rootTitle
                text: view.artifacts ? qsTr("Artifacts") : qsTr("Experiments")
                current: !trial.visible && !view.digest
                onClicked: view.arrive()
            }
            Meta { visible: !rootTitle.current; text: "›" }
            Crumb {
                visible: !rootTitle.current
                Layout.maximumWidth: view.width * 0.5
                elide: Text.ElideMiddle
                text: view.digest || trial.report?.name || qsTr("New experiment")
            }
            Item { Layout.fillWidth: true }
            RowLayout {
                visible: !trial.visible && !view.digest
                StudioButton { visible: !view.artifacts; kind: "primary"; text: qsTr("New experiment"); onClicked: view.openTrial("") }
                StudioButton {
                    visible: !view.artifacts
                    enabled: !!view.workspace.projectRevision
                    text: qsTr("Plan investigation")
                    ToolTip.visible: hovered && !enabled
                    ToolTip.text: qsTr("Open a project with source files first")
                    onClicked: study.begin()
                }
                StudioButton {
                    kind: "secondary"
                    text: qsTr("Refresh")
                    onClicked: view.load(0)
                }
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
        RowLayout {
            visible: !trial.visible && !view.digest
            TextField {
                id: filter
                Layout.fillWidth: true
                placeholderText: Theme.searchHint(Accessible.name, view.searchKeys)
                Accessible.name: view.artifacts ? qsTr("Filter by SHA-256") : qsTr("Filter by name, model or ID")
                onTextEdited: if (view.artifacts && view.visible) view.load(0)
            }
        }
        Caption {
            visible: !trial.visible && !view.digest && history.count === 0
            text: view.error || (view.pending ? qsTr("Loading…") : filter.text ? qsTr("No matches")
                  : view.artifacts ? qsTr("No saved artifacts yet.") : qsTr("No experiments yet."))
        }
        RowLayout {
            visible: !!view.digest
            StudioButton { text: qsTr("Back to artifacts"); onClicked: view.load(view.offset) }
            Meta { Layout.fillWidth: true; text: view.digest; elide: Text.ElideMiddle }
            Caption {
                text: view.error || (!view.preview ? qsTr("Verifying…") : view.preview.truncated
                    ? qsTr("Verified · first 32 KiB of %1 bytes").arg(view.preview.size)
                    : qsTr("Verified · %1 bytes").arg(view.preview.size))
            }
        }
        ScrollView {
            visible: !!view.digest
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            TextArea {
                readOnly: true
                selectByMouse: true
                textFormat: TextEdit.PlainText
                wrapMode: TextEdit.WrapAnywhere
                font.family: view.app.monoFamily
                color: Theme.text
                background: Rectangle { color: Theme.surface }
                text: view.preview?.preview ?? ""
            }
        }
        ListView {
            id: history
            visible: !trial.visible && !view.digest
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
                StudioButton {
                    text: view.artifacts ? qsTr("Inspect") : qsTr("Open")
                    onClicked: if (view.artifacts) view.inspectArtifact(row.modelData.sha256); else view.openTrial(row.modelData.id)
                }
            }
        }
        RowLayout {
            visible: view.artifacts && !view.digest && (view.offset > 0 || view.more)
            StudioButton { text: qsTr("Newer"); enabled: view.offset > 0 && !view.pending; onClicked: view.load(view.offset - 100) }
            Meta { text: qsTr("%1–%2").arg(view.offset + 1).arg(view.offset + history.count) }
            StudioButton { text: qsTr("Older"); enabled: view.more && !view.pending; onClicked: view.load(view.offset + 100) }
        }
    }
}
