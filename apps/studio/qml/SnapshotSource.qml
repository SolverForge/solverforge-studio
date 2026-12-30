pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

ColumnLayout {
    id: pane
    required property bool busy
    required property var decisions
    property var page: null
    property string digest: ""
    signal request(int line, int part)
    signal locate(int row)
    readonly property var links: {
        const map = new Map()
        for (const d of decisions) map.set(d.line, d)
        return map
    }
    function show(result: var) {
        digest = result.source_page.digest
        page = result.source_page
        jump.text = String(page.target)
        lines.currentIndex = page.target - page.first
        Qt.callLater(pane.revealLine)
    }
    function revealLine() {
        if (!page) return
        lines.forceLayout()
        if (lines.currentIndex === 0) lines.positionViewAtBeginning()
        else lines.positionViewAtIndex(lines.currentIndex, ListView.Center)
    }
    RowLayout {
        enabled: !pane.busy && !!pane.page
        Caption { text: qsTr("Line") }
        TextField {
            id: jump
            Layout.preferredWidth: 86
            Accessible.name: qsTr("Go to source line")
            validator: IntValidator { bottom: 1; top: pane.page?.total ?? 1; locale: "C" }
            onAccepted: pane.request(Number(text), 0)
        }
        Caption { Layout.fillWidth: true; text: qsTr("of %1").arg(pane.page?.total ?? 0) }
        StudioButton {
            text: qsTr("Previous")
            kind: "quiet"
            enabled: pane.page?.first > 1
            onClicked: pane.request(pane.page.first - 1, 0)
        }
        StudioButton {
            text: qsTr("Next")
            kind: "quiet"
            enabled: !!pane.page && pane.page.first + pane.page.lines.length <= pane.page.total
            onClicked: pane.request(pane.page.first + pane.page.lines.length, 0)
        }
    }
    Caption { Layout.fillWidth: true; wrapMode: Text.WrapAnywhere; text: pane.page?.name ?? "" }
    Meta { Layout.fillWidth: true; wrapMode: Text.WrapAnywhere; text: "SHA-256  " + pane.digest }
    ListView {
        id: lines
        Layout.fillWidth: true
        Layout.fillHeight: true
        clip: true
        activeFocusOnTab: true
        keyNavigationEnabled: true
        model: pane.page?.lines ?? []
        ScrollBar.vertical: ScrollBar {}
        delegate: Rectangle {
            id: entry
            required property int index
            required property var modelData
            readonly property int number: (pane.page?.first ?? 1) + index
            readonly property int part: number === pane.page?.target ? pane.page.part : 0
            readonly property var decision: pane.links.get(number)
            width: lines.width - Theme.space(4)
            height: body.implicitHeight + 4
            color: ListView.isCurrentItem ? Theme.raised : Theme.canvas
            RowLayout {
                id: body
                width: parent.width
                Caption {
                    Layout.preferredWidth: 66
                    Layout.alignment: Qt.AlignTop
                    horizontalAlignment: Text.AlignRight
                    font.family: "JetBrains Mono"
                    color: entry.ListView.isCurrentItem ? Theme.mint : Theme.muted
                    text: String(entry.number)
                }
                TextEdit {
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignTop
                    readOnly: true
                    selectByMouse: true
                    textFormat: TextEdit.PlainText
                    wrapMode: TextEdit.WrapAnywhere
                    font.family: "JetBrains Mono"
                    font.pixelSize: Theme.sizeUi
                    color: Theme.text
                    text: entry.modelData.text
                    Accessible.name: qsTr("Source line %1").arg(entry.number)
                    onActiveFocusChanged: if (activeFocus) lines.currentIndex = entry.index
                    Keys.forwardTo: [lineMenu]
                    TextActions { id: lineMenu; editor: parent as TextEdit }
                }
                StudioButton {
                    visible: !!entry.decision
                    kind: "quiet"
                    text: entry.decision?.id ?? ""
                    onClicked: pane.locate(entry.decision.row)
                }
                StudioButton {
                    visible: entry.part > 0
                    enabled: !pane.busy
                    text: qsTr("Earlier")
                    onClicked: pane.request(entry.number, entry.part - 1)
                }
                StudioButton {
                    visible: entry.modelData.truncated
                    enabled: !pane.busy
                    text: qsTr("More")
                    onClicked: pane.request(entry.number, entry.part + 1)
                }
            }
        }
    }
}
