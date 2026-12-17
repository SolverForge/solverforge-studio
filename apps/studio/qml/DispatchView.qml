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
    readonly property var state: app.investigation ? JSON.parse(app.investigation) : ({})
    readonly property var data: state.dossier
    readonly property var preview: state.proposal
    readonly property var imported: state.imported
    property bool importing: false
    property bool originalPlan: false
    readonly property var applied: originalPlan ? null : state.child
    function showPlan(original: bool) {
        originalPlan = original && !!state.child
        reviewing = false
        selection = original ? "Van 3 capacity" : state.child?.entity ?? "Van 3 capacity"
        contentItem.contentY = 0
    }
    readonly property var transfer: preview?.diff ?? applied
    property bool reviewing: false
    readonly property bool comparing: reviewing && !!transfer?.changes
    onTransferChanged: if (!transfer) reviewing = false
    readonly property var plan: applied ? applied.plan : data?.parent
    property string selection: "Van 3 capacity"
    readonly property var contributors: selection === "Van 3 capacity" ? plan?.report.violations[0]?.implicated ?? [] : []
    property int lastFocus: 0
    readonly property var request: state.focus
    onRequestChanged: Qt.callLater(acceptFocus)
    function acceptFocus() {
        if (!request || request.sequence <= lastFocus || request.revision !== app.projectRevision) return
        if (request.plan !== plan?.digest || !data?.mapping.some(m => m.business_id === request.entity)) return
        lastFocus = request.sequence
        choose(request.entity)
    }
    property var backKeys: []
    property var trail: []
    readonly property string subject: app.projectRevision + ":" + (plan?.digest ?? "")
    onSubjectChanged: trail = []
    function remember() {
        trail = trail.slice(-63).concat([{id: selection, scroll: (contentItem as Flickable).contentY,
            yaw: volume.yaw, pitch: volume.pitch, zoom: volume.zoom, pan: volume.pan,
            exploded: volume.exploded, isolated: volume.isolated, section: volume.section,
            table: volume.tabular, comparing: reviewing}])
    }
    function choose(id: string) {
        if (id === selection) return
        remember()
        selection = id
    }
    function back() {
        if (!trail.length) return
        const last = trail[trail.length - 1]
        trail = trail.slice(0, -1)
        selection = last.id
        reviewing = last.comparing && !!transfer
        volume.tabular = last.table
        volume.yaw = last.yaw
        volume.pitch = last.pitch
        volume.zoom = last.zoom
        volume.pan = last.pan
        volume.exploded = last.exploded
        volume.isolated = last.isolated
        volume.section = last.section
        contentItem.contentY = last.scroll
    }
    Shortcut { sequences: view.backKeys; enabled: view.visible && view.trail.length > 0; onActivated: view.back() }
    property bool locked: true
    readonly property bool ready: !!data && !app.inspecting
    readonly property var mapping: data?.mapping.find(entry => entry.business_id === selection)
    function sourceContext(): string {
        const rows = data.source.split("\n")
        const selected = mapping.spans.map(span => span.line_start)
        const context = [mapping.entity + " · " + mapping.domain_assignment]
        for (let i = 0; i < rows.length; ++i) {
            const tokens = rows[i].split(/[^A-Za-z0-9_]+/)
            const direct = selected.includes(i + 1)
            if (direct || (/[<>]=/.test(rows[i]) && mapping.source_variables.some(v => tokens.includes(v))))
                context.push((direct ? qsTr("Selected") : qsTr("Related")) + " · load.lp:" + (i + 1) + " · " + rows[i].trim())
        }
        return context.join("\n")
    }
    clip: true
    contentWidth: availableWidth
    onDataChanged: if (!data) { selection = "Van 3 capacity"; locked = true; originalPlan = false }
    function act(op: string, args: var) { app.investigate(op, JSON.stringify(args)) }
    function move(id: string) {
        choose(id)
        act("preview_move", {parent: state.active, entity: id, destination: "van-2", pins: locked ? ["C-100"] : []})
    }
    function finish(op: string) {
        act(op, {preview: preview.preview, digest: preview.digest})
    }
    function verdict(field: string): string {
        if (!data) return ""
        const before = data.parent.report[field]
        return transfer ? before + " → " + transfer.plan.report[field] : before
    }
    component Caption: Text { color: Theme.muted; font.pixelSize: Theme.sizeUi; textFormat: Text.PlainText }
    component Heading: Text { color: Theme.text; font.pixelSize: Theme.sizeTitle; font.weight: Font.DemiBold }
    component Rule: Rectangle { Layout.fillWidth: true; height: 1; color: Theme.separator }
    ColumnLayout {
        width: view.availableWidth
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
                Heading { text: qsTr("Capacity check"); font.pixelSize: Theme.sizeTitle }
                Item { Layout.fillWidth: true }
                Caption { visible: view.width > 1100; text: view.data ? "HiGHS " + view.data.highs + "   ·   SolverForge   ·   Independent count" : "" }
                StudioButton {
                    text: view.importing ? qsTr("Close import") : qsTr("Import plan…")
                    enabled: view.ready && !view.preview
                    onClicked: {
                        view.importing = !view.importing
                        if (view.importing) planFile.forceActiveFocus()
                    }
                }
                StudioButton {
                    text: qsTr("Export optimizer…")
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
                    onAccepted: destination.text = view.app.localPath(selectedFolder).replace(/[\\/]$/, "") + "/dispatch-kit"
                }
                Rule {}
                Heading { text: qsTr("Export dispatch optimizer") }
                Caption {
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    text: qsTr("The two-crate example includes SolverForge source, locked dependencies, an independent checker and test plans. It excludes your edits, project files and chats.")
                }
                RowLayout {
                    Layout.fillWidth: true
                    visible: !kit.result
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
                }
                RowLayout {
                    Item { Layout.fillWidth: true }
                    StudioButton { text: kit.result ? qsTr("Done") : qsTr("Cancel"); enabled: !kit.busy; onClicked: kit.visible = false }
                    StudioButton {
                        id: exportButton
                        visible: !kit.result
                        enabled: !kit.busy && !!destination.text.trim()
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
                visible: !view.data
                Caption { text: view.state.error ?? qsTr("Checking the original formulation…"); color: Theme.amber }
                StudioButton { visible: !!view.state.error; text: qsTr("Retry"); onClicked: view.act("dispatch.inspect", {}) }
            }
            ColumnLayout {
                Layout.fillWidth: true
                visible: !!view.data
                spacing: 14
                ColumnLayout {
                    Layout.fillWidth: true
                    visible: view.importing && !view.preview
                    enabled: view.ready
                    Caption { text: qsTr("Check the exported optimizer’s JSON against load.lp. The active plan stays unchanged.") }
                    FileDialog {
                        id: planPicker
                        title: qsTr("Select a dispatch solution")
                        nameFilters: [qsTr("Dispatch plan (*.json)")]
                        onAccepted: planFile.text = view.app.localPath(selectedFile)
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        TextField {
                            id: planFile
                            Layout.fillWidth: true
                            placeholderText: qsTr("Full path to fresh.json")
                            Accessible.name: placeholderText
                            onAccepted: if (checkPlan.enabled) checkPlan.click()
                        }
                        StudioButton { text: qsTr("Browse…"); onClicked: planPicker.open() }
                        CheckBox { id: pinnedRun; text: qsTr("C-101 pinned to Van 2") }
                        StudioButton {
                            id: checkPlan
                            text: qsTr("Check and import")
                            kind: "primary"
                            enabled: !!planFile.text.trim()
                            onClicked: view.act("dispatch.import", {path: planFile.text.trim(), pinned: pinnedRun.checked})
                        }
                    }
                    Caption {
                        Layout.fillWidth: true
                        wrapMode: Text.Wrap
                        visible: !!view.state.import_error
                        color: Theme.coral
                        text: qsTr("Not imported: %1").arg(view.state.import_error ?? "")
                    }
                }
                Caption {
                    Layout.fillWidth: true
                    visible: !!view.imported
                    color: Theme.mint
                    wrapMode: Text.Wrap
                    text: {
                        const plan = view.imported
                        if (!plan) return ""
                        const decisions = plan.candidate.assignments
                        return qsTr("Last verified import · %1 min · C-100: %2 · C-101: %3 · loads: %4 / %5")
                            .arg(plan.minutes).arg(decisions["C-100"].normalized).arg(decisions["C-101"].normalized)
                            .arg(plan.loads[0]).arg(plan.loads[1]) + (plan.candidate.pins["C-101"] ? qsTr(" · C-101 pinned") : "")
                    }
                }
                RowLayout {
                    Layout.fillWidth: true
                    Heading { color: view.applied ? Theme.mint : Theme.coral; text: view.applied ? qsTr("Validated child plan") : qsTr("Over capacity  ·  Van 3") }
                    StudioButton { visible: !view.applied; text: "101 > 100"; onClicked: view.choose("Van 3 capacity") }
                    Caption { text: view.applied ? view.plan.minutes + qsTr(" additional minutes") : "99 + 1 + 1   ·   C-100, C-101" }
                    Item { Layout.fillWidth: true }
                    StudioButton {
                        visible: !!view.state.child
                        text: view.originalPlan ? qsTr("View child") : qsTr("View parent")
                        onClicked: view.showPlan(!view.originalPlan)
                    }
                    StudioButton {
                        visible: !!view.transfer?.changes
                        text: view.comparing ? qsTr("Show load") : qsTr("Changed rows")
                        onClicked: view.reviewing = !view.reviewing
                    }
                    StudioButton { text: view.state.regression ? qsTr("Regression saved") : qsTr("Save regression"); enabled: view.ready && !view.state.regression && !view.preview; onClicked: view.act("dispatch.capture", {}) }
                }
                Rule {}
                RowLayout {
                    Layout.fillWidth: true
                    StudioButton {
                        visible: !!view.request && view.request.plan !== view.plan?.digest && view.data?.mapping.some(m => m.business_id === view.request.entity)
                        text: qsTr("Locate %1 on this plan").arg(view.request?.entity ?? "")
                        onClicked: view.choose(view.request.entity)
                    }
                    Caption { Layout.fillWidth: true; text: view.selection; color: Theme.mint; elide: Text.ElideRight }
                    StudioButton {
                        readonly property int lineNumber: view.mapping?.spans.find(span => view.data.mapping.every(other => other === view.mapping || !other.spans.some(s => s.line_start === span.line_start)))?.line_start ?? 0
                        visible: lineNumber > 0
                        text: qsTr("load.lp:%1").arg(lineNumber)
                        onClicked: {
                            const row = sourceLines.itemAt(lineNumber - 1)
                            if (!row) return
                            view.remember()
                            row.forceActiveFocus()
                            view.contentItem.contentY = Math.max(0, view.contentHeight - view.availableHeight)
                        }
                    }
                }
                CapacityVolume {
                    id: volume
                    visible: !view.comparing
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.min(380, view.height * 0.4)
                    unit: qsTr("crates")
                    selection: view.selection
                    contributors: view.contributors
                    bins: {
                        const plan = view.preview && scrub.value >= 0.5 ? view.preview.diff.plan : view.plan
                        if (!plan) return []
                        const assigned = plan.candidate.assignments
                        return ["van-2", "van-3"].map((id,i) => ({
                            id, load: plan.loads[i], capacity: 100,
                            items: Object.keys(assigned).filter(k => assigned[k].normalized === id).map(k => ({id:k, quantity:1}))
                        }))
                    }
                    onPicked: (bin,entity) => view.choose(entity || (bin === "van-2" ? "Van 2 capacity" : "Van 3 capacity"))
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    visible: view.comparing
                    spacing: 4
                    RowLayout {
                        Layout.fillWidth: true
                        Heading { text: view.preview ? qsTr("Transfer preview") : qsTr("Changes from parent") }
                        Item { Layout.fillWidth: true }
                        Caption { text: qsTr("Delay in minutes") }
                        Heading {
                            text: view.data?.parent && view.transfer?.plan ? view.data.parent.minutes + " → " + view.transfer.plan.minutes : ""
                            font.family: view.app.monoFamily
                        }
                    }
                    RowLayout {
                        StudioButton { text: view.transfer?.entity ?? ""; onClicked: view.choose(text) }
                        Repeater {
                            model: view.transfer?.changes?.columns ?? []
                            delegate: Caption {
                                required property var modelData
                                Layout.leftMargin: 16
                                font.family: view.app.monoFamily
                                color: Theme.text
                                text: modelData.symbol + "   " + modelData.before + " → " + modelData.after
                            }
                        }
                        Item { Layout.fillWidth: true }
                        Caption { text: qsTr("Pinned: %1").arg(Object.keys(view.transfer?.plan.candidate.pins ?? {}).join(", ") || qsTr("none")) }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        Layout.topMargin: 10
                        Caption { Layout.preferredWidth: 170; text: qsTr("Capacity row") }
                        Caption { Layout.fillWidth: true; text: qsTr("Original formulation") }
                        Caption { Layout.preferredWidth: 144; text: qsTr("Assigned crates") }
                        Caption { Layout.preferredWidth: 106; text: qsTr("Source") }
                    }
                    Repeater {
                        model: view.transfer?.changes?.rows ?? []
                        delegate: AbstractButton {
                            id: change
                            required property var modelData
                            Layout.fillWidth: true
                            implicitHeight: 40
                            hoverEnabled: true
                            Accessible.name: qsTr("%1, %2 to %3 assigned crates, load.lp line %4").arg(modelData.id).arg(modelData.before).arg(modelData.after).arg(modelData.line)
                            onClicked: view.choose(modelData.id)
                            Keys.onReturnPressed: click()
                            background: Rectangle {
                                color: change.hovered || view.selection === change.modelData.id ? Theme.hover : Theme.surface
                                border.color: change.visualFocus ? Theme.blue : "transparent"
                                Rectangle { width: 3; height: parent.height; visible: view.selection === change.modelData.id; color: Theme.blue }
                            }
                            contentItem: RowLayout {
                                Caption { Layout.preferredWidth: 170; leftPadding: 10; text: change.modelData.id; color: Theme.text }
                                Caption { Layout.fillWidth: true; font.family: view.app.monoFamily; text: view.data?.source.split("\n")[change.modelData.line - 1].trim() ?? ""; color: Theme.text }
                                Caption { Layout.preferredWidth: 144; font.family: view.app.monoFamily; text: change.modelData.before + " → " + change.modelData.after; color: Theme.mint }
                                Caption { Layout.preferredWidth: 106; text: "load.lp:" + change.modelData.line; color: Theme.blue }
                            }
                        }
                    }
                }
                Repeater {
                    model: view.data ? ["van-2", "van-3"] : []
                    delegate: RowLayout {
                        id: lane
                        required property string modelData
                        required property int index
                        Layout.fillWidth: true
                        spacing: 12
                        StudioButton { text: lane.index ? "Van 3" : "Van 2"; onClicked: view.choose(text + " capacity") }
                        Rectangle {
                            Layout.fillWidth: true
                            implicitHeight: 60
                            color: Theme.surface
                            border.color: view.selection === (lane.index ? "Van 3 capacity" : "Van 2 capacity") ? Theme.blue : Theme.separator
                            Row {
                                anchors.verticalCenter: parent.verticalCenter
                                x: 16
                                spacing: 10
                                Caption { height: 34; width: 90; verticalAlignment: Text.AlignVCenter; text: lane.index ? "99 loaded" : "98 loaded" }
                                Repeater {
                                    model: ["C-100", "C-101"]
                                    delegate: StudioButton {
                                        id: block
                                        required property string modelData
                                        readonly property bool original: view.plan?.candidate.assignments[modelData].normalized === lane.modelData
                                        readonly property bool moving: view.preview?.diff.entity === modelData
                                        visible: original || moving
                                        text: modelData
                                        objectName: lane.modelData + ":" + modelData
                                        opacity: moving ? (original ? 1 - scrub.value * 0.6 : 0.4 + scrub.value * 0.6) : 1
                                        background: Rectangle {
                                            radius: Theme.radius
                                            color: !block.original ? "transparent" : view.selection === block.modelData ? "#254B48" : Theme.raised
                                            border.color: block.moving || view.selection === block.modelData ? Theme.mint : view.contributors.includes(block.modelData) ? Theme.coral : Theme.separator
                                        }
                                        onClicked: view.choose(modelData)
                                    }
                                }
                            }
                        }
                        Heading {
                            Layout.preferredWidth: 158
                            horizontalAlignment: Text.AlignRight
                            color: view.preview ? Theme.mint : lane.index && !view.applied ? Theme.coral : Theme.text
                            text: (view.plan?.loads[lane.index] ?? "") + (view.preview ? " → " + view.preview.diff.plan.loads[lane.index] : "") + " / 100"
                        }
                    }
                }
                RowLayout {
                    visible: !view.state.child && !view.preview
                    StudioButton { text: view.locked ? qsTr("Unlock C-100") : qsTr("Lock C-100"); onClicked: view.locked = !view.locked }
                    Item { Layout.fillWidth: true }
                    Repeater {
                        model: view.locked ? ["C-101"] : ["C-100", "C-101"]
                        delegate: StudioButton {
                            required property string modelData
                            enabled: view.ready
                            text: qsTr("Move %1  ·  +%2 min").arg(modelData).arg(view.data?.repairs[modelData].minutes ?? "")
                            kind: modelData === "C-101" ? "primary" : "secondary"
                            onClicked: view.move(modelData)
                        }
                    }
                }
                RowLayout {
                    visible: !!view.preview
                    Caption { color: Theme.mint; text: view.preview ? qsTr("Preview  ·  %1 to Van 2  ·  +%2 min").arg(view.preview.diff.entity).arg(view.preview.diff.plan.minutes) : "" }
                    Slider { id: scrub; Layout.fillWidth: true; value: 0.65; Accessible.name: qsTr("Transfer preview") }
                    StudioButton { text: qsTr("Discard"); enabled: view.ready; onClicked: view.finish("discard") }
                    StudioButton { text: qsTr("Apply as child"); kind: "primary"; enabled: view.ready; onClicked: view.finish("apply") }
                }
                Rule {}
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 22
                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.preferredWidth: 380
                        Heading { text: "load.lp" }
                        Repeater {
                            id: sourceLines
                            model: view.data ? view.data.source.replace(/\s+$/, "").split("\n") : []
                            delegate: Rectangle {
                                id: line
                                required property int index
                                required property string modelData
                                readonly property var matches: view.data?.mapping.filter(m => m.spans.some(span => span.line_start === index + 1)) ?? []
                                readonly property var entry: matches.find(m => m.business_id === view.selection) ?? (matches.length === 1 ? matches[0] : null)
                                Layout.fillWidth: true
                                implicitHeight: 23
                                color: view.mapping?.spans.some(span => span.line_start === index + 1) ? "#213C47" : Theme.canvas
                                Caption { x: 8; anchors.verticalCenter: parent.verticalCenter; font.family: view.app.monoFamily; text: (line.index + 1).toString().padStart(2) + "   " + line.modelData; color: line.entry ? Theme.text : Theme.muted }
                                activeFocusOnTab: !!entry
                                Accessible.role: entry ? Accessible.Button : Accessible.StaticText
                                Accessible.name: modelData
                                border.color: activeFocus ? Theme.blue : "transparent"
                                Keys.onReturnPressed: if (entry) view.choose(entry.business_id)
                                TapHandler { enabled: !!line.entry; onTapped: view.choose(line.entry.business_id) }
                            }
                        }
                    }
                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.preferredWidth: 330
                        Layout.alignment: Qt.AlignTop
                        spacing: 12
                        Heading { text: view.selection; color: Theme.blue }
                        Caption { text: view.mapping?.domain_assignment ?? ""; font.family: view.app.monoFamily }
                        Caption { text: view.mapping?.evaluator_rule ?? ""; Layout.fillWidth: true; wrapMode: Text.Wrap }
                        Rule {}
                        Caption { text: qsTr("Plan   %1").arg(view.plan?.digest.slice(0, 16) ?? ""); font.family: view.app.monoFamily }
                        Caption { visible: !!view.preview; text: qsTr("Preview   %1").arg(view.preview?.diff.plan.digest.slice(0, 16) ?? ""); font.family: view.app.monoFamily }
                        Caption { text: qsTr("Original formulation   ·   %1").arg(view.verdict("original_feasibility")) }
                        Caption { text: qsTr("Business rules   ·   %1").arg(view.verdict("domain_feasibility")) }
                        Caption { text: qsTr("Implementation agreement   ·   %1").arg(view.verdict("implementation_agreement")) }
                        Caption { visible: !!view.applied; text: qsTr("Parent   %1").arg(view.applied?.parent.slice(0, 16) ?? ""); font.family: view.app.monoFamily }
                    }
                }
            }
        }
    }
}
