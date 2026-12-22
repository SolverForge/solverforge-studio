pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import ai.solverforge.studio

RowLayout {
    id: call
    required property string phase
    required property string label
    readonly property bool running: phase === "running"
    readonly property bool failed: phase === "failed"
    readonly property color ink: failed ? Theme.coral : running ? Theme.mint : Theme.faint
    spacing: Theme.space(2)
    height: Theme.sizeUi + Theme.space(3)
    Accessible.role: Accessible.StaticText
    Accessible.name: label + " · " + stateLabel.text
    opacity: 0
    Component.onCompleted: opacity = 1
    Behavior on opacity { NumberAnimation { duration: Theme.motion; easing.type: Easing.OutCubic } }
    Rectangle {
        Layout.preferredWidth: 8
        Layout.preferredHeight: 8
        radius: 4
        color: call.ink
        Behavior on color { ColorAnimation { duration: Theme.motion; easing.type: Easing.OutCubic } }
        SequentialAnimation on opacity {
            running: call.visible && call.running && Theme.motion > 0
            loops: Animation.Infinite
            onRunningChanged: if (!running) dot.opacity = 1
            NumberAnimation { to: 0.35; duration: 5 * Theme.motion; easing.type: Easing.InOutSine }
            NumberAnimation { to: 1; duration: 5 * Theme.motion; easing.type: Easing.InOutSine }
        }
        id: dot
    }
    Text {
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        color: call.running ? Theme.text : call.failed ? Theme.coral : Theme.muted
        Behavior on color { ColorAnimation { duration: Theme.motion; easing.type: Easing.OutCubic } }
        font.pixelSize: Theme.sizeUi
        textFormat: Text.PlainText
        text: call.label.replace(/\s+/g, " ")
        elide: Text.ElideRight
    }
    Text {
        id: stateLabel
        color: call.ink
        font.pixelSize: Theme.sizeMeta
        text: call.running ? qsTr("Running") : call.failed ? qsTr("Failed") : qsTr("Done")
    }
}
