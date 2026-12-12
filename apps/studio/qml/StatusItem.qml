import QtQuick
import ai.solverforge.studio

// Status is a word plus a shape, never colour alone (PLAN §8).
Row {
    id: item

    property string label: ""
    property string value: ""
    property color tone: Theme.faint
    property bool filled: false

    Accessible.name: label + " " + value
    Accessible.role: Accessible.StaticText
    spacing: Theme.space(2)

    Rectangle {
        anchors.verticalCenter: parent.verticalCenter
        border.color: item.tone
        border.width: 1
        color: item.filled ? item.tone : "transparent"
        height: 7
        radius: 3.5
        width: 7
    }

    Text {
        anchors.verticalCenter: parent.verticalCenter
        color: Theme.muted
        font.pixelSize: Theme.sizeMeta
        text: item.label + (item.value === "" ? "" : "  " + item.value)
    }
}
