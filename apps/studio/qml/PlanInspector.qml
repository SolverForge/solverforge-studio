pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

WorkPage {
    id: inspector
    signal manageMaps()
    property var originProblem: ({})
    required property AppController app
    required property var card
    required property var record
    required property var searchKeys

    readonly property var observed: run && record?.id === run ? record : null
    readonly property string latest: observed?.plan_digest ?? ""
    property string requested: ""
    property bool following: true
    property int snapshotMs: -1
    property var displayedPoint: null
    property int pinnedMs: -1
    property string revealKey: ""
    property string selectionNotice: ""
    function locate(key: string) {
        selectionNotice = plan.revealAssignment(key) ? "" : qsTr("%1 is not on this drawing.").arg(key)
    }
    property int seeking: -1
    property int failedSnapshot: -1
    property string failedKey: ""
    property var queuedPoint: null
    function replay(point: var) {
        if (!run || !point.saved || mode !== "view") return
        if (pending) {
            queuedPoint = point
            return
        }
        following = false
        seeking = point.elapsed_ms
        selectionNotice = ""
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
    // A rebuilt model draws the plan on screen again, at the same point.
    readonly property string build: card?.build ?? ""
    onBuildChanged: Qt.callLater(redraw)
    function redraw() {
        if (!visible || mode !== "view" || !drawing) return
        if (pending) { Qt.callLater(redraw); return }
        if (run && snapshotMs >= 0) request("view", {run: run, snapshot_ms: snapshotMs})
        else request("view", planSource())
    }
    onPendingChanged: if (!pending) Qt.callLater(followLatest)
    onFollowingChanged: if (following) Qt.callLater(followLatest)
    signal created(string dataset, string freezeBefore)
    property string dataset: ""
    property string run: ""
    property string title: ""
    property var drawing: null
    readonly property var flaggedShifts: {
        const rows = []
        for (const lane of drawing?.view?.model?.lanes ?? []) {
            for (const group of lane.broken ?? []) {
                for (const id of group.shifts ?? []) {
                    rows.push({key: id, title: group.level + " · " + group.constraint + " · " + lane.label + " · " + id})
                }
            }
        }
        return rows
    }
    property var answer: null
    property string mode: "view"
    property string pending: ""
    property int serial: 0
    property string error: ""
    property bool stale: false
    readonly property string revision: mode === "view" ? drawing?.revision ?? "" : answer?.revision ?? ""
    property var values: ({})
    property string profile: ""
    property string rankedItem: ""
    function planSource(): var {
        if (inspector.run.length > 0) return {run: inspector.run}
        return {dataset: inspector.dataset}
    }
    readonly property var edit: answer?.edits?.[operation.currentIndex] ?? null
    readonly property string disruptionDay: mode === "edits" && ["timeline", "routes"].includes(card?.view)
        && /^\d{4}-\d{2}-\d{2}$/.test(values.day ?? "") ? values.day : ""
    onDisruptionDayChanged: keepEarlier.checked = false
    property var proposal: null
    property var reviewed: null
    function discardMove() {
        if (saving || !proposal) return
        if (pending.endsWith(":move_preview")) pending = ""
        proposal = null
        reviewed = null
        error = ""
        stale = false
    }
    readonly property bool saving: pending.endsWith(":fill_apply") || pending.endsWith(":dataset_patch") || pending.endsWith(":move_apply")
    // The last complete drawing stays on screen, labelled with its own
    // revision, until the next one arrives; edits wait for the swap.
    readonly property bool redrawing: pending.endsWith(":view")
    function request(op: string, args: var) {
        if (saving) return
        if (["move_apply", "fill_apply", "dataset_patch"].includes(op)) args = Object.assign({}, args, originProblem)
        if (!op.startsWith("move_")) discardMove()
        failedSnapshot = -1
        failedKey = ""
        error = ""
        pending = "plan:" + (++serial) + ":" + op
        app.workbench(pending, "workbench." + op, JSON.stringify(args))
    }
    function show(op: string, item: string) {
        revealKey = ""
        selectionNotice = ""
        rankedItem = op === "fill" ? item : ""
        if (mode !== op || item) fillFilter.clear()
        queuedPoint = null
        stale = false
        scroll.contentY = 0
        mode = op
        if (op === "view") {
            pinnedMs = -1
            requested = latest
            seeking = -1
        }
        answer = null
        if (op === "fill") {
            request(op, Object.assign(planSource(), {items: item ? [item] : [], profile: profile}))
        } else request(op, planSource())
    }
    function inspect(id: string, runId: string, label: string, op: string) {
        fillFilter.clear()
        if (dataset !== id || run !== runId) drawing = null
        dataset = id
        run = runId
        pinnedMs = -1
        following = true
        snapshotMs = -1
        displayedPoint = null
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
                if (inspector.mode === "view" && inspector.seeking >= 0) {
                    inspector.failedSnapshot = inspector.seeking
                    inspector.failedKey = inspector.revealKey
                }
                inspector.revealKey = ""
                inspector.stale = reply.code === "stale"
                inspector.error = (reply.code ? reply.code + ": " : "") + (reply.error ?? qsTr("No response"))
                return
            }
            if (reply.move) {
                inspector.reviewed = reply
            } else if (reply.dataset?.id) {
                const cutoff = inspector.disruptionDay && keepEarlier.checked ? inspector.disruptionDay + "T00:00" : ""
                inspector.close()
                inspector.created(reply.dataset.id, cutoff)
            } else if (reply.view) {
                if (inspector.revealKey) inspector.pinnedMs = inspector.snapshotMs
                inspector.snapshotMs = inspector.seeking
                inspector.displayedPoint = reply.displayed_point ?? null
                // Replacing an identical snapshot resets the route, day and board filter.
                if (reply.revision !== inspector.drawing?.revision)
                    inspector.drawing = reply
                if (inspector.revealKey) {
                    inspector.locate(inspector.revealKey)
                    inspector.revealKey = ""
                }
            } else {
                inspector.answer = reply
                inspector.values = {}
                operation.currentIndex = 0
            }
        }
    }
    ownHeader: true
    guarded: inspector.saving || !!inspector.proposal
    onClosed: { queuedPoint = null; pending = ""; discardMove() }
    Shortcut {
        sequence: "Escape"
        enabled: inspector.activePage && inspector.visible && !!inspector.proposal && !inspector.saving
        onActivated: inspector.discardMove()
    }
    body: ColumnLayout {
        spacing: Theme.space(3)
        PageHeader {
            Layout.leftMargin: -inspector.inset
            Layout.rightMargin: -inspector.inset
            Crumb { text: inspector.run ? qsTr("Run") : qsTr("Dataset"); current: inspector.guarded; onClicked: inspector.close() }
            Meta { text: "›" }
            Crumb { text: qsTr("Plan") }
            Meta { text: "›" }
            Crumb { Layout.fillWidth: true; Layout.minimumWidth: 0; elide: Text.ElideMiddle; text: inspector.title }
            Meta {
                visible: !!inspector.observed && inspector.mode === "view"
                color: inspector.snapshotMs >= 0 ? Theme.blue : inspector.observed?.status === "solving" ? Theme.mint : inspector.observed?.feasible === false ? Theme.coral : Theme.muted
                text: inspector.snapshotMs >= 0 ? qsTr("Replay · read only") : !inspector.following ? qsTr("View held")
                      : inspector.observed?.status === "completed" && typeof inspector.observed.feasible === "boolean" ? (inspector.observed.feasible ? qsTr("Completed · feasible") : qsTr("Completed · infeasible"))
                      : qsTr("Search · %1").arg(inspector.observed?.status ?? "")
            }
            StudioButton {
                visible: inspector.mode === "view" && inspector.snapshotMs >= 0
                enabled: !inspector.pending && !inspector.error
                text: inspector.pinnedMs < 0 ? qsTr("Pin snapshot") : qsTr("Unpin %1 ms").arg(inspector.pinnedMs)
                onClicked: inspector.pinnedMs = inspector.pinnedMs < 0 ? inspector.snapshotMs : -1
            }
            StudioButton {
                visible: inspector.mode === "view" && inspector.pinnedMs >= 0
                enabled: !inspector.pending && !inspector.error && inspector.snapshotMs !== inspector.pinnedMs
                text: qsTr("Compare snapshots")
                onClicked: {
                    inspector.mode = "snapshots"
                    inspector.answer = null
                    scroll.contentY = 0
                    inspector.request("changes", {run: inspector.run, from_ms: inspector.pinnedMs, to_ms: inspector.snapshotMs})
                }
            }
            StudioButton {
                visible: inspector.mode === "snapshots"
                text: qsTr("Back to replay")
                enabled: !inspector.pending
                onClicked: {
                    inspector.error = ""
                    inspector.answer = null
                    inspector.mode = "view"
                }
            }
            StudioButton {
                visible: inspector.mode === "view" && !!inspector.observed && (inspector.observed.status === "solving" || !inspector.following)
                text: inspector.following ? qsTr("Hold view") : qsTr("Follow latest")
                enabled: !!inspector.drawing && (!inspector.pending || (inspector.following && inspector.redrawing))
                onClicked: {
                    if (inspector.following) {
                        // Hold the drawing on screen, not an incoming refresh.
                        inspector.following = false
                        inspector.queuedPoint = null
                        inspector.pending = ""
                    } else {
                        inspector.following = true
                        inspector.show("view", "")
                    }
                }
            }
            Meta { text: inspector.revision ? inspector.revision.slice(0, 10) + (inspector.redrawing ? qsTr("  ·  redrawing…") : "") : "" }
            InspectorToggle { visible: drawingArea.visible; subject: qsTr("plan inspector") }
        }
        RowLayout {
            enabled: !inspector.saving && !inspector.redrawing
            Segments {
                current: inspector.mode
                options: [{key: "view", label: qsTr("Plan")},
                          {key: "fill", label: qsTr("Fill"), enabled: inspector.following},
                          {key: "edits", label: qsTr("Replan"), enabled: inspector.following},
                          {key: "changes", label: qsTr("Changes"), enabled: inspector.following, visible: !!inspector.run}]
                onPicked: key => { inspector.following = true; inspector.show(key, "") }
            }
            ComboBox {
                visible: inspector.mode === "fill"
                model: inspector.card?.profiles ?? []
                textRole: "name"
                valueRole: "id"
                currentIndex: model.findIndex(p => p.id === inspector.profile)
                onActivated: {
                    if (inspector.profile === currentValue) return
                    inspector.profile = currentValue
                    inspector.show("fill", inspector.rankedItem)
                }
            }
            StudioButton {
                visible: !!inspector.rankedItem
                text: qsTr("All open items")
                onClicked: { fillFilter.clear(); inspector.show("fill", "") }
            }
            Caption { visible: !!inspector.pending; text: inspector.saving ? qsTr("Saving…") : qsTr("Loading…") }
            Item { Layout.fillWidth: true }
            ComboBox {
                id: conflicts
                visible: inspector.mode === "view" && count > 0
                enabled: !inspector.pending && !inspector.error
                Layout.preferredWidth: Math.min(490, inspector.width * 0.35)
                model: inspector.flaggedShifts
                textRole: "title"
                currentIndex: -1
                displayText: qsTr("Find a flagged shift (%1)").arg(count)
                Accessible.name: displayText
                onActivated: index => {
                    inspector.locate(inspector.flaggedShifts[index].key)
                    currentIndex = -1
                }
                delegate: ItemDelegate {
                    id: conflictRow
                    required property var modelData
                    width: conflicts.width
                    Accessible.name: modelData.title
                    highlighted: conflicts.highlightedIndex === index
                    required property int index
                    rightPadding: 26
                    background: Rectangle {
                        color: conflictRow.highlighted ? Theme.raised : Theme.surface
                        Rectangle { width: 3; height: parent.height; visible: conflictRow.highlighted; color: Theme.mint }
                    }
                    contentItem: Caption { text: conflictRow.modelData.title; wrapMode: Text.Wrap; elide: Text.ElideNone; color: conflictRow.highlighted ? Theme.mint : Theme.text }
                }
            }
        }
        Rule {}
        RowLayout {
            visible: !!inspector.error
            Caption {
                Layout.fillWidth: true
                text: inspector.failedSnapshot < 0 ? inspector.error
                      : qsTr("Couldn’t load the plan at %1 ms: %2. The displayed plan hasn’t changed.").arg(inspector.failedSnapshot).arg(inspector.error)
                color: Theme.coral
                wrapMode: Text.Wrap
                elide: Text.ElideNone
                Accessible.role: Accessible.AlertMessage
                Accessible.name: text
            }
            StudioButton {
                visible: inspector.failedSnapshot >= 0
                text: qsTr("Retry snapshot")
                onClicked: {
                    inspector.revealKey = inspector.failedKey
                    inspector.replay({saved: true, elapsed_ms: inspector.failedSnapshot})
                }
            }
        }
        StudioButton {
            visible: inspector.stale
            text: qsTr("Reload choices")
            onClicked: inspector.show(inspector.mode, inspector.rankedItem)
        }
        SearchTrace {
            Layout.fillWidth: true
            visible: inspector.mode === "view" && points.length > 0
            points: inspector.observed?.points ?? []
            monoFamily: inspector.app.monoFamily
            interactive: !!inspector.drawing
            displayedPoint: inspector.displayedPoint
            selectedMs: inspector.displayedPoint?.elapsed_ms ?? -1
            onInspect: point => inspector.replay(point)
        }
        Caption { visible: inspector.mode === "view" && !!text; text: inspector.selectionNotice }
        RowLayout {
            visible: !!inspector.proposal
            Layout.fillWidth: true
            ColumnLayout {
                Layout.fillWidth: true
                readonly property var result: inspector.reviewed?.move
                id: review
                Caption {
                    Layout.fillWidth: true
                    wrapMode: Text.WrapAnywhere
                    elide: Text.ElideNone
                    text: !review.result ? "" : compare.pressed ? qsTr("Original · %1").arg(review.result.baseline)
                        : qsTr("%1 → %2 · %3").arg(review.result.baseline).arg(review.result.score).arg(review.result.feasible ? qsTr("Feasible") : qsTr("Infeasible"))
                    color: compare.pressed || review.result?.feasible ? Theme.mint : Theme.amber
                }
                ListView {
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.min(74, contentHeight)
                    clip: true
                    model: review.result?.changes ?? []
                    ScrollBar.vertical: ScrollBar {}
                    delegate: Caption {
                        required property var modelData
                        width: ListView.view.width - 14
                        wrapMode: Text.WordWrap
                        elide: Text.ElideNone
                        text: modelData.rule + " · " + modelData.before + (compare.pressed ? "" : " → " + modelData.after)
                    }
                }
            }
            StudioButton { id: compare; text: qsTr("Hold for original"); enabled: !!inspector.reviewed }
            StudioButton { text: qsTr("Discard"); enabled: !inspector.saving; onClicked: inspector.discardMove() }
            StudioButton {
                text: qsTr("Apply as child")
                kind: "primary"
                enabled: !!inspector.reviewed && !inspector.pending && !inspector.error
                onClicked: inspector.request("move_apply", Object.assign({}, inspector.proposal, {review: inspector.reviewed.review}))
            }
        }
        InspectorSplit {
            id: drawingArea
            minimumCanvas: 700
            visible: inspector.mode === "view" && !!inspector.drawing
            primary: PlanDrawing {
                onManageMaps: inspector.manageMaps()
                id: plan
                enabled: !inspector.pending && (!inspector.error || !!inspector.proposal)
                editableRoster: inspector.drawing?.model === "employee-scheduling" && inspector.following && (!inspector.run || inspector.observed?.status === "completed")
                proposedLane: inspector.proposal?.lane ?? ""
                showOriginal: compare.pressed
                onPickedChanged: if (inspector.proposal && String(picked?.id) !== inspector.proposal.item) inspector.discardMove()
                onPropose: (item, lane) => {
                    inspector.reviewed = null
                    inspector.proposal = Object.assign(inspector.planSource(), {item, lane, expected_revision: inspector.revision})
                    inspector.request("move_preview", inspector.proposal)
                }
                planData: inspector.drawing?.view ?? ({})
                searchKeys: inspector.searchKeys
                app: inspector.app
                canRank: inspector.following
                onRank: item => inspector.show("fill", item)
            }
            details: ScrollView {
                id: runSettings
                rightPadding: Theme.space(3)
                bottomPadding: 0
                clip: true
                contentWidth: availableWidth
                ColumnLayout {
                    width: runSettings.availableWidth
                    spacing: Theme.space(3)
                    Heading { text: qsTr("Selection") }
                    Caption {
                        Layout.fillWidth: true
                        wrapMode: Text.WrapAnywhere
                        elide: Text.ElideNone
                        textFormat: Text.PlainText
                        text: plan.picked ? [plan.picked.id, plan.visibleLanes[plan.selectedLane]?.label].filter(x => x !== undefined).join(" · ") : inspector.title
                    }
                    ScoreReadout { value: inspector.observed?.score ?? ""; visible: !!value; pixelSize: Theme.sizeMeta }
                    Rule {}
                    Heading { text: inspector.run ? qsTr("Run settings") : qsTr("Dataset") }
                    Caption {
                        Layout.fillWidth: true
                        wrapMode: Text.WrapAnywhere
                        elide: Text.ElideNone
                        text: [inspector.observed?.profile ?? inspector.profile, inspector.run || inspector.revision].filter(x => !!x).join(" · ")
                    }
                    Repeater {
                        model: {
                            const result = inspector.observed
                            const groups = []
                            for (const [label, config] of [[qsTr("Effective settings"), result?.config], [qsTr("Run overrides"), result?.overrides]]) {
                                if (!config) continue
                                const rows = []
                                for (const group of Object.keys(config)) {
                                    const values = config[group]
                                    if (values && typeof values === "object" && !Array.isArray(values)) {
                                        for (const key of Object.keys(values)) rows.push([group, key, values[key]])
                                    } else rows.push(["", group, values])
                                }
                                groups.push({label, rows})
                            }
                            return groups
                        }
                        delegate: ColumnLayout {
                            id: groupBlock
                            required property var modelData
                            Layout.fillWidth: true
                            spacing: Theme.space(2)
                            Rule {}
                            Caption { text: groupBlock.modelData.label; color: Theme.muted; font.weight: Font.Medium }
                            Meta { visible: !groupBlock.modelData.rows.length; text: qsTr("None") }
                            Repeater {
                                model: groupBlock.modelData.rows
                                delegate: RowLayout {
                                    id: setting
                                    required property var modelData
                                    Layout.fillWidth: true
                                    Caption {
                                        Layout.fillWidth: true
                                        Layout.minimumWidth: 0
                                        wrapMode: Text.WrapAnywhere
                                        elide: Text.ElideNone
                                        text: setting.modelData[1] === "seconds" ? qsTr("Time limit (s)")
                                            : setting.modelData[1] === "unimproved_seconds" ? qsTr("No improvement (s)")
                                            : setting.modelData.slice(0, 2).filter(Boolean).map(k => {
                                                const words = String(k).replace(/_/g, " ")
                                                return words.charAt(0).toUpperCase() + words.slice(1)
                                            }).join(" · ")
                                    }
                                    // Values as values: a digest shows its sigil, nothing is quoted.
                                    readonly property var raw: setting.modelData[2]
                                    readonly property bool hash: typeof raw === "string" && /^[0-9a-f]{40,}$/.test(raw)
                                    Digest {
                                        visible: setting.hash
                                        digest: setting.hash ? setting.raw : ""
                                        color: Theme.text
                                    }
                                    TextEdit {
                                        visible: !setting.hash
                                        Layout.maximumWidth: runSettings.availableWidth * 0.48
                                        readOnly: true
                                        selectByMouse: true
                                        wrapMode: TextEdit.WrapAnywhere
                                        color: setting.raw === null || setting.raw === undefined ? Theme.faint : Theme.text
                                        font.family: inspector.app.monoFamily
                                        textFormat: TextEdit.PlainText
                                        text: setting.raw === null || setting.raw === undefined ? "—"
                                            : typeof setting.raw === "string" ? setting.raw : JSON.stringify(setting.raw)
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: inspector.mode === "fill"
            enabled: !inspector.pending && !inspector.stale
            RowLayout {
                visible: !!inspector.answer?.items
                SearchField {
                    id: fillFilter
                    Shortcut {
                        sequences: inspector.searchKeys
                        enabled: inspector.activePage && inspector.visible && fillFilter.visible && fillFilter.enabled && !fillFilter.activeFocus
                        onActivated: fillFilter.forceActiveFocus()
                    }
                    Layout.fillWidth: true
                    placeholderText: Accessible.name
                    sequences: inspector.searchKeys
                    Accessible.name: qsTr("Find an open item by name or ID")
                    onTextChanged: rankings.positionViewAtBeginning()
                }
                Caption {
                    text: fillFilter.text.trim() ? qsTr("%1 of %2 open items").arg(rankings.count).arg(inspector.answer?.items?.length ?? 0)
                          : rankings.count === 0 ? qsTr("No open items.")
                          : rankings.count === 1 ? qsTr("1 open item") : qsTr("%1 open items").arg(rankings.count)
                }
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
                model: {
                    const items = inspector.answer?.items ?? []
                    if (!fillFilter.text.trim()) return items
                    const keys = items.map((item, i) => ({title: item.label ?? item.id, group: "", detail: item.id, i: i}))
                    return JSON.parse(inspector.app.search(fillFilter.text, JSON.stringify(keys))).map(hit => items[hit.item.i])
                }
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
                                ScoreReadout { Layout.fillWidth: true; value: option.modelData.score; ink: option.modelData.feasible ? Theme.mint : Theme.amber }
                                RowLayout { Meta { text: "Δ" } ScoreReadout { value: option.modelData.delta; difference: true } }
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
                                onClicked: inspector.request("fill_apply", Object.assign(inspector.planSource(), {
                                    item: entry.modelData.id, value: option.modelData.id, profile: inspector.profile,
                                    expected_revision: inspector.answer.revision}))
                            }
                        }
                    }
                    Rule {}
                }
            }
        }
        AssignmentChanges {
            id: changes
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: (inspector.mode === "changes" || inspector.mode === "snapshots") && !!report
            report: inspector.answer
            replay: inspector.mode === "snapshots"
            app: inspector.app
            searchKeys: inspector.searchKeys
            onLocate: (key, before) => {
                inspector.mode = "view"
                inspector.answer = null
                if (before) {
                    inspector.revealKey = key
                    inspector.replay({saved: true, elapsed_ms: inspector.pinnedMs})
                } else inspector.locate(key)
            }
        }
        Flickable {
            id: scroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: !changes.visible && inspector.mode !== "fill" && (inspector.mode !== "view" || !inspector.drawing)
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
                CheckBox {
                    id: keepEarlier
                    visible: !!inspector.disruptionDay
                    enabled: !inspector.saving
                    text: qsTr("Freeze assignments before %1 at midnight for the next solve").arg(inspector.disruptionDay)
                }
                StudioButton {
                    visible: !!inspector.edit
                    enabled: !inspector.saving && !!inspector.revision && !!inspector.edit && inspector.edit.fields.every(f => f.optional || inspector.values[f.name] !== undefined)
                    text: qsTr("Create replan")
                    onClicked: inspector.request("dataset_patch", {dataset: inspector.dataset, from_run: inspector.run || undefined,
                        expected_revision: inspector.revision, edits:[{edit: inspector.edit.id, args: inspector.values}]})
                }

            }
        }
    }
}
