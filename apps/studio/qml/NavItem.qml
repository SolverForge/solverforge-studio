import QtQuick
import QtQuick.Controls
import QtQuick.Controls.impl
import ai.solverforge.studio

// A rail destination: an icon and its name, or the icon alone with the name
// as a tooltip when the rail is collapsed. The selected one carries a mint
// edge and a raised fill.
AbstractButton {
    id: control

    property bool selected: false
    property bool collapsed: false
    property int indent: 0
    property string detail: ""
    /// A file name in assets/icons, without the extension.
    property string iconName: ""

    implicitHeight: 32
    implicitWidth: collapsed ? 32 : 200
    Accessible.name: text
    Accessible.role: Accessible.Button
    focusPolicy: Qt.StrongFocus
    hoverEnabled: true

    ToolTip.delay: 400
    ToolTip.text: text
    ToolTip.visible: collapsed && hovered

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

    contentItem: Item {
        // Tinted on the CPU, so it draws under every scene-graph backend.
        IconImage {
            id: glyph

            anchors.verticalCenter: parent.verticalCenter
            x: control.collapsed ? (parent.width - width) / 2 : Theme.space(3) + control.indent
            height: 18
            color: control.selected ? Theme.mint : control.hovered ? Theme.text : Theme.muted
            source: control.iconName === "" ? "" : "../assets/icons/" + control.iconName + ".svg"
            sourceSize: Qt.size(18, 18)
            visible: control.iconName !== ""
            width: 18
        }

        Text {
            id: label

            anchors.verticalCenter: parent.verticalCenter
            x: control.iconName === "" ? Theme.space(3) + control.indent : glyph.x + glyph.width + Theme.space(3)
            color: control.selected ? Theme.text : Theme.muted
            elide: Text.ElideRight
            font.pixelSize: Theme.sizeUi
            font.weight: control.selected ? Font.DemiBold : Font.Normal
            text: control.text
            visible: !control.collapsed
            width: parent.width - x - Theme.space(3) - detailText.width
        }

        Text {
            id: detailText

            anchors.right: parent.right
            anchors.rightMargin: Theme.space(3)
            anchors.verticalCenter: parent.verticalCenter
            color: Theme.faint
            font.pixelSize: Theme.sizeMeta
            text: control.detail
            visible: !control.collapsed
        }
    }
}
