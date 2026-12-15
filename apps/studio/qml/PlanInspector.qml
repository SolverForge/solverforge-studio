pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

Popup {
    id: inspector
    required property AppController app
    required property var card
    required property var record
    readonly property var observed: run && record?.id === run ? record : null
    readonly property string latest: observed?.plan_digest ?? ""
    property string requested: ""
    property bool following: true
    property int snapshotMs: -1
    property int seeking: -1
    property var queuedPoint: null
    function replay(point: var) {
        if (!run || !point.saved || mode !== "view") return
        if (pending) {
            queuedPoint = point
            return
        }
        following = false
        seeking = point.elapsed_ms
        request("view", {run: run, snapshot_ms: seeking})
    }
    // Keep at most one view request in flight. If the worker publishes again
    // during analysis, read the newest saved plan after this reply, even on completion.
    function followLatest() {
        if (visible && mode === "view" && !pending && queuedPoint) {
            const point = queuedPoint
            queuedPoint = null
            replay(point)
            return
        }
        if (visible && following && mode === "view" && !pending && !error && latest && latest !== requested)
            show("view", "")
    }
    onLatestChanged: Qt.callLater(followLatest)
    onPendingChanged: if (!pending) Qt.callLater(followLatest)
    onFollowingChanged: if (following) Qt.callLater(followLatest)
    signal created(string dataset)
    property string dataset: ""
    property string run: ""
    property string title: ""
    property var drawing: null
    property var answer: null
    property string mode: "view"
    property string pending: ""
    property int serial: 0
    property string error: ""
    property bool stale: false
    readonly property string revision: mode === "view" ? drawing?.revision ?? "" : answer?.revision ?? ""
    property var values: ({})
    property string profile: ""
    readonly property var source: run ? {run: run} : {dataset: dataset}
    readonly property var edit: answer?.edits?.[operation.currentIndex] ?? null
    readonly property bool saving: pending.endsWith(":fill_apply") || pending.endsWith(":dataset_patch")
    // The last complete drawing stays on screen, labelled with its own
    // revision, until the next one arrives; edits wait for the swap.
    readonly property bool redrawing: pending.endsWith(":view")
    function request(op: string, args: var) {
        if (saving) return
        error = ""
        pending = "plan:" + (++serial) + ":" + op
        app.workbench(pending, "workbench." + op, JSON.stringify(args))
    }
    function show(op: string, item: string) {
        queuedPoint = null
        stale = false
        scroll.contentY = 0
        mode = op
        if (op === "view") {
            requested = latest
            seeking = -1
        }
        answer = null
        if (op === "fill") {
            request(op, Object.assign({}, source, {items: item ? [item] : [], profile: profile}))
        } else request(op, source)
    }
    function inspect(id: string, runId: string, label: string, op: string) {
        if (dataset !== id || run !== runId) drawing = null
        dataset = id
        run = runId
        following = true
        snapshotMs = -1
        title = label
        profile = card.default_profile
        open()
        show(op, "")
    }
    Connections {
        target: inspector.app
        function onWorkbenchReply(tag: string, text: string) {
            if (tag !== inspector.pending) return
            inspector.pending = ""
            const reply = JSON.parse(text)
            if (!reply.ok) {
                inspector.stale = reply.code === "stale"
                inspector.error = reply.error ?? qsTr("No response")
                return
            }
            if (reply.dataset?.id) {
                inspector.close()
                inspector.created(reply.dataset.id)
            } else if (reply.view) {
                inspector.snapshotMs = inspector.seeking
                // Replacing an identical snapshot resets the route, day and board filter.
                if (reply.revision !== inspector.drawing?.revision)
                    inspector.drawing = reply
            } else {
                inspector.answer = reply
                inspector.values = {}
                operation.currentIndex = 0
            }
        }
    }
    modal: saving
    focus: true
    closePolicy: saving ? Popup.NoAutoClose : Popup.CloseOnEscape
    onClosed: { queuedPoint = null; pending = "" }
    // Fill the workspace but keep navigation accessible while inspecting a plan.
    x: 0
    y: 0
    margins: 0
    width: parent.width
    height: parent.height
    padding: 24
    background: Rectangle { color: Theme.surface; border.color: Theme.separator }
    Overlay.modal: Rectangle { color: "#ae000000" }
    contentItem: ColumnLayout {
        spacing: 12
        RowLayout {
            Heading { Layout.fillWidth: true; text: inspector.title }
            Meta {
                visible: !!inspector.observed && inspector.mode === "view"
                color: inspector.snapshotMs >= 0 ? Theme.blue : inspector.observed?.status === "solving" ? Theme.mint : inspector.observed?.feasible === false ? Theme.coral : Theme.muted
                text: inspector.snapshotMs >= 0 ? qsTr("Replay · read only") : !inspector.following ? qsTr("View held")
                      : inspector.observed?.status === "completed" && typeof inspector.observed.feasible === "boolean" ? (inspector.observed.feasible ? qsTr("Completed · feasible") : qsTr("Completed · infeasible"))
                      : qsTr("Search · %1").arg(inspector.observed?.status ?? "")
            }
            StudioButton {
                visible: inspector.mode === "view" && !!inspector.observed && (inspector.observed.status === "solving" || !inspector.following)
                text: inspector.following ? qsTr("Hold view") : qsTr("Follow latest")
                enabled: !inspector.pending
                onClicked: {
                    inspector.following = !inspector.following
                    if (inspector.following) inspector.show("view", "")
                }
            }
            Meta { text: inspector.revision ? inspector.revision.slice(0, 10) + (inspector.redrawing ? qsTr("  ·  redrawing…") : "") : "" }
            StudioButton { text: qsTr("Close"); enabled: !inspector.saving; onClicked: inspector.close() }
        }
        RowLayout {
            enabled: !inspector.saving && !inspector.redrawing
            Repeater {
                model: [{op:"view", label:qsTr("Plan")}, {op:"fill", label:qsTr("Fill")}, {op:"edits", label:qsTr("Replan")}, {op:"changes", label:qsTr("Changes")}]
                delegate: StudioButton {
                    required property var modelData
                    visible: modelData.op !== "changes" || !!inspector.run
                    enabled: inspector.following || modelData.op === "view"
                    kind: inspector.mode === modelData.op ? "primary" : "quiet"
                    text: modelData.label
                    onClicked: { inspector.following = true; inspector.show(modelData.op, "") }
                }
            }
            ComboBox {
                visible: inspector.mode === "fill"
                model: inspector.card?.profiles ?? []
                textRole: "name"
                valueRole: "id"
                currentIndex: model.findIndex(p => p.id === inspector.profile)
                onActivated: { inspector.profile = currentValue; inspector.show("fill", "") }
            }
            Caption { visible: !!inspector.pending; text: inspector.saving ? qsTr("Saving…") : qsTr("Loading…") }
        }
        Rule {}
        Caption { Layout.fillWidth: true; visible: !!text; text: inspector.error; color: Theme.coral; wrapMode: Text.WrapAnywhere; elide: Text.ElideNone }
        StudioButton {
            visible: inspector.stale
            text: qsTr("Reload choices")
            onClicked: inspector.show(inspector.mode, "")
        }
        SearchTrace {
            Layout.fillWidth: true
            visible: inspector.mode === "view" && points.length > 0
            points: inspector.observed?.points ?? []
            monoFamily: inspector.app.monoFamily
            interactive: !!inspector.drawing
            selectedMs: inspector.snapshotMs
            onInspect: point => inspector.replay(point)
        }
        PlanDrawing {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: inspector.mode === "view" && !!inspector.drawing
            enabled: !inspector.pending && !inspector.error
            planData: inspector.drawing?.view ?? ({})
            app: inspector.app
            onRank: item => { if (inspector.following) inspector.show("fill", item) }
        }
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: inspector.mode === "fill"
            enabled: !inspector.pending && !inspector.stale
            Caption {
                visible: !!inspector.answer?.items
                text: rankings.count === 0 ? qsTr("No open items.")
                      : rankings.count === 1 ? qsTr("1 open item") : qsTr("%1 open items").arg(rankings.count)
            }
            ListView {
                id: rankings
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: ScrollBar {}
                spacing: 10
                reuseItems: true
                model: inspector.answer?.items ?? []
                delegate: ColumnLayout {
                    id: entry
                    required property var modelData
                    width: rankings.width - 16
                    Heading { Layout.fillWidth: true; text: entry.modelData.label ?? entry.modelData.id }
                    Repeater {
                        model: entry.modelData.options
                        delegate: RowLayout {
                            id: option
                            required property var modelData
                            required property int index
                            Layout.fillWidth: true
                            spacing: 12
                            Meta { text: String(option.index + 1) }
                            ColumnLayout {
                                Layout.preferredWidth: 310
                                Layout.maximumWidth: 340
                                Caption { Layout.fillWidth: true; color: Theme.text; font.weight: Font.DemiBold; text: option.modelData.label ?? option.modelData.id }
                                Caption { Layout.fillWidth: true; wrapMode: Text.WrapAnywhere; elide: Text.ElideNone; font.family: inspector.app.monoFamily; text: option.modelData.score; color: option.modelData.feasible ? Theme.mint : Theme.amber }
                                Caption { Layout.fillWidth: true; wrapMode: Text.WrapAnywhere; elide: Text.ElideNone; text: "Δ  " + option.modelData.delta }
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                Repeater {
                                    model: option.modelData.changes
                                    delegate: RowLayout {
                                        id: effect
                                        required property var modelData
                                        Layout.fillWidth: true
                                        Caption { Layout.fillWidth: true; text: effect.modelData.constraint; wrapMode: Text.WordWrap; elide: Text.ElideNone }
                                        Meta { color: Theme.muted; font.family: inspector.app.monoFamily; text: effect.modelData.delta }
                                    }
                                }
                            }
                            StudioButton {
                                text: qsTr("Apply to copy")
                                onClicked: inspector.request("fill_apply", Object.assign({}, inspector.source, {
                                    item: entry.modelData.id, value: option.modelData.id, profile: inspector.profile,
                                    expected_revision: inspector.answer.revision}))
                            }
                        }
                    }
                    Rule {}
                }
            }
        }
        Flickable {
            id: scroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: inspector.mode !== "fill" && (inspector.mode !== "view" || !inspector.drawing)
            enabled: !inspector.pending && !inspector.stale
            clip: true
            contentWidth: width
            contentHeight: contents.implicitHeight
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar {}
            ColumnLayout {
                id: contents
                width: scroll.width - 16
                spacing: 10
                Caption { visible: inspector.answer?.edits?.length === 0; text: qsTr("This model has no replanning actions.") }
                ComboBox {
                    id: operation
                    visible: count > 0
                    Layout.preferredWidth: 420
                    model: inspector.answer?.edits ?? []
                    textRole: "label"
                    onActivated: inspector.values = {}
                }
                Caption { visible: !!inspector.edit; text: inspector.edit?.description ?? ""; Layout.fillWidth: true }
                Repeater {
                    model: inspector.edit?.fields ?? []
                    delegate: RowLayout {
                        id: input
                        required property var modelData
                        Caption { Layout.preferredWidth: 220; text: input.modelData.label }
                        FieldEditor {
                            param: Object.assign({}, input.modelData, {optional:true})
                            value: inspector.values[input.modelData.name]
                            onEdited: v => { const next = Object.assign({}, inspector.values); next[input.modelData.name] = v; inspector.values = next }
                        }
                    }
                }
                StudioButton {
                    visible: !!inspector.edit
                    enabled: !!inspector.revision && !!inspector.edit && inspector.edit.fields.every(f => f.optional || inspector.values[f.name] !== undefined)
                    text: qsTr("Create replan")
                    onClicked: inspector.request("dataset_patch", {dataset: inspector.dataset, from_run: inspector.run || undefined,
                        expected_revision: inspector.revision, edits:[{edit: inspector.edit.id, args: inspector.values}]})
                }
                Caption {
                    visible: inspector.mode === "changes" && !!inspector.answer
                    text: inspector.answer?.against ? qsTr("Compared with %1 · %2 unchanged").arg(inspector.answer.against.label || inspector.answer.against.id).arg(inspector.answer.stayed) : qsTr("No earlier plan to compare.")
                }
                Repeater {
                    model: inspector.answer?.against ? ["moved", "opened", "added", "removed"] : []
                    delegate: ColumnLayout {
                        id: category
                        required property string modelData
                        readonly property var records: inspector.answer?.[modelData] ?? []
                        visible: records.length > 0
                        Heading { text: category.modelData + "  " + category.records.length }
                        Repeater {
                            model: category.records
                            delegate: Caption { required property var modelData; text: [modelData.label,modelData.from,modelData.to].filter(x => !!x).join("  →  ") }
                        }
                    }
                }
            }
        }
    }
}
