import QtQuick
import ai.solverforge.studio

// The body every editable control shares: a recessed well in the rail's
// graphite, a separator edge that lightens under the pointer and turns mint
// with focus. No glow, no second ring: one pixel says it all.
Rectangle {
    property bool hovered: false
    property bool focused: false
    property bool invalid: false

    implicitHeight: Theme.control
    implicitWidth: 200
    radius: Theme.radius
    color: Theme.rail
    border.width: 1
    border.color: invalid ? Theme.coral : focused ? Theme.mint : hovered ? Theme.edge : Theme.separator
    Behavior on border.color { ColorAnimation { duration: Theme.motion; easing.type: Easing.OutCubic } }
}
