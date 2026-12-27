import QtQuick
import QtQuick.Controls
import QtQuick.Controls.impl
import ai.solverforge.studio

// A toolbar action: an icon, its name and key on hover and to screen readers.
AbstractButton {
    id: control
    required property string glyph
    property string sequence: ""
    property color ink: Theme.muted

    implicitWidth: Theme.control
    implicitHeight: Theme.control
    focusPolicy: Qt.TabFocus
    hoverEnabled: true
    opacity: enabled ? 1 : 0.35
    Accessible.role: Accessible.Button
    Accessible.name: text
    ToolTip.visible: hovered || visualFocus
    ToolTip.delay: 500
    ToolTip.text: sequence ? text + "   " + Theme.keyText(sequence) : text
    background: Rectangle {
        radius: Theme.radius
        color: control.down || control.hovered ? Theme.hover : "transparent"
        border.color: control.visualFocus ? Theme.mint : "transparent"
        Behavior on color { ColorAnimation { duration: Theme.motion; easing.type: Easing.OutCubic } }
    }
    contentItem: IconImage {
        sourceSize: Qt.size(16, 16)
        source: "../assets/icons/" + control.glyph + ".svg"
        color: control.hovered && control.enabled ? Theme.text : control.ink
    }
}
