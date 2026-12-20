import QtQuick
import QtQuick.Templates as T
import ai.solverforge.studio

T.ScrollBar {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitContentHeight + topPadding + bottomPadding)

    padding: 2
    minimumSize: orientation === Qt.Horizontal ? Math.min(1, 28 / Math.max(1, width)) : Math.min(1, 28 / Math.max(1, height))
    visible: control.policy !== T.ScrollBar.AlwaysOff && control.size < 1.0
    hoverEnabled: true

    contentItem: Rectangle {
        implicitWidth: control.interactive ? 9 : 2
        implicitHeight: control.interactive ? 9 : 2
        radius: 3
        color: control.pressed ? Theme.mint : control.hovered || control.active ? Theme.muted : Theme.faint
        opacity: control.hovered || control.active ? 1 : 0.72
    }
}
