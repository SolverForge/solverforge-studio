pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

Item {
    id: view
    property var problem: null
    /// The Problem chosen for a new experiment on the global page.
    property var chosen: null
    property var problems: []
    readonly property var origin: {
        const p = problem ?? chosen
        return p ? {problem: p.id, problem_revision: p.revision} : ({})
    }
    readonly property var owner: problem ?? (experiment.visible && experiment.report?.problem ? {id: experiment.report.problem, name: experiment.report.problem_name} : null)
    /// What the open artifact is, when it was reached as something named.
    property string title: ""
    signal openProblem(string id, string tab)
    signal leaving()
    function snapshot(): var {
        return {problem, chosen, detail, title, digest, experiment: experiment.report?.id ?? "", setup: experiment.report ? null : experiment.setup(), run: experiment.searchRun, query: filter.text, owner: ownerFilter.value, y: history.contentY}
    }
    function restore(was: var) {
        problem = was.problem
        filter.text = was.query
        ownerFilter.value = was.owner
        resting = was.y
        if (was.detail) {
            openExperiment(was.experiment, was.run, was.setup)
            chosen = was.chosen
        } else if (was.digest) inspectArtifact(was.digest, was.title)
    }
    property real resting: 0
    required property AppController app
    readonly property bool vacant: !experiment.visible && !digest && history.count === 0
                                   && !error && !pending && !filter.text && !ownerFilter.value
    required property bool artifacts
    property var records: []
    property bool more: false
    property int offset: 0
    property string error: ""
    property string pending: ""
    signal request(string operation, string args)
    signal inspect(string modelId, string runId, var point)
    property string digest: ""
    property var preview: null
    function inspectArtifact(sha: string, name = "") {
        title = name
        digest = sha
        preview = null
        error = ""
        request("artifact.get", JSON.stringify({sha256: sha, preview: true}))
    }
    /// Bytes as people read them, in binary units.
    function size(bytes: real): string {
        if (bytes < 1024) return bytes + " B"
        if (bytes < 1048576) return (bytes / 1024).toFixed(1) + " KiB"
        return (bytes / 1048576).toFixed(1) + " MiB"
    }
    property bool detail: false
    function openExperiment(id: string, run: string, seed: var) {
        chosen = null
        detail = true
        experiment.begin(id, seed)
        experiment.searchRun = run ?? ""
    }
    readonly property var searchKeys: JSON.parse(view.app.keymap || "{}")["page.search"] ?? []
    Shortcut {
        sequences: view.searchKeys
        enabled: filter.visible && !(view.Window.activeFocusItem instanceof TextInput) && !(view.Window.activeFocusItem instanceof TextEdit)
        onActivated: filter.forceActiveFocus()
    }

    function load(start: int) {
        title = ""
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
        history.forceLayout()
        history.contentY = Math.max(0, Math.min(resting, history.contentHeight - history.height))
        resting = 0
    }
    function arrive() {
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
    PageViewport {
        anchors.fill: parent
        minimumWidth: view.detail && !view.artifacts ? 940 : 0
        minimumHeight: view.detail && !view.artifacts ? 680 : 0
        onMinimumHeightChanged: { contentX = 0; contentY = 0 }
    ColumnLayout {
        anchors.fill: parent
        anchors.leftMargin: Theme.space(6)
        anchors.rightMargin: Theme.space(6)
        anchors.bottomMargin: Theme.space(6)
        spacing: Theme.space(3)
        PageHeader {
            Crumb {
                visible: !!view.owner
                current: false
                Layout.maximumWidth: view.width * 0.22
                elide: Text.ElideRight
                text: view.owner?.name ?? ""
                onClicked: view.openProblem(view.owner.id, "")
            }
            Meta { visible: !!view.owner; text: "›" }
            Layout.leftMargin: -Theme.space(6)
            Layout.rightMargin: -Theme.space(6)
            Crumb {
                id: rootTitle
                text: view.title ? qsTr("Formulations") : view.artifacts ? qsTr("Artifacts") : qsTr("Experiments")
                enabled: !experiment.pending || !experiment.visible
                current: !experiment.visible && !view.digest
                onClicked: if (view.title || view.problem) view.openProblem(view.problem?.id ?? "", view.artifacts ? "formulation" : "experiment"); else view.arrive()
            }
            Meta { visible: !rootTitle.current; text: "›" }
            Crumb {
                visible: !rootTitle.current
                Layout.maximumWidth: view.width * 0.5
                elide: Text.ElideMiddle
                text: view.title || view.digest || experiment.report?.name || qsTr("New experiment")
            }
            Item { Layout.fillWidth: true }
            // A new experiment's owner, or a finished unfiled one's.
            ProblemPicker {
                visible: experiment.visible && !view.owner && (!experiment.report || !experiment.active)
                Layout.fillWidth: false
                Layout.preferredWidth: 220
                app: view.app
                problems: view.problems
                value: experiment.report ? null : view.chosen
                filing: experiment.report ? {op: "problem.file", args: {kind: "experiment", target: experiment.report.id}} : null
                onChosen: problem => { if (experiment.report) experiment.request("experiment", {experiment: experiment.report.id}); else view.chosen = problem }
            }
            RowLayout {
                visible: !experiment.visible && !view.digest
                StudioButton { visible: !view.artifacts; kind: "primary"; text: qsTr("New experiment"); onClicked: { view.leaving(); view.openExperiment("", "", null) } }
                StudioButton {
                    kind: "secondary"
                    text: qsTr("Refresh")
                    onClicked: view.load(0)
                }
            }
        }
        ExperimentPane {
            id: experiment
            originProblem: view.origin
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: view.detail && !view.artifacts
            app: view.app
            onClosed: { view.detail = false; view.load(0) }
            onInspect: (modelId, runId, point) => view.inspect(modelId, runId, point)
        }
        RowLayout {
            // Nothing to filter in an empty collection.
            visible: !experiment.visible && !view.digest && !view.vacant
            SearchField {
                id: filter
                Layout.fillWidth: true
                placeholderText: Accessible.name
                sequences: view.searchKeys
                Accessible.name: view.artifacts ? qsTr("Filter by SHA-256") : qsTr("Filter by name, model or ID")
                onTextEdited: if (view.artifacts && view.visible) view.load(0)
            }
            ProblemFilter { id: ownerFilter; visible: !view.artifacts; problems: view.problems }
        }
        // Keep loading and filter feedback distinct from an empty collection.
        Caption {
            visible: !experiment.visible && !view.digest && history.count === 0 && !view.vacant
            text: view.error || (view.pending ? qsTr("Loading…") : qsTr("No matches"))
        }
        Vacancy {
            visible: view.vacant
            Layout.fillWidth: true
            Layout.fillHeight: true
            title: view.artifacts ? qsTr("No artifacts") : qsTr("No experiments")
            actions: view.artifacts ? [] : [{ text: qsTr("New experiment"), kind: "primary" }]
            onTriggered: view.openExperiment("", "", null)
        }
        RowLayout {
            visible: !!view.digest
            StudioButton { visible: !view.title; text: qsTr("Back to artifacts"); onClicked: view.load(view.offset) }
            Digest { digest: view.digest; color: Theme.text }
            Item { Layout.fillWidth: true }
            Caption {
                text: view.error || (!view.preview ? qsTr("Verifying…") : view.preview.truncated
                    ? qsTr("Verified · first 32 KiB of %1").arg(view.size(view.preview.size))
                    : qsTr("Verified · %1").arg(view.size(view.preview.size)))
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
            visible: !experiment.visible && !view.digest
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: Theme.space(2)
            model: {
                const records = view.artifacts ? view.records : view.records.filter(r => ownerFilter.accepts(r))
                if (view.artifacts || !filter.text.trim()) return records
                const items = records.map(r => ({title:r.name, group:r.model, detail:r.id, record:r}))
                return JSON.parse(view.app.search(filter.text, JSON.stringify(items))).map(hit => hit.item.record)
            }
            ScrollBar.vertical: ScrollBar {}
            // One row is one record on the plate; the row itself opens it.
            delegate: AbstractButton {
                id: row
                required property var modelData
                width: ListView.view.width - Theme.space(4)
                implicitHeight: view.artifacts ? 44 : 52
                hoverEnabled: true
                Accessible.name: view.artifacts ? qsTr("Inspect %1, %2").arg(modelData.sha256).arg(view.size(modelData.size))
                                                : qsTr("Open %1").arg(modelData.name)
                onClicked: if (view.artifacts) view.inspectArtifact(row.modelData.sha256); else { view.leaving(); view.openExperiment(row.modelData.id, "", null) }
                Keys.onReturnPressed: click()
                background: Rectangle {
                    color: row.hovered ? Theme.hover : Theme.surface
                    border.color: row.visualFocus ? Theme.mint : "transparent"
                }
                contentItem: RowLayout {
                    spacing: Theme.space(4)
                    // Identity first, then what it is about; time is a fact after them.
                    Digest {
                        Layout.leftMargin: Theme.space(3)
                        visible: view.artifacts
                        digest: row.modelData.sha256 ?? ""
                        color: Theme.text
                        pixelSize: Theme.sizeUi
                    }
                    Column {
                        visible: !view.artifacts
                        Layout.leftMargin: Theme.space(3)
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        spacing: 2
                        Text {
                            width: parent.width
                            color: Theme.text
                            font.pixelSize: Theme.sizeUi
                            font.weight: Font.Medium
                            text: row.modelData.name ?? ""
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                        }
                        Meta {
                            width: parent.width
                            text: [row.modelData.model, Theme.when(row.modelData.created_at)].filter(Boolean).join("  ·  ")
                        }
                    }
                    StudioButton {
                        visible: !!row.modelData.problem
                        kind: "quiet"
                        text: row.modelData.problem_name ?? ""
                        onClicked: view.openProblem(row.modelData.problem, "")
                    }
                    Item { visible: view.artifacts; Layout.fillWidth: true }
                    Meta { visible: view.artifacts; text: Theme.when(row.modelData.created_at) }
                    Row {
                        visible: !view.artifacts
                        spacing: 3
                        Repeater {
                            model: view.artifacts ? 0 : Math.min(24, row.modelData.runs)
                            delegate: Rectangle {
                                id: progressTick
                                required property int index
                                width: 9; height: 12
                                color: Theme.separator
                                Rectangle {
                                    height: parent.height
                                    width: parent.width * Math.min(1, Math.max(0, row.modelData.finished * Math.min(24, row.modelData.runs) / Math.max(1,row.modelData.runs) - progressTick.index))
                                    color: Theme.mint
                                }
                            }
                        }
                    }
                    Text {
                        Layout.rightMargin: Theme.space(3)
                        color: Theme.muted
                        font.family: view.app.monoFamily
                        font.pixelSize: Theme.sizeUi
                        text: view.artifacts ? view.size(row.modelData.size)
                              : row.modelData.expected_runs !== row.modelData.runs ? qsTr("Missing evidence")
                              : row.modelData.finished + " / " + row.modelData.expected_runs
                    }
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
}
