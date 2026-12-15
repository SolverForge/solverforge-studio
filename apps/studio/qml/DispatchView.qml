pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

ScrollView {
    id: view
    background: Rectangle { color: Theme.canvas }
    required property AppController app
    readonly property var state: app.investigation ? JSON.parse(app.investigation) : ({})
    readonly property var data: state.dossier
    readonly property var preview: state.proposal
    readonly property var applied: state.child
    readonly property var plan: applied ? applied.plan : data?.parent
    property string selection: "Van 3 capacity"
    property bool locked: true
    readonly property bool ready: !!data && !app.inspecting
    readonly property var mapping: data?.mapping.find(entry => entry.business_id === selection)
    clip: true
    contentWidth: availableWidth
    onDataChanged: if (!data) { selection = "Van 3 capacity"; locked = true }
    function act(op: string, args: var) { app.investigate(op, JSON.stringify(args)) }
    function move(id: string) {
        selection = id
        act("preview_move", {parent: state.active, entity: id, destination: "van-2", pins: locked ? ["C-100"] : []})
    }
    function finish(op: string) { act(op, {preview: preview.preview, digest: preview.digest}) }
    component Caption: Text { color: Theme.muted; font.pixelSize: 13; textFormat: Text.PlainText }
    component Heading: Text { color: Theme.text; font.pixelSize: 19; font.weight: Font.DemiBold }
    component Rule: Rectangle { Layout.fillWidth: true; height: 1; color: Theme.separator }
    ColumnLayout {
        width: view.availableWidth
        spacing: 16
        ColumnLayout {
            Layout.fillWidth: true
            Layout.margins: 24
            spacing: 16
            RowLayout {
                Layout.fillWidth: true
                Heading { text: qsTr("Van loading  /  Capacity check"); font.pixelSize: 23 }
                Item { Layout.fillWidth: true }
                Caption { text: view.data ? "HiGHS " + view.data.highs + "   ·   SolverForge   ·   Independent count" : "" }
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
                RowLayout {
                    Layout.fillWidth: true
                    Heading { color: view.applied ? Theme.mint : Theme.coral; text: view.applied ? qsTr("Validated child plan") : qsTr("Over capacity  ·  Van 3") }
                    StudioButton { visible: !view.applied; text: "101 > 100"; onClicked: view.selection = "Van 3 capacity" }
                    Caption { text: view.applied ? view.plan.minutes + qsTr(" additional minutes") : "99 + 1 + 1   ·   C-100, C-101" }
                    Item { Layout.fillWidth: true }
                    StudioButton { text: view.state.regression ? qsTr("Regression saved") : qsTr("Save regression"); enabled: view.ready && !view.state.regression && !view.preview; onClicked: view.act("dispatch.capture", {}) }
                }
                Rule {}
                CapacityVolume {
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.min(380, view.height * 0.4)
                    unit: qsTr("crates")
                    selection: view.selection
                    bins: {
                        const plan = view.preview && scrub.value >= 0.5 ? view.preview.diff.plan : view.plan
                        if (!plan) return []
                        const assigned = plan.candidate.assignments
                        return ["van-2", "van-3"].map((id,i) => ({
                            id, load: plan.loads[i], capacity: 100,
                            items: Object.keys(assigned).filter(k => assigned[k].normalized === id).map(k => ({id:k, quantity:1}))
                        }))
                    }
                    onPicked: (bin,entity) => view.selection = entity || (bin === "van-2" ? "Van 2 capacity" : "Van 3 capacity")
                }
                Repeater {
                    model: view.data ? ["van-2", "van-3"] : []
                    delegate: RowLayout {
                        id: lane
                        required property string modelData
                        required property int index
                        Layout.fillWidth: true
                        spacing: 12
                        StudioButton { text: lane.index ? "Van 3" : "Van 2"; onClicked: view.selection = text + " capacity" }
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
                                            border.color: block.moving || view.selection === block.modelData ? Theme.mint : lane.index && !view.applied ? Theme.coral : Theme.separator
                                        }
                                        onClicked: view.selection = modelData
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
                    visible: !view.applied && !view.preview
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
                            model: view.data ? view.data.source.trim().split("\n") : []
                            delegate: Rectangle {
                                id: line
                                required property int index
                                required property string modelData
                                readonly property var entry: view.data?.mapping.find(m => m.spans.some(span => span.line_start === index + 1))
                                Layout.fillWidth: true
                                implicitHeight: 23
                                color: view.mapping?.spans.some(span => span.line_start === index + 1) ? "#213C47" : Theme.canvas
                                Caption { x: 8; anchors.verticalCenter: parent.verticalCenter; font.family: view.app.monoFamily; text: (line.index + 1).toString().padStart(2) + "   " + line.modelData; color: line.entry ? Theme.text : Theme.muted }
                                TapHandler { enabled: !!line.entry; onTapped: view.selection = line.entry.business_id }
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
                        Caption { text: qsTr("Plan   %1").arg(view.state.active?.slice(0, 16) ?? ""); font.family: view.app.monoFamily }
                        Caption { text: qsTr("Original formulation   ·   %1").arg(view.plan?.report.original_feasibility ?? "") }
                        Caption { text: qsTr("Business rules   ·   %1").arg(view.plan?.report.domain_feasibility ?? "") }
                        Caption { text: qsTr("Implementation agreement   ·   %1").arg(view.plan?.report.implementation_agreement ?? "") }
                        Caption { visible: !!view.applied; text: qsTr("Parent   %1").arg(view.applied?.parent.slice(0, 16) ?? ""); font.family: view.app.monoFamily }
                    }
                }
            }
        }
    }
}
