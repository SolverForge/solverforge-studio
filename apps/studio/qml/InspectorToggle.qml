pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Controls.impl
import ai.solverforge.studio

AbstractButton {
    id: toggle
    property string subject: qsTr("Inspector")
    property InspectorSplit split: null
    readonly property bool collapsed: split?.compact ? !split.inspecting : Theme.desktop?.inspectorCollapsed ?? false
    text: collapsed ? qsTr("Show %1").arg(subject) : qsTr("Hide %1").arg(subject)
    Accessible.name: text
    ToolTip.visible: hovered || visualFocus
    ToolTip.text: text
    hoverEnabled: true
    implicitWidth: Theme.control
    implicitHeight: Theme.control
    onClicked: {
        if (split?.compact) split.inspecting = !split.inspecting
        else Theme.desktop.collapseInspector(!collapsed)
    }
    background: Rectangle {
        radius: Theme.radius
        color: toggle.hovered ? Theme.hover : "transparent"
        border.color: toggle.visualFocus ? Theme.mint : "transparent"
    }
    contentItem: Item {
        IconImage {
            anchors.centerIn: parent
            source: toggle.collapsed ? "../assets/icons/panel-left-open.svg" : "../assets/icons/panel-left-close.svg"
            sourceSize: Qt.size(18, 18)
            mirror: true
            color: toggle.collapsed ? Theme.muted : Theme.mint
        }
    }
}
