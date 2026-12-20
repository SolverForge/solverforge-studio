import QtQuick
import QtQuick.Controls
import ai.solverforge.studio

// An on/off setting: a mint track when on, graphite when off.
Switch {
    id: control

    Accessible.role: Accessible.CheckBox
    focusPolicy: Qt.StrongFocus
    implicitHeight: 24
    implicitWidth: 40
    padding: 0

    indicator: Rectangle {
        border.color: control.visualFocus || control.checked ? Theme.mint : Theme.faint
        border.width: 1
        color: control.checked ? Theme.mint : Theme.raised
        height: 20
        radius: Theme.radius
        width: 36
        x: control.leftPadding
        y: (control.height - height) / 2

        Rectangle {
            color: control.checked ? Theme.mintInk : Theme.muted
            height: 14
            radius: Theme.radius
            width: 14
            x: control.checked ? parent.width - width - 3 : 3
            y: 3

            Behavior on x {
                NumberAnimation { duration: Theme.motion; easing.type: Easing.OutCubic }
            }
        }
    }

    contentItem: Item {}
}
