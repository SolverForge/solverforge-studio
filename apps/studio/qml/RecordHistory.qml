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
    signal follow(var link)
    function snapshot(): var {
        return {problem, chosen, detail, title, digest, experiment: experiment.report?.id ?? "", setup: experiment.report ? null : experiment.setup(), run: experiment.searchRun, query: filter.text, owner: ownerFilter.value, selected: trials.selected, y: artifacts ? history.contentY : trials.contentY}
    }
    function restore(was: var) {
        problem = was.problem
        filter.text = was.query
        ownerFilter.value = was.owner
        resting = was.y
        trials.selected = was.selected ?? ""
        if (was.detail) {
            openExperiment(was.experiment, was.run, was.setup)
            chosen = was.chosen
        } else if (was.digest) inspectArtifact(was.digest, was.title)
    }
    property real resting: 0
    required property AppController app
    readonly property bool vacant: !experiment.visible && !digest && records.length === 0
                                   && !error && !pending && !filter.text && !ownerFilter.value
    required property bool artifacts
    property var records: []
    property bool more: false
    property int offset: 0
    property string error: ""
    property string mishap: ""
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
    /// What the selected experiment offers, for its menu and its keys.
    readonly property var act: {
        const r = trials.row
        const going = !!r && r.finished < r.runs
        return {
            open: {text: qsTr("Open"), icon: "maximize-2", sequence: "Return", run: () => trials.activated(r)},
            owner: {text: qsTr("Open Problem"), icon: "folder", applies: !!r?.problem, run: () => openProblem(r.problem, "")},
            stop: {text: qsTr("Stop"), icon: "square", applies: going, run: () => change("experiment_cancel", {experiment: r.id})},
            copy: {text: qsTr("Copy ID"), icon: "copy", sequence: "Ctrl+C", run: () => app.copyText(r.id)},
            remove: {text: qsTr("Delete…"), icon: "trash-2", sequence: "Del", danger: true, applies: !!r && !going,
                     run: () => removal.ask(r.id, qsTr("Delete the experiment “%1” and its runs?").arg(r.name))}
        }
    }
    function artifactActions(r: var): var {
        return [{text: qsTr("Open"), icon: "maximize-2", sequence: "Return", run: () => inspectArtifact(r.sha256)},
                {text: qsTr("Copy SHA-256"), icon: "copy", sequence: "Ctrl+C", run: () => app.copyText(r.sha256)}]
    }
    /// Change a listed experiment without opening it; the list is read again.
    property string changing: ""
    property int changes: 0
    function change(op: string, args: var) {
        changing = "trial-row:" + (++changes)
        app.workbench(changing, "workbench." + op, JSON.stringify(args))
    }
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
        mishap = ""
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
        if (artifacts) {
            history.forceLayout()
            history.contentY = Math.max(0, Math.min(resting, history.contentHeight - history.height))
        } else trials.place(resting)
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
            if (!view.changing || tag !== view.changing) return
            view.changing = ""
            const reply = JSON.parse(text)
            view.resting = trials.contentY
            view.load(0)
            // Loading clears the last error; this one is new.
            if (!reply.ok) view.mishap = reply.error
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
            onFollow: link => view.follow(link)
        }
        RowLayout {
            // Nothing to filter in an empty collection.
            visible: !experiment.visible && !view.digest && !view.vacant
            SearchField {
                id: filter
                results: trials
                Layout.fillWidth: true
                placeholderText: Accessible.name
                sequences: view.searchKeys
                Accessible.name: view.artifacts ? qsTr("Filter by SHA-256") : qsTr("Filter by name, model or ID")
                onTextEdited: if (view.artifacts && view.visible) view.load(0)
            }
            ProblemFilter { id: ownerFilter; visible: !view.artifacts; problems: view.problems }
        }
        RemovalBar {
            id: removal
            Layout.fillWidth: true
            app: view.app
            kind: "experiment"
            readonly property bool listed: trials.visible
            onListedChanged: if (!listed) subject = ""
            onKept: trials.grab()
            onFollow: link => view.follow(link)
            onConfirmed: token => {
                view.change("experiment_delete", {experiment: subject, confirmed: true, impact_token: token})
                leave()
            }
        }
        Caption {
            visible: text !== "" && trials.visible
            Layout.fillWidth: true
            color: Theme.coral
            wrapMode: Text.Wrap
            elide: Text.ElideNone
            text: view.mishap
            Accessible.role: Accessible.AlertMessage
            Accessible.name: text
        }
        // Keep loading and filter feedback distinct from an empty collection.
        Caption {
            visible: !experiment.visible && !view.digest && (view.artifacts ? history.count : trials.rows.length) === 0 && !view.vacant
            text: view.error || (view.pending ? qsTr("Loading…") : qsTr("No matches"))
            Accessible.role: Accessible.StaticText
            Accessible.name: text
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
            Digest { digest: view.digest; color: Theme.text; copyable: true }
            Item { Layout.fillWidth: true }
            Caption {
                text: view.error || (!view.preview ? qsTr("Verifying…") : view.preview.truncated
                    ? qsTr("Verified · first 32 KiB of %1").arg(view.size(view.preview.size))
                    : qsTr("Verified · %1").arg(view.size(view.preview.size)))
                Accessible.role: Accessible.StaticText
                Accessible.name: text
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
        RecordTable {
            id: trials
            visible: !view.artifacts && !experiment.visible && rows.length > 0
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.leftMargin: -Theme.space(6)
            Layout.rightMargin: -Theme.space(6)
            Layout.bottomMargin: -Theme.space(6)
            name: qsTr("Experiments")
            settled: !view.pending
            columns: [
                {key: "name", title: qsTr("Experiment"), width: 170, fill: true},
                {key: "model", title: qsTr("Model"), width: 180, quiet: true, above: 980},
                {key: "inputs", title: qsTr("Inputs"), width: 80, end: true, mono: true},
                {key: "versions", title: qsTr("Versions"), width: 90, end: true, mono: true},
                {key: "repeats", title: qsTr("Repeats"), width: 90, end: true, mono: true, above: 800},
                {key: "progress", title: qsTr("Finished"), width: 100, end: true, mono: true, sort: r => r.finished / Math.max(1, r.expected_runs)},
                {key: "trouble", title: qsTr("Failed"), width: 120, end: true, sort: r => r.failed + Math.max(0, r.expected_runs - r.runs)},
                {key: "problem_name", title: qsTr("Problem"), width: 170, quiet: true, above: 1150},
                {key: "created", title: qsTr("Created"), width: 130, end: true, quiet: true, sort: r => Number(r.created_at ?? 0)}
            ]
            order: "created"
            rows: {
                if (view.artifacts) return []
                const owned = view.records.filter(r => ownerFilter.accepts(r))
                const found = !filter.text.trim() ? owned
                    : JSON.parse(view.app.search(filter.text, JSON.stringify(owned.map(r => ({title: r.name, group: r.model, detail: r.id, record: r}))))).map(hit => hit.item.record)
                return found.map(r => Object.assign({}, r, {
                    progress: r.finished + " / " + r.expected_runs,
                    trouble: [r.failed || "", r.runs < r.expected_runs ? qsTr("%1 missing").arg(r.expected_runs - r.runs) : ""].filter(Boolean).join("  ·  "),
                    created: Theme.when(r.created_at),
                    inks: {trouble: Theme.coral}
                }))
            }
            onActivated: record => { view.leaving(); view.openExperiment(record.id, "", null) }
            actions: [view.act.open, view.act.owner, view.act.stop, view.act.copy, "-", view.act.remove]
        }
        ListView {
            id: history
            visible: view.artifacts && !view.digest
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: Theme.space(2)
            model: view.artifacts ? view.records : []
            ScrollBar.vertical: ScrollBar {}
            delegate: AbstractButton {
                id: row
                required property var modelData
                width: ListView.view.width - Theme.space(4)
                implicitHeight: 44
                hoverEnabled: true
                Accessible.name: qsTr("Inspect %1, %2").arg(modelData.sha256).arg(view.size(modelData.size))
                onClicked: view.inspectArtifact(row.modelData.sha256)
                Keys.onReturnPressed: click()
                Keys.forwardTo: [offered]
                Keys.onPressed: event => {
                    event.accepted = event.matches(StandardKey.Copy)
                    if (event.accepted) view.app.copyText(modelData.sha256)
                }
                ContextArea { id: offered; actions: () => view.artifactActions(row.modelData); onOpening: row.forceActiveFocus(Qt.TabFocusReason) }
                background: Rectangle {
                    color: row.hovered ? Theme.hover : Theme.surface
                    border.color: row.visualFocus ? Theme.mint : "transparent"
                }
                contentItem: RowLayout {
                    spacing: Theme.space(4)
                    Digest {
                        Layout.leftMargin: Theme.space(3)
                        digest: row.modelData.sha256 ?? ""
                        color: Theme.text
                        pixelSize: Theme.sizeUi
                    }
                    Item { Layout.fillWidth: true }
                    Meta { text: Theme.when(row.modelData.created_at) }
                    Text {
                        Layout.rightMargin: Theme.space(3)
                        color: Theme.muted
                        font.family: view.app.monoFamily
                        font.pixelSize: Theme.sizeUi
                        text: view.size(row.modelData.size)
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
