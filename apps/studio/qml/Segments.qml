pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import ai.solverforge.studio

// One choice among sibling modes: a single hairline body divided into
// segments; the current one is raised with a mint edge beneath it.
Rectangle {
    id: segments

    /// [{ key, label, enabled?: bool, visible?: bool }]
    property var options: []
    property string current: ""
    signal picked(string key)

    readonly property var shown: options.filter(o => o.visible !== false)

    implicitWidth: row.implicitWidth + 2
    implicitHeight: Theme.control
    radius: Theme.radius
    color: Theme.rail
    border.color: Theme.separator
    Accessible.role: Accessible.PageTabList

    Row {
        id: row
        x: 1
        y: 1
        height: parent.height - 2
        Repeater {
            model: segments.shown
            AbstractButton {
                id: segment
                required property var modelData
                required property int index
                readonly property bool chosen: segments.current === modelData.key
                height: row.height
                implicitWidth: label.implicitWidth + Theme.space(8)
                enabled: modelData.enabled !== false
                hoverEnabled: true
                focusPolicy: Qt.StrongFocus
                opacity: enabled ? 1 : 0.45
                Accessible.role: Accessible.PageTab
                Accessible.name: modelData.label
                Accessible.selected: chosen
                onClicked: segments.picked(modelData.key)
                background: Rectangle {
                    radius: Theme.radius - 1
                    color: segment.chosen ? Theme.raised : segment.hovered ? Theme.hover : "transparent"
                    border.color: segment.visualFocus ? Theme.mint : "transparent"
                    Behavior on color { ColorAnimation { duration: Theme.motion; easing.type: Easing.OutCubic } }
                    Rectangle {
                        anchors.bottom: parent.bottom
                        anchors.horizontalCenter: parent.horizontalCenter
                        width: parent.width - Theme.space(4)
                        height: 2
                        color: Theme.mint
                        visible: segment.chosen
                    }
                    // Hairline between unchosen neighbours.
                    Rectangle {
                        x: -1
                        anchors.verticalCenter: parent.verticalCenter
                        width: 1
                        height: parent.height - 12
                        color: Theme.separator
                        visible: segment.index > 0 && !segment.chosen && segments.shown[segment.index - 1]?.key !== segments.current
                    }
                }
                contentItem: Text {
                    id: label
                    text: segment.modelData.label
                    color: segment.chosen ? Theme.text : segment.hovered ? Theme.text : Theme.muted
                    font.pixelSize: Theme.sizeUi
                    font.weight: Font.Medium
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                    textFormat: Text.PlainText
                }
            }
        }
    }
}
