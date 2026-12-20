pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import ai.solverforge.studio

// One authority's answer (HiGHS, the judge, SolverForge). Shape and word carry
// the verdict with the colour: square fail, ring pass, triangle unknown.
Rectangle {
    id: witness

    /// "pass", "fail" or anything else for unknown.
    property string verdict: ""
    property string authority: ""
    property string detail: ""

    readonly property color tone: verdict === "pass" ? Theme.mint : verdict === "fail" ? Theme.coral : Theme.amber
    readonly property string word: verdict === "pass" ? qsTr("Pass") : verdict === "fail" ? qsTr("Fail") : qsTr("Unknown")

    color: Theme.surface
    implicitHeight: column.implicitHeight + Theme.space(6)
    implicitWidth: 280
    Accessible.role: Accessible.StaticText
    Accessible.name: authority + ": " + word + (detail ? ", " + detail : "")

    Rectangle { width: 2; height: parent.height; color: witness.tone }

    ColumnLayout {
        id: column
        anchors.left: parent.left
        anchors.leftMargin: Theme.space(5)
        anchors.right: parent.right
        anchors.rightMargin: Theme.space(4)
        anchors.verticalCenter: parent.verticalCenter
        spacing: Theme.space(2)

        RowLayout {
            spacing: Theme.space(2)
            Item {
                Layout.preferredWidth: 10
                Layout.preferredHeight: 10
                Rectangle {
                    visible: witness.verdict === "pass" || witness.verdict === "fail"
                    anchors.fill: parent
                    radius: witness.verdict === "pass" ? 5 : 0
                    color: witness.verdict === "fail" ? witness.tone : "transparent"
                    border.color: witness.tone
                    border.width: 2
                }
                Text {
                    visible: witness.verdict !== "pass" && witness.verdict !== "fail"
                    anchors.centerIn: parent
                    color: witness.tone
                    font.pixelSize: Theme.sizeMeta
                    text: "▲"
                }
            }
            Text {
                color: witness.tone
                font.pixelSize: Theme.sizeUi
                font.weight: Font.DemiBold
                text: witness.word
            }
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: Theme.space(3)
            Text {
                Layout.fillWidth: true
                color: Theme.text
                elide: Text.ElideRight
                font.pixelSize: Theme.sizeUi
                text: witness.authority
                textFormat: Text.PlainText
            }
            Text {
                visible: text.length > 0
                color: Theme.muted
                font.family: "JetBrains Mono"
                font.pixelSize: Theme.sizeUi
                text: witness.detail
                textFormat: Text.PlainText
            }
        }
    }
}
