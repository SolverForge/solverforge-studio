pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import ai.solverforge.studio

// One live conversation surface. Geometry changes never reparent its content.
Rectangle {
    id: hud
    required property string mode
    required property string title
    required property string status
    signal changeMode(string next)
    default property alias body: layout.data
    property real panelLeft: -1
    property real panelTop: -1
    property real requestedWidth: 520
    property real requestedHeight: 610
    readonly property bool floating: mode === "hud"
    readonly property real gap: floating ? 12 : 0
    visible: mode === "full" || floating
    clip: true
    width: floating ? Math.min(parent.width - 24, requestedWidth) : parent.width
    height: floating ? Math.min(parent.height - 24, requestedHeight) : parent.height
    x: floating ? Math.min(parent.width - width - gap, panelLeft < 0 ? parent.width : panelLeft) : 0
    y: floating ? Math.min(parent.height - height - gap, panelTop < 0 ? parent.height : panelTop) : 0
    color: floating ? Theme.surface : Theme.canvas
    border.color: floating ? Theme.separator : "transparent"
    radius: floating ? Theme.radius : 0

    // Keep pointer events inside the panel from reaching workspace controls.
    MouseArea { anchors.fill: parent; acceptedButtons: Qt.AllButtons; onWheel: wheel => wheel.accepted = true }
    ColumnLayout {
        id: layout
        anchors.fill: parent
        anchors.margins: hud.floating ? 1 : 0
        spacing: 0
        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 14
            Layout.rightMargin: 8
            Layout.preferredHeight: 48
            Layout.maximumHeight: 48
            spacing: 4
            Item {
                Layout.fillWidth: true
                Layout.fillHeight: true
                Column {
                    anchors.verticalCenter: parent.verticalCenter
                    width: parent.width
                    Caption { width: parent.width; text: hud.title; color: Theme.text; font.weight: Font.DemiBold }
                    Meta { width: parent.width; text: hud.status }
                }
                MouseArea {
                    anchors.fill: parent
                    enabled: hud.floating
                    cursorShape: pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor
                    property point grip
                    onPressed: mouse => grip = Qt.point(mouse.x, mouse.y)
                    onPositionChanged: mouse => {
                        if (!pressed) return
                        const pt = mapToItem(hud.parent, mouse.x, mouse.y)
                        hud.panelLeft = Math.max(hud.gap, Math.min(pt.x - grip.x, hud.parent.width - hud.width - hud.gap))
                        hud.panelTop = Math.max(hud.gap, Math.min(pt.y - grip.y, hud.parent.height - hud.height - hud.gap))
                    }
                }
            }
            StudioButton {
                kind: "quiet"
                text: hud.floating ? qsTr("Full chat") : qsTr("HUD")
                onClicked: hud.changeMode(hud.floating ? "full" : "hud")
            }
            StudioButton { kind: "quiet"; text: qsTr("Minimize"); onClicked: hud.changeMode("pill") }
        }
    }
    MouseArea {
        visible: hud.floating
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        width: 22
        height: 22
        cursorShape: Qt.SizeFDiagCursor
        property point offset
        onPressed: mouse => {
            hud.panelLeft = hud.x
            hud.panelTop = hud.y
            offset = Qt.point(width - mouse.x, height - mouse.y)
        }
        onPositionChanged: mouse => {
            if (!pressed) return
            const pt = mapToItem(hud, mouse.x, mouse.y)
            hud.requestedWidth = Math.max(420, Math.min(pt.x + offset.x, hud.parent.width - hud.panelLeft - hud.gap))
            hud.requestedHeight = Math.max(380, Math.min(pt.y + offset.y, hud.parent.height - hud.panelTop - hud.gap))
        }
        Repeater {
            model: 3
            Rectangle {
                required property int index
                width: 3
                height: 3
                radius: 1.5
                x: 6 + index * 5
                y: 16 - index * 5
                color: Theme.muted
            }
        }
    }
}
