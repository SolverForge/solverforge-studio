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
    /// The key sequence that reaches this destination, drawn as caps while
    /// the item is under the pointer or focused.
    property string shortcut: ""
    /// A file name in assets/icons, without the extension.
    property string iconName: ""
    /// When set, the digest's sigil stands in for the icon (the open project).
    property string digest: ""

    implicitHeight: 32
    implicitWidth: collapsed ? 32 : 200
    Accessible.name: text
    Accessible.role: Accessible.Button
    focusPolicy: Qt.StrongFocus
    hoverEnabled: true

    ToolTip.delay: 400
    ToolTip.text: [text, detail, Theme.keyText(shortcut)].filter(Boolean).join("   ")
    ToolTip.visible: collapsed && hovered

    background: Rectangle {
        color: control.selected ? Theme.raised : control.hovered ? Theme.hover : "transparent"
        Behavior on color { ColorAnimation { duration: Theme.motion; easing.type: Easing.OutCubic } }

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
            color: control.iconName === "pi" || control.iconName === "hermes" ? "transparent"
                   : control.selected ? Theme.mint : control.hovered ? Theme.text : Theme.muted
            source: control.iconName === "" ? "" : "../assets/icons/" + control.iconName + ".svg"
            sourceSize: Qt.size(18, 18)
            visible: control.iconName !== "" && control.digest === ""
            width: 18
        }

        Sigil {
            anchors.centerIn: glyph
            digest: control.digest
            ink: control.selected ? Theme.mint : control.hovered ? Theme.text : Theme.muted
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
            width: parent.width - x - Theme.space(3) - Math.max(detailText.width, keycap.visible ? keycap.width + Theme.space(2) : 0)
        }
        Keycap {
            id: keycap
            anchors.right: parent.right
            anchors.rightMargin: Theme.space(2)
            anchors.verticalCenter: parent.verticalCenter
            sequence: control.shortcut
            visible: !control.collapsed && control.detail === "" && sequence !== "" && (control.hovered || control.visualFocus)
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
