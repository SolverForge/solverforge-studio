pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Templates as T
import ai.solverforge.studio

// A divider is a hairline; it shows it can move only when the pointer finds it.
T.SplitView {
    id: control
    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitContentHeight + topPadding + bottomPadding)

    handle: Item {
        id: grip
        readonly property bool pressed: T.SplitHandle.pressed
        readonly property bool hot: T.SplitHandle.hovered || pressed
        implicitWidth: control.orientation === Qt.Horizontal ? 7 : control.width
        implicitHeight: control.orientation === Qt.Horizontal ? control.height : 7
        Rectangle {
            anchors.centerIn: parent
            width: control.orientation === Qt.Horizontal ? (grip.hot ? 2 : 1) : parent.width
            height: control.orientation === Qt.Horizontal ? parent.height : (grip.hot ? 2 : 1)
            color: grip.pressed ? Theme.mint : grip.hot ? Theme.faint : Theme.separator
        }
    }
}
