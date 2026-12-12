import QtQuick
import QtQuick.Controls
import ai.solverforge.studio

// A rail destination. The selected one carries a mint edge and a raised fill.
AbstractButton {
    id: control

    property bool selected: false
    property int indent: 0
    property string detail: ""

    implicitHeight: 32
    implicitWidth: 200
    Accessible.name: text
    Accessible.role: Accessible.Button
    focusPolicy: Qt.StrongFocus
    hoverEnabled: true

    background: Rectangle {
        color: control.selected ? Theme.raised : control.hovered ? Theme.hover : "transparent"
        radius: Theme.radius

        Rectangle {
            anchors.left: parent.left
            anchors.verticalCenter: parent.verticalCenter
            color: Theme.mint
            height: 16
            visible: control.selected
            width: 2
        }

        Rectangle {
            anchors.fill: parent
            border.color: Theme.mint
            border.width: 1
            color: "transparent"
            radius: Theme.radius
            visible: control.visualFocus
        }
    }

    contentItem: Row {
        leftPadding: Theme.space(3) + control.indent
        rightPadding: Theme.space(3)
        spacing: Theme.space(2)

        Text {
            anchors.verticalCenter: parent.verticalCenter
            color: control.selected ? Theme.text : Theme.muted
            elide: Text.ElideRight
            font.pixelSize: Theme.sizeUi
            font.weight: control.selected ? Font.DemiBold : Font.Normal
            text: control.text
            width: control.width - Theme.space(6) - control.indent - detailText.width
        }

        Text {
            id: detailText

            anchors.verticalCenter: parent.verticalCenter
            color: Theme.faint
            font.pixelSize: Theme.sizeMeta
            text: control.detail
        }
    }
}
