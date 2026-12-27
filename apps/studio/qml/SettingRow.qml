import QtQuick
import QtQuick.Layouts
import ai.solverforge.studio

// One setting: its name and what it does on the left, its control on the
// right, and where its value comes from, with a reset once the user set it.
Item {
    id: row

    property string title: ""
    property string detail: ""
    /// "user", "default", another origin to name, or empty to say nothing.
    property string source: ""
    /// Why the last change was refused.
    property string problem: ""
    default property alias control: slot.data

    signal reset

    Layout.fillWidth: true
    implicitHeight: Math.max(about.implicitHeight, slot.implicitHeight) + Theme.space(6)
    // A setting the user changed carries the rail's mark for "this one".
    Rectangle {
        x: -Theme.space(3)
        y: about.y + 2
        width: 2
        height: 16
        color: Theme.mint
        visible: row.source === "user"
    }

    ColumnLayout {
        id: about

        anchors.left: parent.left
        anchors.right: slot.left
        anchors.rightMargin: Theme.space(6)
        anchors.verticalCenter: parent.verticalCenter
        spacing: Theme.space(1)

        Text {
            Layout.fillWidth: true
            color: Theme.text
            font.pixelSize: Theme.sizeUi
            font.weight: Font.Medium
            text: row.title
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
        }

        Text {
            Layout.fillWidth: true
            color: Theme.muted
            font.pixelSize: Theme.sizeMeta
            lineHeight: 1.25
            text: row.detail
            textFormat: Text.PlainText
            visible: text !== ""
            wrapMode: Text.WordWrap
        }

        Text {
            Layout.fillWidth: true
            color: Theme.coral
            font.pixelSize: Theme.sizeMeta
            text: row.problem
            textFormat: Text.PlainText
            visible: text !== ""
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.AlertMessage
            Accessible.name: text
        }

        RowLayout {
            spacing: Theme.space(2)
            // A default says nothing; only a changed or inherited value is named.
            visible: row.source !== "" && row.source !== "default"

            Text {
                color: row.source === "user" ? Theme.mint : Theme.faint
                font.pixelSize: Theme.sizeMeta
                text: row.source === "user" ? qsTr("Changed") : row.source
                textFormat: Text.PlainText
            }

            Text {
                Accessible.name: qsTr("Reset %1").arg(row.title)
                Accessible.role: Accessible.Button
                color: resetArea.containsMouse ? Theme.text : Theme.muted
                font.pixelSize: Theme.sizeMeta
                font.underline: resetArea.containsMouse
                text: qsTr("Reset")
                visible: row.source === "user"

                MouseArea {
                    id: resetArea

                    anchors.fill: parent
                    cursorShape: Qt.PointingHandCursor
                    hoverEnabled: true
                    onClicked: row.reset()
                }
            }
        }
    }

    RowLayout {
        id: slot

        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        spacing: Theme.space(2)
    }

    Rectangle {
        anchors.bottom: parent.bottom
        color: Theme.separator
        height: 1
        width: parent.width
    }
}
