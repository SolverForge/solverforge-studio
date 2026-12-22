pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Controls.impl
import QtQuick.Layouts
import ai.solverforge.studio

ColumnLayout {
    id: header
    default property alias controls: row.data
    /// The main window keeps the trail; a detached window has none.
    readonly property var shell: Window.window
    readonly property bool traveled: shell?.canGoBack ?? false
    spacing: 0
    Layout.fillWidth: true
    Layout.minimumWidth: 0
    children: [
        RowLayout {
            id: row
            Layout.fillWidth: true
            Layout.preferredHeight: Theme.headerHeight
            Layout.leftMargin: Theme.space(6)
            Layout.rightMargin: Theme.space(6)
            spacing: Theme.space(2)
            AbstractButton {
                id: backButton
                visible: header.shell?.canGoBack !== undefined
                enabled: header.traveled
                opacity: enabled ? 1 : 0.3
                Layout.leftMargin: -Theme.space(2)
                Layout.preferredWidth: 28
                Layout.preferredHeight: 28
                focusPolicy: Qt.TabFocus
                hoverEnabled: true
                Accessible.name: qsTr("Back")
                ToolTip.visible: hovered
                ToolTip.delay: 600
                ToolTip.text: qsTr("Back  %1").arg(header.shell?.keyLabel?.("nav.back") ?? "")
                onClicked: header.shell.back()
                background: Rectangle { radius: Theme.radius; color: backButton.hovered ? Theme.hover : "transparent"; border.color: backButton.visualFocus ? Theme.mint : "transparent" }
                contentItem: IconImage { rotation: -90; sourceSize: Qt.size(16, 16); source: "../assets/icons/chevron-up.svg"; color: Theme.muted }
            }
        },
        Rule {}
    ]
}
