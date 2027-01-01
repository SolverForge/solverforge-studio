pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import ai.solverforge.studio

ScrollView {
    id: view
    background: null
    required property AppController app
    readonly property var record: app.investigation ? JSON.parse(app.investigation) : ({})
    readonly property var dossier: record.dossier
    readonly property var files: record.mapped_files ?? []
    readonly property string file: dossier?.file ?? record.file ?? files[0] ?? ""
    property var pins: []
    readonly property bool pinned: pins.includes(selection)
    function switchFile(name: string) {
        if (!name || name === file || app.inspecting || preview) return
        importing = false
        originalPlan = false
        planFile.text = ""
        selection = ""
        lastFocus = 0
        pins = []
        scroller.contentY = 0
        act("check.inspect", {file: name})
    }
    readonly property var preview: record.proposal
    readonly property var imported: record.imported
    property bool importing: false
    property bool originalPlan: false
    property bool correcting: false
    Connections {
        target: view.app
        function onInspectingChanged() { if (!view.app.inspecting) view.correcting = false }
    }
    readonly property var applied: originalPlan ? null : record.child
    readonly property Flickable scroller: contentItem as Flickable
    objectName: "checkView"
    readonly property var transfer: preview?.diff ?? applied
    readonly property var plan: applied ? applied.plan : dossier?.parent
    readonly property var report: plan?.report
    readonly property var decisions: report?.mapping?.decisions ?? []
    readonly property var failures: report?.violations ?? []
    readonly property var mapping: decisions.find(d => d.id === selection)
    readonly property var repair: dossier?.repairs?.[selection]
    readonly property var destinations: (mapping?.choices ?? []).map(c => c.value).filter(v => v !== mapping?.decoded)
    readonly property bool ready: !!dossier && !app.inspecting
    readonly property bool canMove: ready && !record.child && !preview && !pinned && !!mapping && !!target.currentText
    readonly property bool canApply: ready && !!preview && preview.diff.plan.report.domain_feasibility === "pass" && preview.diff.plan.report.original_feasibility === "pass"
    property string selection: ""
    property int violation: -1
    readonly property var contributors: failures[violation]?.contributors ?? []
    property var resumePoint: null
    readonly property var bookmark: !plan || resumePoint ? null : ({id: app.projectId,
        revision: app.projectRevision, page: "dispatch", file, selection, violation, originalPlan, plan: plan.digest})
    function showPlan(original: bool) {
        originalPlan = original && !!record.child
        selection = record.child?.item ?? ""
        violation = -1
        scroller.contentY = 0
    }
    function restorePosition() {
        if (!resumePoint || !dossier) return
        const saved = resumePoint
        if (saved.file && saved.file !== file && files.includes(saved.file)) {
            switchFile(saved.file)
            return
        }
        originalPlan = saved.originalPlan && !!record.child
        if (saved.plan === plan?.digest) {
            selection = saved.selection
            violation = saved.violation ?? -1
            lastFocus = request?.sequence ?? 0
        }
        resumePoint = null
    }
    onResumePointChanged: if (resumePoint) Qt.callLater(restorePosition)
    onDossierChanged: if (resumePoint) Qt.callLater(restorePosition)
    property int lastFocus: 0
    readonly property var request: record.focus
    onRequestChanged: Qt.callLater(acceptFocus)
    function acceptFocus() {
        if (!request || request.sequence <= lastFocus || request.revision !== app.projectRevision) return
        if (request.plan !== plan?.digest || !decisions.some(m => m.id === request.entity)) return
        lastFocus = request.sequence
        choose(request.entity, -1)
    }
    property var backKeys: []
    property var trail: []
    readonly property string subject: app.projectRevision + ":" + file + ":" + (plan?.digest ?? "")
    onSubjectChanged: { trail = []; violation = -1 }
    function remember() {
        trail = trail.slice(-63).concat([{id: selection, scroll: scroller.contentY,
            yaw: volume.yaw, pitch: volume.pitch, zoom: volume.zoom, pan: volume.pan,
            exploded: volume.exploded, isolated: volume.isolated, section: volume.section,
            table: volume.tabular, violation: violation}])
    }
    function choose(id: string, issue: int) {
        if (preview || (selection === id && violation === issue)) return
        remember()
        selection = id
        violation = issue
    }
    function back() {
        if (!trail.length) return
        const last = trail[trail.length - 1]
        trail = trail.slice(0, -1)
        selection = last.id
        violation = last.violation
        volume.tabular = last.table
        volume.yaw = last.yaw
        volume.pitch = last.pitch
        volume.zoom = last.zoom
        volume.pan = last.pan
        volume.exploded = last.exploded
        volume.isolated = last.isolated
        volume.section = last.section
        scroller.contentY = last.scroll
    }
    Shortcut { sequences: view.backKeys; enabled: view.visible && view.trail.length > 0; onActivated: view.back() }
    readonly property var sourceLines: dossier?.source?.split("\n") ?? []
    readonly property var links: {
        const entries = []
        const issue = failures[violation]
        if (issue?.row != null) entries.push({row: issue.row, label: issue.constraint})
        const ids = new Set(issue?.contributors ?? [])
        if (selection) ids.add(selection)
        for (const d of decisions) {
            if (ids.has(d.id)) entries.push({row: d.row, line: d.line, id: d.id,
                label: d.entity + " → " + (d.decoded ?? "—") + " · " + d.rule})
        }
        for (const change of transfer?.changes?.rows ?? []) {
            entries.push({row: change.index, line: change.line,
                label: change.id + " · " + change.before + " → " + change.after})
        }
        return entries
    }
    function describe(issue: var): string {
        const measure = issue.quantity == null ? "" : " · " + issue.quantity
            + (issue.limit == null ? "" : (issue.quantity > issue.limit ? " > " : issue.quantity < issue.limit ? " < " : " = ") + issue.limit)
        return [issue.constraint, issue.detail?.bin ?? issue.resource, issue.contributors.join(", ")].filter(Boolean).join(" · ") + measure
    }
    function pin(id: string) { pins = pins.includes(id) ? pins.filter(p => p !== id) : pins.concat([id]) }
    /// What the selected assignment offers; `words` is the row as text.
    function rowActions(id: string, words: string): var {
        const open = !record.child && !preview
        return [{text: qsTr("Preview move to %1").arg(target.currentText), icon: "play", sequence: "Return", applies: canMove && selection === id, run: () => move()},
                {text: pins.includes(id) ? qsTr("Unpin") : qsTr("Pin"), icon: pins.includes(id) ? "pin-off" : "pin", applies: open && ready && decisions.some(d => d.id === id), run: () => pin(id)}, "-",
                {text: qsTr("Copy details"), icon: "copy", run: () => app.copyText(words)}]
    }
    function move() {
        if (canMove) act("check.preview", {parent: record.active, item: selection, destination: target.currentText, pins: pins})
    }
    clip: true
    contentWidth: Math.max(availableWidth, 720)
    contentHeight: page.implicitHeight
    Shortcut { sequences: ["Return", "Enter"]; enabled: view.visible && view.canMove && !view.importing && !target.popup.visible && !kit.visible; onActivated: view.move() }
    Shortcut { sequences: ["Ctrl+Return", "Ctrl+Enter"]; enabled: view.visible && view.canApply; onActivated: view.finish("check.apply") }
    Shortcut { sequence: "Escape"; enabled: view.visible && view.ready && !!view.preview; onActivated: view.finish("check.discard") }
    function act(op: string, args: var) {
        if (file && !args.file) args.file = file
        app.investigate(op, JSON.stringify(args))
    }
    function finish(op: string) {
        act(op, {preview: preview.preview, digest: preview.digest})
    }
    function verdict(field: string): string {
        if (!dossier) return ""
        const before = dossier.parent.report[field]
        return transfer ? before + " → " + transfer.plan.report[field] : before
    }
    function tone(field: string): color {
        const value = verdict(field).split(" → ").pop()
        return value === "pass" ? Theme.mint : value === "fail" ? Theme.coral : Theme.amber
    }
    component Caption: Text { color: Theme.muted; font.pixelSize: Theme.sizeUi; textFormat: Text.PlainText }
    component Heading: Text { color: Theme.text; font.pixelSize: Theme.sizeTitle; font.weight: Font.DemiBold }
    component Rule: Rectangle { Layout.fillWidth: true; height: 1; color: Theme.separator }
    // One decision or violation as a record: what, where it sits, and the
    // reading on the right in mono. The selected one carries the rail's edge.
    component RecordRow: AbstractButton {
        id: record
        property bool selected
        property color tone: Theme.mint
        property string lead
        property string subject
        property string reading
        property string note
        property color readingTone: Theme.text
        Layout.fillWidth: true
        implicitHeight: 40
        hoverEnabled: true
        focusPolicy: Qt.StrongFocus
        opacity: enabled ? 1 : 0.45
        Accessible.role: Accessible.Button
        background: Rectangle {
            color: record.selected ? Theme.raised : record.hovered ? Theme.hover : Theme.surface
            border.color: record.visualFocus ? Theme.mint : "transparent"
            Behavior on color { ColorAnimation { duration: Theme.motion; easing.type: Easing.OutCubic } }
            Rectangle { width: 2; height: parent.height; color: record.tone; visible: record.selected || record.tone === Theme.coral }
            Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Theme.separator }
        }
        contentItem: RowLayout {
            spacing: Theme.space(3)
            Text {
                Layout.leftMargin: Theme.space(3)
                color: Theme.text
                font.pixelSize: Theme.sizeUi
                font.weight: record.selected ? Font.DemiBold : Font.Medium
                text: record.lead
                textFormat: Text.PlainText
            }
            Text {
                Layout.fillWidth: true
                color: Theme.muted
                elide: Text.ElideRight
                font.family: "JetBrains Mono"
                font.pixelSize: Theme.sizeUi
                text: record.subject
                textFormat: Text.PlainText
            }
            Text {
                visible: text.length > 0
                color: record.readingTone
                font.family: "JetBrains Mono"
                font.pixelSize: Theme.sizeUi
                text: record.reading
                textFormat: Text.PlainText
            }
            Text {
                Layout.rightMargin: Theme.space(3)
                Layout.preferredWidth: 96
                horizontalAlignment: Text.AlignRight
                color: Theme.faint
                font.family: "JetBrains Mono"
                font.pixelSize: Theme.sizeMeta
                text: record.note
                textFormat: Text.PlainText
            }
        }
    }
    ColumnLayout {
        id: page
        width: view.contentWidth
        spacing: 16
        ColumnLayout {
            Layout.fillWidth: true
            Layout.leftMargin: Theme.space(6)
            Layout.rightMargin: Theme.space(6)
            Layout.topMargin: Theme.space(3)
            Layout.bottomMargin: Theme.space(6)
            spacing: Theme.space(3)
            RowLayout {
                Layout.fillWidth: true
                Digest { prefix: qsTr("plan"); digest: view.plan?.digest ?? ""; copyable: true }
                Digest { visible: !!view.preview; prefix: qsTr("preview"); digest: view.preview?.diff.plan.digest ?? ""; color: Theme.mint; copyable: true }
                Item { Layout.fillWidth: true }
                Caption { visible: view.files.length < 2; text: view.file; elide: Text.ElideMiddle; Layout.fillWidth: true }
                ComboBox {
                    objectName: "checkFile"
                    visible: view.files.length > 1
                    enabled: !view.app.inspecting && !view.preview && !kit.visible
                    Accessible.name: qsTr("Mapped formulation")
                    Layout.fillWidth: true
                    Layout.minimumWidth: 105
                    model: view.files
                    currentIndex: view.files.indexOf(view.file)
                    onActivated: index => view.switchFile(view.files[index])
                }
                StudioButton {
                    text: view.importing ? qsTr("Close import") : qsTr("Import plan…")
                    enabled: view.ready && !view.preview
                    onClicked: {
                        view.importing = !view.importing
                        if (view.importing) planFile.forceActiveFocus()
                    }
                }
                StudioButton {
                    text: qsTr("Export sample optimizer…")
                    enabled: view.ready && !kit.visible
                    onClicked: { kit.result = ""; kit.failure = ""; destination.clear(); kit.visible = true; destination.forceActiveFocus() }
                }
            }
            ColumnLayout {
                id: kit
                Layout.fillWidth: true
                visible: false
                spacing: Theme.space(3)
                property bool busy: false
                property string result: ""
                property string failure: ""
                Connections {
                    target: view.app
                    function onWorkbenchReply(tag: string, text: string) {
                        if (tag !== "dispatch:export" || !kit.busy) return
                        const reply = JSON.parse(text)
                        kit.busy = false
                        if (reply.ok) kit.result = reply.path
                        else kit.failure = reply.error
                    }
                }
                FolderDialog {
                    id: parentFolder
                    title: qsTr("Choose where to create dispatch-kit")
                    onAccepted: destination.text = String(view.app.localPath(selectedFolder)).replace(/[\\/]$/, "") + "/dispatch-kit"
                }
                Rule {}
                Heading { text: qsTr("Export dispatch optimizer") }
                Caption {
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    text: qsTr("SolverForge source · lockfile · independent checker · test plans")
                }
                RowLayout {
                    Layout.fillWidth: true
                    visible: !kit.result && Qt.platform.os !== "wasm"
                    enabled: !kit.busy
                    TextField {
                        id: destination
                        Layout.fillWidth: true
                        placeholderText: qsTr("Full path to a new folder")
                        Accessible.name: placeholderText
                        onTextChanged: kit.failure = ""
                        onAccepted: if (exportButton.enabled) exportButton.click()
                    }
                    StudioButton { text: qsTr("Browse…"); onClicked: parentFolder.open() }
                }
                Caption {
                    Layout.fillWidth: true
                    visible: !!kit.failure || !!kit.result
                    wrapMode: Text.Wrap
                    color: kit.failure ? Theme.amber : Theme.mint
                    text: kit.failure || qsTr("Source exported to %1. Follow MODEL.md there to build and verify it.").arg(kit.result)
                    Accessible.role: Accessible.AlertMessage
                    Accessible.name: text
                }
                RowLayout {
                    Item { Layout.fillWidth: true }
                    StudioButton { text: kit.result ? qsTr("Done") : qsTr("Cancel"); enabled: !kit.busy; onClicked: kit.visible = false }
                    StudioButton {
                        id: exportButton
                        visible: !kit.result
                        enabled: !kit.busy && (Qt.platform.os === "wasm" || !!destination.text.trim())
                        text: kit.busy ? qsTr("Exporting…") : qsTr("Export source")
                        kind: "primary"
                        onClicked: {
                            kit.failure = ""
                            kit.busy = true
                            view.app.workbench("dispatch:export", "workbench.export_dispatch", JSON.stringify({path: destination.text.trim()}))
                        }
                    }
                }
                Rule {}
            }
            RowLayout {
                visible: !view.dossier
                Caption { text: view.record.error ?? qsTr("Checking the original formulation…"); color: Theme.amber }
                StudioButton { visible: !!view.record.error; text: qsTr("Retry"); onClicked: view.act("check.inspect", {}) }
            }
            ColumnLayout {
                Layout.fillWidth: true
                visible: !!view.dossier
                spacing: 14
                ColumnLayout {
                    Layout.fillWidth: true
                    visible: view.importing && !view.preview
                    enabled: view.ready
                    Caption { text: qsTr("Assignments or column values with optional pins · the active plan is kept") }
                    FileDialog {
                        id: planPicker
                        title: qsTr("Select a checked request")
                        nameFilters: [qsTr("Plan (*.json)")]
                        onAccepted: planFile.text = view.app.localPath(selectedFile)
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        TextField {
                            id: planFile
                            visible: Qt.platform.os !== "wasm"
                            Layout.fillWidth: true
                            placeholderText: qsTr("Full path to request.json")
                            Accessible.name: placeholderText
                            onAccepted: if (checkPlan.enabled) checkPlan.click()
                        }
                        StudioButton {
                            text: Qt.platform.os === "wasm" ? qsTr("Check and import JSON…") : qsTr("Browse…")
                            onClicked: Qt.platform.os === "wasm" ? view.act("check.import", {}) : planPicker.open()
                        }
                        StudioButton {
                            id: checkPlan
                            visible: Qt.platform.os !== "wasm"
                            text: qsTr("Check and import")
                            kind: "primary"
                            enabled: !!planFile.text.trim()
                            onClicked: view.act("check.import", {path: planFile.text.trim()})
                        }
                    }
                    Caption {
                        Layout.fillWidth: true
                        visible: !!view.record.import_error || !!view.record.import_violations
                        color: Theme.coral
                        wrapMode: Text.Wrap
                        textFormat: Text.PlainText
                        text: view.record.import_error ?? (view.record.import_violations?.length
                            ? qsTr("Plan rejected") + "\n" + view.record.import_violations.map(issue => view.describe(issue)).join("\n")
                            : qsTr("Plan not imported · feasibility unknown"))
                        Accessible.role: Accessible.AlertMessage
                        Accessible.name: text
                    }
                    Digest { visible: !!view.imported && !view.record.import_error && !view.record.import_violations; prefix: qsTr("Imported · objective %1").arg(view.imported?.objective ?? ""); digest: view.imported?.digest ?? ""; copyable: true }
                }
                // The two authorities and the objective, side by side: each
                // verdict keeps its own plate so they are never read as one.
                RowLayout {
                    Layout.fillWidth: true
                    spacing: Theme.space(2)
                    Repeater {
                        model: [["original_feasibility", qsTr("Formulation")], ["domain_feasibility", qsTr("Business rules")]]
                        delegate: Witness {
                            required property var modelData
                            readonly property var steps: view.verdict(modelData[0]).split(" → ")
                            Layout.fillWidth: true
                            Layout.preferredWidth: 1
                            verdict: steps[steps.length - 1]
                            authority: modelData[1]
                            detail: steps.length > 1 ? qsTr("was %1").arg(steps[0]) : ""
                        }
                    }
                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredWidth: 1
                        Layout.fillHeight: true
                        color: Theme.surface
                        Accessible.role: Accessible.StaticText
                        Accessible.name: qsTr("Objective %1").arg(objective.text)
                        ColumnLayout {
                            anchors.left: parent.left
                            anchors.leftMargin: Theme.space(5)
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: Theme.space(2)
                            Text {
                                id: objective
                                color: Theme.text
                                font.family: "JetBrains Mono"
                                font.pixelSize: Theme.sizeTitle
                                text: (view.plan?.objective ?? "—") + (view.preview ? "  →  " + view.preview.diff.plan.objective : "")
                                textFormat: Text.PlainText
                            }
                            Text { color: Theme.muted; font.pixelSize: Theme.sizeUi; text: qsTr("Objective") }
                        }
                    }
                }
                Flow {
                    Layout.fillWidth: true
                    spacing: Theme.space(2)
                    visible: !!view.record.child || !!view.report?.unmapped?.length
                    StudioButton { visible: !!view.record.child; text: view.originalPlan ? qsTr("Show applied plan") : qsTr("Show original"); onClicked: view.showPlan(!view.originalPlan) }
                    Caption { visible: !!view.report?.unmapped?.length; text: qsTr("Unmapped columns: %1").arg(view.report?.unmapped?.join(", ") ?? ""); color: Theme.amber }
                }
                Repeater {
                    model: view.failures
                    delegate: RecordRow {
                        id: issue
                        required property int index
                        required property var modelData
                        objectName: "violation-" + index
                        tone: Theme.coral
                        selected: view.violation === index
                        enabled: !view.preview
                        lead: modelData.constraint ?? ""
                        subject: [modelData.detail?.bin ?? modelData.resource, modelData.contributors.join(", ")].filter(Boolean).join("  ·  ")
                        reading: modelData.quantity == null ? "" : modelData.quantity + (modelData.limit == null ? "" : (modelData.quantity > modelData.limit ? " > " : modelData.quantity < modelData.limit ? " < " : " = ") + modelData.limit)
                        Accessible.name: view.describe(modelData)
                        onClicked: view.choose(modelData.contributors[0] ?? "", index)
                        Keys.forwardTo: [issueMenu]
                        ContextArea { id: issueMenu; actions: () => view.rowActions(view.selection, view.describe(issue.modelData)); onOpening: issue.click() }
                    }
                }
                Flow {
                    Layout.fillWidth: true
                    spacing: 8
                    ComboBox {
                        id: target
                        visible: !view.record.child && !view.preview
                        enabled: !!view.mapping && !view.pinned
                        width: 185
                        Accessible.name: qsTr("Move to resource")
                        model: view.destinations
                        displayText: currentText || qsTr("Select an item")
                        property string chosen: ""
                        readonly property string itemId: view.selection
                        onItemIdChanged: chosen = ""
                        currentIndex: Math.max(0, view.destinations.indexOf(chosen || view.repair?.destination))
                        onActivated: chosen = currentText
                    }
                    StudioButton {
                        visible: !view.record.child && !view.preview && !!view.mapping
                        enabled: view.ready
                        text: (view.pinned ? qsTr("Unpin %1") : qsTr("Pin %1")).arg(view.selection)
                        onClicked: view.pin(view.selection)
                    }
                    StudioButton { visible: !view.record.child && !view.preview; enabled: view.canMove; kind: "primary"; text: qsTr("Preview move"); onClicked: view.move() }
                    StudioButton { visible: !!view.preview; enabled: view.canApply; kind: "primary"; text: qsTr("Apply"); onClicked: view.finish("check.apply") }
                    StudioButton { visible: !!view.preview; enabled: view.ready; text: qsTr("Discard"); onClicked: view.finish("check.discard") }
                    StudioButton { visible: view.failures.length > 0 && !view.preview; enabled: view.ready && !view.record.regression; text: view.record.regression ? qsTr("Regression saved") : qsTr("Save regression"); onClicked: view.act("check.capture", {}) }
                }
                Caption {
                    visible: !!view.transfer
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    color: Theme.mint
                    text: !view.transfer ? "" : (view.preview ? qsTr("Preview · ") : qsTr("Applied · ")) + view.transfer.item + " → " + view.transfer.destination + "    " + view.transfer.changes.columns.map(c => c.symbol + ": " + c.before + " → " + c.after).join(" · ")
                }
                Repeater {
                    model: view.preview?.diff.plan.report.violations ?? []
                    delegate: Caption { required property var modelData; Layout.fillWidth: true; wrapMode: Text.Wrap; color: Theme.coral; text: view.describe(modelData) }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    visible: !!view.record.sample && !!view.record.regression && !view.preview
                    spacing: Theme.space(2)
                    Flow {
                        Layout.fillWidth: true
                        spacing: Theme.space(2)
                        StudioButton {
                            id: correctModel
                            objectName: "correctSampleModel"
                            enabled: view.ready
                            text: view.correcting ? qsTr("Building and checking…") : view.record.comparison ? qsTr("Replay again") : qsTr("Correct model and replay")
                            onClicked: {
                                view.correcting = true
                                view.act("check.correct_sample", {regression: view.record.regression})
                            }
                        }
                        Caption {
                            height: correctModel.height
                            verticalAlignment: Text.AlignVCenter
                            color: view.record.comparison ? Theme.mint : Theme.muted
                            text: view.record.comparison ? qsTr("Passed · overload rejected") : qsTr("Van 3 · remove the extra slot")
                        }
                    }
                    Caption {
                        Layout.fillWidth: true
                        visible: !!view.record.comparison_error
                        wrapMode: Text.Wrap
                        color: Theme.amber
                        text: qsTr("Unknown · %1").arg(view.record.comparison_error ?? "")
                        Accessible.role: Accessible.AlertMessage
                        Accessible.name: text
                    }
                    GridLayout {
                        Layout.fillWidth: true
                        Layout.maximumWidth: 480
                        Layout.alignment: Qt.AlignLeft
                        visible: !!view.record.comparison
                        columns: 3
                        columnSpacing: Theme.space(3)
                        Caption { text: qsTr("Capacity rule") }
                        Caption { text: qsTr("Before") }
                        Caption { text: qsTr("Corrected") }
                        Repeater {
                            model: view.record.comparison ? [qsTr("Pinned"), view.record.comparison.before.benchmark.score, view.record.comparison.after.benchmark.score,
                                qsTr("Saved overload"), view.record.comparison.before.replay, view.record.comparison.after.replay,
                                qsTr("Unpinned"), view.record.comparison.before.free.score, view.record.comparison.after.free.score] : []
                            delegate: ScoreReadout {
                                required property var modelData
                                Layout.fillWidth: true
                                value: typeof modelData === "string" ? modelData : modelData.hard + "hard/" + modelData.soft + "soft"
                            }
                        }
                    }
                }
                CapacityVolume {
                    id: volume
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.max(310, view.height * 0.46)
                    visible: bins.length > 0
                    bins: {
                        const snapshot = view.report
                        const quantities = new Map()
                        for (const demand of snapshot?.mapping?.capacity?.demands ?? []) quantities.set(demand.id, demand.quantity)
                        return (snapshot?.capacity_check?.resources ?? []).map(r => ({id:r.id, geometry:r.geometry, capacity:r.capacity, load:r.load,
                            items:r.contributors.map(key => ({id:key,quantity:quantities.get(key)}))}))
                    }
                    unit: view.report?.capacity_check?.unit ?? ""
                    lengthUnit: view.report?.capacity_check?.geometry?.unit ?? ""
                    selection: view.selection
                    contributors: view.contributors
                    previewMove: view.preview?.diff ?? null
                    onPicked: (bin, entity) => {
                        if (entity) view.choose(entity, -1)
                        else if (view.destinations.includes(bin)) target.chosen = bin
                    }
                }
                Heading { Layout.topMargin: Theme.space(4); text: view.applied ? qsTr("Assignments") : qsTr("Assignments and restricted repairs") }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 0
                    Repeater {
                        model: view.decisions
                        delegate: RecordRow {
                            id: decision
                            required property var modelData
                            readonly property bool locked: view.record.child ? Object.keys(view.record.child.plan.candidate.pins).includes(modelData.id) : view.pins.includes(modelData.id)
                            readonly property var best: view.applied || locked ? null : view.dossier?.repairs?.[modelData.id]
                            selected: view.selection === modelData.id
                            lead: modelData.entity
                            subject: modelData.decoded
                            reading: locked ? qsTr("pinned") : !best ? "" : best.destination ? "→  " + best.destination : best.status
                            note: best?.destination ? qsTr("bound %1").arg(best.restricted_bound ?? "—") : ""
                            readingTone: best && !best.destination ? Theme.faint : Theme.text
                            Accessible.name: [lead, subject, reading, note].filter(Boolean).join(", ")
                            onClicked: view.choose(modelData.id, -1)
                            Keys.forwardTo: [decisionMenu]
                            ContextArea { id: decisionMenu; actions: () => view.rowActions(decision.modelData.id, decision.Accessible.name); onOpening: decision.click() }
                        }
                    }
                }
                Heading { Layout.topMargin: Theme.space(4); visible: view.links.length > 0; text: qsTr("Formulation and source") }
                ListView {
                    id: sources
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.min(contentHeight, Math.max(200, view.height * 0.42))
                    visible: count > 0
                    clip: true
                    model: view.links
                    spacing: 12
                    ScrollBar.vertical: ScrollBar {}
                    delegate: ColumnLayout {
                        id: entry
                        required property var modelData
                        readonly property var modelRow: view.dossier?.original?.rows[modelData.row]
                        readonly property int lineNumber: modelData.line ?? modelRow?.line ?? 0
                        width: sources.width - 16
                        RowLayout {
                            Layout.fillWidth: true
                            Caption { Layout.fillWidth: true; wrapMode: Text.WrapAnywhere; text: entry.modelData.label }
                            StudioButton {
                                objectName: "source-" + (entry.modelData.id ?? "")
                                visible: !!entry.modelData.id && !view.preview
                                text: qsTr("Select item")
                                onClicked: {
                                    view.choose(entry.modelData.id, -1)
                                    view.scroller.contentY = Math.max(0, volume.mapToItem(view.scroller.contentItem, 0, 0).y - 60)
                                    volume.forceActiveFocus()
                                }
                            }
                        }
                        EquationText {
                            objectName: "equation-" + (entry.modelRow?.name ?? "")
                            Layout.fillWidth: true
                            wrapMode: Text.Wrap
                            expression: entry.modelRow ? constraint(entry.modelRow, i => view.dossier?.original?.columns[i]?.name ?? "?") : ""
                        }
                        Caption {
                            objectName: "line-" + (entry.modelRow?.name ?? "")
                            Layout.fillWidth: true
                            wrapMode: Text.WrapAnywhere
                            font.family: view.app.monoFamily
                            text: view.file + (entry.lineNumber ? ":" + entry.lineNumber + " · " + (view.sourceLines[entry.lineNumber - 1] ?? "") : " · " + (entry.modelRow?.name ?? entry.modelData.label))
                        }
                    }
                }
            }
        }
    }
}
