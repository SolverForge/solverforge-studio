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
    readonly property var preview: record.proposal
    readonly property var imported: record.imported
    property bool importing: false
    property bool originalPlan: false
    readonly property var applied: originalPlan ? null : record.child
    readonly property Flickable scroller: contentItem as Flickable
    function showPlan(original: bool) {
        originalPlan = original && !!record.child
        reviewing = false
        selection = original ? "Van 3 capacity" : record.child?.entity ?? "Van 3 capacity"
        scroller.contentY = 0
    }
    readonly property var transfer: preview?.diff ?? applied
    property bool reviewing: false
    readonly property bool comparing: reviewing && !!transfer?.changes
    onTransferChanged: if (!transfer) reviewing = false
    readonly property var plan: applied ? applied.plan : dossier?.parent
    property string selection: "Van 3 capacity"
    readonly property var contributors: selection === "Van 3 capacity" ? plan?.report.violations[0]?.implicated ?? [] : []
    property int lastFocus: 0
    readonly property var request: record.focus
    onRequestChanged: Qt.callLater(acceptFocus)
    function acceptFocus() {
        if (!request || request.sequence <= lastFocus || request.revision !== app.projectRevision) return
        if (request.plan !== plan?.digest || !dossier?.mapping.some(m => m.business_id === request.entity)) return
        lastFocus = request.sequence
        choose(request.entity)
    }
    property var backKeys: []
    property var trail: []
    readonly property string subject: app.projectRevision + ":" + (plan?.digest ?? "")
    onSubjectChanged: trail = []
    function remember() {
        trail = trail.slice(-63).concat([{id: selection, scroll: scroller.contentY,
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
        scroller.contentY = last.scroll
    }
    Shortcut { sequences: view.backKeys; enabled: view.visible && view.trail.length > 0; onActivated: view.back() }
    property bool locked: true
    readonly property bool ready: !!dossier && !app.inspecting
    readonly property var mapping: dossier?.mapping.find(entry => entry.business_id === selection)
    function sourceContext(): string {
        const rows = dossier.source.split("\n")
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
    onDossierChanged: if (!dossier) { selection = "Van 3 capacity"; locked = true; originalPlan = false }
    function act(op: string, args: var) { app.investigate(op, JSON.stringify(args)) }
    function move(id: string) {
        choose(id)
        act("preview_move", {parent: record.active, entity: id, destination: "van-2", pins: locked ? ["C-100"] : []})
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
                Digest { prefix: qsTr("plan"); digest: view.plan?.digest ?? "" }
                Digest { visible: !!view.preview; prefix: qsTr("preview"); digest: view.preview?.diff.plan.digest ?? ""; color: Theme.mint }
                Item { Layout.fillWidth: true }
                Repeater {
                    model: view.dossier && view.width > 1100 ? [["HiGHS", view.dossier.highs], ["SolverForge", ""], [qsTr("Judge"), qsTr("independent count")]] : []
                    delegate: RowLayout {
                        id: authority
                        required property var modelData
                        Layout.rightMargin: Theme.space(3)
                        spacing: Theme.space(1)
                        Caption { text: authority.modelData[0]; font.pixelSize: Theme.sizeMeta }
                        Caption { text: authority.modelData[1]; font.pixelSize: Theme.sizeMeta; font.family: view.app.monoFamily; color: Theme.faint }
                    }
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
                visible: !view.dossier
                Caption { text: view.record.error ?? qsTr("Checking the original formulation…"); color: Theme.amber }
                StudioButton { visible: !!view.record.error; text: qsTr("Retry"); onClicked: view.act("dispatch.inspect", {}) }
            }
            ColumnLayout {
                Layout.fillWidth: true
                visible: !!view.dossier
                spacing: 14
                ColumnLayout {
                    Layout.fillWidth: true
                    visible: view.importing && !view.preview
                    enabled: view.ready
                    Caption { text: qsTr("Checked against load.lp · the active plan is kept") }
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
                        visible: !!view.record.import_error
                        color: Theme.coral
                        text: qsTr("Not imported: %1").arg(view.record.import_error ?? "")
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
                    spacing: Theme.space(5)
                    // The record: the constraint by its mapped name and its reading.
                    Text {
                        color: Theme.text
                        font.pixelSize: Theme.sizeHero
                        font.weight: Font.DemiBold
                        text: view.applied ? qsTr("Validated child plan") : qsTr("Van 3 capacity")
                        textFormat: Text.PlainText
                    }
                    Text {
                        id: reading
                        color: view.applied ? Theme.mint : Theme.coral
                        font.family: view.app.monoFamily
                        font.pixelSize: Theme.sizeHero
                        text: view.applied ? "+" + view.plan.minutes + " min" : "101 > 100"
                        Accessible.role: Accessible.Button
                        Accessible.name: qsTr("Select Van 3 capacity")
                        TapHandler { enabled: !view.applied; onTapped: view.choose("Van 3 capacity") }
                        HoverHandler { enabled: !view.applied; cursorShape: Qt.PointingHandCursor }
                    }
                    Item { Layout.fillWidth: true }
                    RowLayout {
                        spacing: Theme.space(2)
                        Rectangle {
                            Layout.preferredWidth: 10
                            Layout.preferredHeight: 10
                            radius: view.applied ? 5 : 0
                            color: view.applied ? "transparent" : Theme.coral
                            border.color: view.applied ? Theme.mint : Theme.coral
                            border.width: 2
                        }
                        Text {
                            color: view.applied ? Theme.mint : Theme.coral
                            font.pixelSize: Theme.sizeUi
                            font.weight: Font.DemiBold
                            text: view.applied ? qsTr("Within capacity") : qsTr("Over capacity")
                        }
                    }
                    StudioButton {
                        visible: !!view.record.child
                        text: view.originalPlan ? qsTr("View child") : qsTr("View parent")
                        onClicked: view.showPlan(!view.originalPlan)
                    }
                    StudioButton {
                        visible: !!view.transfer?.changes
                        text: view.comparing ? qsTr("Show load") : qsTr("Changed rows")
                        onClicked: view.reviewing = !view.reviewing
                    }
                    StudioButton { text: view.record.regression ? qsTr("Regression saved") : qsTr("Save regression"); enabled: view.ready && !view.record.regression && !view.preview; onClicked: view.act("dispatch.capture", {}) }
                }
                // Three authorities, three answers, never merged into one.
                RowLayout {
                    Layout.fillWidth: true
                    spacing: Theme.space(4)
                    Repeater {
                        model: [[qsTr("Original formulation"), "original_feasibility"],
                                [qsTr("Business rules"), "domain_feasibility"],
                                [qsTr("Implementation agreement"), "implementation_agreement"]]
                        delegate: Witness {
                            required property var modelData
                            Layout.fillWidth: true
                            Layout.preferredWidth: 1
                            authority: modelData[0]
                            verdict: view.verdict(modelData[1]).split(" → ").pop()
                            detail: view.verdict(modelData[1]).includes("→") ? view.verdict(modelData[1]) : ""
                        }
                    }
                }
                RowLayout {
                    Layout.fillWidth: true
                    StudioButton {
                        visible: !!view.request && view.request.plan !== view.plan?.digest && view.dossier?.mapping.some(m => m.business_id === view.request.entity)
                        text: qsTr("Locate %1 on this plan").arg(view.request?.entity ?? "")
                        onClicked: view.choose(view.request.entity)
                    }
                    Caption { Layout.fillWidth: true; text: view.selection; color: Theme.mint; elide: Text.ElideRight }
                    StudioButton {
                        readonly property int lineNumber: view.mapping?.spans.find(span => view.dossier.mapping.every(other => other === view.mapping || !other.spans.some(s => s.line_start === span.line_start)))?.line_start ?? 0
                        visible: lineNumber > 0
                        text: qsTr("load.lp:%1").arg(lineNumber)
                        onClicked: {
                            const row = sourceLines.itemAt(lineNumber - 1)
                            if (!row) return
                            view.remember()
                            row.forceActiveFocus()
                            view.scroller.contentY = Math.max(0, view.contentHeight - view.availableHeight)
                        }
                    }
                }
                // Data sits on a plate; the wallpaper shows only between plates.
                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: instruments.implicitHeight + Theme.space(10)
                    color: Theme.surface
                    ColumnLayout {
                        id: instruments
                        x: Theme.space(5)
                        y: Theme.space(5)
                        width: parent.width - Theme.space(10)
                        spacing: 14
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
                            text: view.dossier?.parent && view.transfer?.plan ? view.dossier.parent.minutes + " → " + view.transfer.plan.minutes : ""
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
                                Caption { Layout.fillWidth: true; font.family: view.app.monoFamily; text: view.dossier?.source.split("\n")[change.modelData.line - 1].trim() ?? ""; color: Theme.text }
                                Caption { Layout.preferredWidth: 144; font.family: view.app.monoFamily; text: change.modelData.before + " → " + change.modelData.after; color: Theme.mint }
                                Caption { Layout.preferredWidth: 106; text: "load.lp:" + change.modelData.line; color: Theme.blue }
                            }
                        }
                    }
                }
                // The same bins as the volume, counted: one tick per crate.
                Repeater {
                    model: view.comparing ? [] : volume.bins
                    delegate: Comb {
                        required property var modelData
                        Layout.fillWidth: true
                        Layout.topMargin: Theme.space(3)
                        bin: ({ id: modelData.id === "van-2" ? "Van 2" : "Van 3", load: modelData.load,
                                capacity: modelData.capacity, items: modelData.items })
                        unit: qsTr("crates")
                        selection: view.selection
                        contributors: view.contributors
                        onPicked: id => view.choose(id)
                    }
                }
                RowLayout {
                    visible: !view.record.child && !view.preview
                    StudioButton { text: view.locked ? qsTr("Unlock C-100") : qsTr("Lock C-100"); onClicked: view.locked = !view.locked }
                    Item { Layout.fillWidth: true }
                    Repeater {
                        model: view.locked ? ["C-101"] : ["C-100", "C-101"]
                        delegate: StudioButton {
                            required property string modelData
                            enabled: view.ready
                            text: qsTr("Move %1  ·  +%2 min").arg(modelData).arg(view.dossier?.repairs[modelData].minutes ?? "")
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
                    }
                }
                // Data sits on a plate; the wallpaper shows only between plates.
                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: sourcePlate.implicitHeight + Theme.space(10)
                    color: Theme.surface
                    ColumnLayout {
                        id: sourcePlate
                        x: Theme.space(5)
                        y: Theme.space(5)
                        width: parent.width - Theme.space(10)
                        spacing: 14
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 22
                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.preferredWidth: 380
                        Heading { text: "load.lp" }
                        Repeater {
                            id: sourceLines
                            model: view.dossier ? view.dossier.source.replace(/\s+$/, "").split("\n") : []
                            delegate: Rectangle {
                                id: line
                                required property int index
                                required property string modelData
                                readonly property var matches: view.dossier?.mapping.filter(m => m.spans.some(span => span.line_start === index + 1)) ?? []
                                readonly property var entry: matches.find(m => m.business_id === view.selection) ?? (matches.length === 1 ? matches[0] : null)
                                Layout.fillWidth: true
                                implicitHeight: 23
                                color: view.mapping?.spans.some(span => span.line_start === index + 1) ? Theme.raised : "transparent"
                                Rectangle { width: 2; height: parent.height; color: Theme.blue; visible: line.color === Theme.raised }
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
                        Heading { text: view.selection }
                        EquationText {
                            visible: /^row:/.test(view.mapping?.domain_assignment ?? "")
                            Layout.fillWidth: true
                            expression: (view.mapping?.domain_assignment ?? "").replace(/^row:\s*/, "")
                        }
                        Caption { visible: !/^row:/.test(view.mapping?.domain_assignment ?? ""); text: view.mapping?.domain_assignment ?? ""; font.family: view.app.monoFamily }
                        Caption { text: view.mapping?.evaluator_rule ?? ""; Layout.fillWidth: true; wrapMode: Text.Wrap; font.family: view.app.monoFamily }
                        Rule {}
                        SpecRow { label: qsTr("Plan"); value: view.plan?.digest ?? ""; digest: true }
                        SpecRow { visible: !!view.preview; label: qsTr("Preview"); value: view.preview?.diff.plan.digest ?? ""; digest: true }
                        SpecRow { visible: !!view.applied; label: qsTr("Parent"); value: view.applied?.parent ?? ""; digest: true }
                        SpecRow { label: qsTr("Original formulation"); value: view.verdict("original_feasibility"); mono: false; valueColor: view.tone("original_feasibility") }
                        SpecRow { label: qsTr("Business rules"); value: view.verdict("domain_feasibility"); mono: false; valueColor: view.tone("domain_feasibility") }
                        SpecRow { label: qsTr("Implementation agreement"); value: view.verdict("implementation_agreement"); mono: false; valueColor: view.tone("implementation_agreement") }
                    }
                }
                    }
                }
            }
        }
    }
}
