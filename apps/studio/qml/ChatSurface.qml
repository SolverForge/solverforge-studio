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
    property bool running: false
    property bool reduced: false
    property bool compact: false
    property real centerX: parent.width / 2
    signal changeMode(string next)
    default property alias body: layout.data
    property real panelLeft: -1
    property real panelTop: -1
    property real requestedWidth: 720
    property real requestedHeight: -1
    readonly property bool floating: mode === "hud"
    readonly property real gap: floating ? 12 : 0
    readonly property bool beside: mode === "beside"
    visible: mode === "full" || floating || beside
    clip: true
    width: beside ? 520 : floating ? Math.min(parent.width - 24, requestedWidth) : parent.width
    height: floating ? Math.min(parent.height - 24, requestedHeight > 0 ? Math.max(compact ? 184 : 340, requestedHeight) : compact ? 184 : 410) : parent.height
    readonly property real bottomLimit: parent.height - height - gap
    x: beside ? parent.width - width : floating ? Math.min(parent.width - width - gap, panelLeft < 0 ? Math.max(gap, Math.round(centerX - width / 2)) : panelLeft) : 0
    y: floating ? (panelTop < 0 ? bottomLimit : Math.min(bottomLimit, panelTop)) : 0
    color: floating ? "#fa171c23" : Theme.canvas
    border.color: beside ? Theme.separator : floating ? Qt.rgba(Theme.mint.r, Theme.mint.g, Theme.mint.b, 0.36) : "transparent"
    radius: floating ? Theme.radius : 0

    RunningBorder { running: hud.floating && hud.running; reduced: hud.reduced }
    // Keep pointer events inside the panel from reaching workspace controls.
    MouseArea { anchors.fill: parent; acceptedButtons: Qt.AllButtons; onWheel: wheel => wheel.accepted = true }
    ColumnLayout {
        id: layout
        anchors.fill: parent
        anchors.margins: hud.floating ? 1 : 0
        spacing: 0
        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: hud.floating ? 14 : Theme.space(6)
            Layout.rightMargin: hud.floating ? 8 : Theme.space(6)
            Layout.preferredHeight: hud.floating ? 48 : Theme.headerHeight
            Layout.maximumHeight: Layout.preferredHeight
            spacing: 4
            Image {
                source: "../assets/brand/symbol-dark.svg"
                sourceSize: Qt.size(48, 48)
                Layout.preferredWidth: 24
                Layout.preferredHeight: 24
                Layout.rightMargin: 8
                fillMode: Image.PreserveAspectFit
            }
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
                        hud.panelTop = Math.max(hud.gap, Math.min(pt.y - grip.y, hud.bottomLimit))
                    }
                }
            }
            NavItem {
                collapsed: true
                iconName: hud.floating ? "maximize-2" : "panels-top-left"
                text: hud.floating ? qsTr("Full chat") : qsTr("HUD")
                onClicked: hud.changeMode(hud.floating ? "full" : "hud")
            }
            NavItem { collapsed: true; iconName: "minus"; text: qsTr("Minimize"); onClicked: hud.changeMode("pill") }
        }
        Rule { visible: !hud.floating }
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
            hud.requestedHeight = Math.max(hud.compact ? 184 : 340, Math.min(pt.y + offset.y, hud.parent.height - hud.panelTop - hud.gap))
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
