pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import ai.solverforge.studio

// A run named in the conversation, in brief: what was solved, how it ended,
// what costs score, and a way to open it in Studio.
Rectangle {
    id: card
    required property AppController app
    /// The run id the message named: a Studio id or the plugin's own.
    required property string runId
    signal open(string model, string run)
    signal openBeside(string model, string run)
    property var run: null
    property string error: ""
    readonly property string tag: "card:" + runId
    readonly property var costing: (run?.analysis ?? []).filter(c => /[1-9]/.test(c.score ?? "")).slice(0, 6)

    Layout.fillWidth: true
    Layout.maximumWidth: 720
    implicitHeight: body.implicitHeight + Theme.space(6)
    color: Theme.surface
    border.color: Theme.separator
    radius: Theme.radius
    Accessible.role: Accessible.Grouping
    Accessible.name: qsTr("Run %1").arg(run?.label ?? runId)

    Component.onCompleted: app.workbench(tag, "workbench.run", JSON.stringify({run: runId, max_matches: 0}))
    Connections {
        target: card.app
        function onWorkbenchReply(tag: string, text: string) {
            if (tag !== card.tag) return
            const reply = JSON.parse(text)
            if (reply.ok) card.run = reply.run
            else card.error = reply.error ?? qsTr("This run is not in the project.")
        }
    }

    ColumnLayout {
        id: body
        anchors.fill: parent
        anchors.margins: Theme.space(3)
        spacing: Theme.space(2)
        Caption { visible: !card.run && !card.error; text: qsTr("Reading the run…") }
        Caption { visible: card.error !== ""; color: Theme.coral; text: card.error }
        RowLayout {
            visible: !!card.run
            Layout.fillWidth: true
            Text {
                Layout.fillWidth: true
                color: Theme.text
                font.pixelSize: Theme.sizeUi
                font.weight: Font.DemiBold
                elide: Text.ElideRight
                textFormat: Text.PlainText
                text: (card.run?.dataset_name ?? qsTr("Dataset")) + "  ·  " + (card.run?.label ?? card.run?.kind ?? "")
            }
            StatusItem {
                filled: true
                label: card.run?.status ?? ""
                tone: card.run?.status === "completed" ? Theme.mint
                      : card.run?.status === "solving" || card.run?.status === "queued" ? Theme.amber
                      : card.run?.status === "incomplete" ? Theme.blue : Theme.coral
            }
        }
        RowLayout {
            visible: !!card.run
            spacing: Theme.space(3)
            Meta {
                visible: card.run?.feasible === true || card.run?.feasible === false
                color: card.run?.feasible ? Theme.mint : Theme.coral
                text: card.run?.feasible ? qsTr("Feasible") : qsTr("Breaks hard rules")
            }
            Meta { font.family: card.app.monoFamily; color: Theme.text; text: card.run?.score ?? "" }
        }
        Meta { visible: card.costing.length > 0; text: qsTr("What costs score") }
        Repeater {
            model: card.costing
            delegate: RowLayout {
                id: cost
                required property var modelData
                Layout.fillWidth: true
                Caption { Layout.fillWidth: true; text: cost.modelData.name }
                Meta { font.family: card.app.monoFamily; text: cost.modelData.score }
            }
        }
        RowLayout {
            visible: !!card.run
            spacing: Theme.space(2)
            StudioButton {
                kind: "quiet"
                text: qsTr("Open run")
                onClicked: card.open(card.run.model, card.run.id)
            }
            StudioButton {
                kind: "quiet"
                text: qsTr("Open beside the chat")
                onClicked: card.openBeside(card.run.model, card.run.id)
            }
        }
    }
}
