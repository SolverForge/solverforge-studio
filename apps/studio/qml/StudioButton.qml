import QtQuick
import QtQuick.Controls
import ai.solverforge.studio

// Primary carries the accent; secondary is outlined; quiet is text only.
AbstractButton {
    id: control

    property string kind: "secondary"

    implicitHeight: Theme.control
    implicitWidth: label.implicitWidth + Theme.space(8)
    Accessible.name: text
    Accessible.role: Accessible.Button
    focusPolicy: Qt.StrongFocus
    hoverEnabled: true
    opacity: enabled ? 1 : 0.45

    background: Rectangle {
        border.color: control.visualFocus ? Theme.mint
                      : control.kind === "secondary" ? Theme.separator : "transparent"
        border.width: 1
        color: control.kind === "primary"
               ? (control.down ? Qt.darker(Theme.mint, 1.15) : control.hovered ? Qt.lighter(Theme.mint, 1.08) : Theme.mint)
               : (control.down || control.hovered ? Theme.hover : control.kind === "secondary" ? Theme.surface : "transparent")
        radius: Theme.radius
        Behavior on color { ColorAnimation { duration: Theme.motion; easing.type: Easing.OutCubic } }
    }

    contentItem: Text {
        id: label

        color: control.kind === "primary" ? Theme.mintInk : Theme.text
        font.pixelSize: Theme.sizeUi
        font.weight: Font.Medium
        horizontalAlignment: Text.AlignHCenter
        text: control.text
        verticalAlignment: Text.AlignVCenter
    }
}
