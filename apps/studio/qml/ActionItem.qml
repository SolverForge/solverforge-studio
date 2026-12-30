import QtQuick
import QtQuick.Controls
import QtQuick.Controls.impl
import QtQuick.Layouts
import ai.solverforge.studio

// One action of a menu: its icon, its name and the key that also does it. The
// current one carries the rail's mint edge; one that removes something is coral.
MenuItem {
    id: item

    required property var act
    /// Whether a rule parts it from the action above.
    property bool parted: false
    readonly property int gap: parted ? Theme.space(2) + 1 : 0
    readonly property color ink: !enabled ? Theme.faint : act.danger ? Theme.coral : highlighted ? Theme.text : Theme.muted

    text: act.text
    enabled: act.enabled !== false
    opacity: enabled ? 1 : 0.55
    leftPadding: Theme.space(3)
    rightPadding: Theme.space(3)
    topPadding: gap
    Accessible.name: act.checked ? qsTr("%1, on").arg(text) : text
    indicator: null

    contentItem: RowLayout {
        spacing: Theme.space(3)
        IconImage {
            Layout.preferredWidth: 16
            Layout.preferredHeight: 16
            sourceSize: Qt.size(16, 16)
            source: item.act.checked ? "../assets/icons/check.svg" : item.act.icon ? "../assets/icons/" + item.act.icon + ".svg" : ""
            color: item.act.danger ? item.ink : item.act.checked || (item.highlighted && item.enabled) ? Theme.mint : Theme.faint
        }
        Text {
            Layout.fillWidth: true
            Layout.maximumWidth: 420
            color: item.ink
            elide: Text.ElideRight
            font.pixelSize: Theme.sizeUi
            textFormat: Text.PlainText
            text: item.text
        }
        Keycap {
            Layout.leftMargin: Theme.space(4)
            visible: sequence !== ""
            sequence: item.act.sequence ?? ""
            ink: item.highlighted ? Theme.muted : Theme.faint
        }
    }
    background: Item {
        implicitWidth: 180
        implicitHeight: Theme.control + item.gap
        Rectangle { visible: item.parted; y: Theme.space(1); width: parent.width; height: 1; color: Theme.separator }
        Rectangle {
            y: item.gap
            width: parent.width
            height: parent.height - y
            radius: 3
            color: item.highlighted ? Theme.hover : "transparent"
            Behavior on color { ColorAnimation { duration: Theme.motion / 2; easing.type: Easing.OutCubic } }
            Rectangle {
                anchors.verticalCenter: parent.verticalCenter
                width: 2
                height: item.highlighted ? parent.height - Theme.space(3) : 0
                color: item.act.danger ? Theme.coral : Theme.mint
                Behavior on height { NumberAnimation { duration: Theme.motion; easing.type: Easing.OutCubic } }
            }
        }
    }
}
