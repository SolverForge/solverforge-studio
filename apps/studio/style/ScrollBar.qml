import QtQuick
import QtQuick.Templates as T
import ai.solverforge.studio

// Present only while it is useful: thin at rest, wider under the pointer,
// gone when the content stops moving.
T.ScrollBar {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitContentHeight + topPadding + bottomPadding)

    padding: 2
    minimumSize: orientation === Qt.Horizontal ? height / width : width / height
    visible: control.policy !== T.ScrollBar.AlwaysOff && control.size < 1.0
    hoverEnabled: true

    contentItem: Rectangle {
        implicitWidth: control.interactive ? 6 : 2
        implicitHeight: control.interactive ? 6 : 2
        radius: 3
        color: control.pressed ? Theme.muted : control.hovered ? Theme.faint : Theme.edge
        opacity: 0
        states: State {
            name: "active"
            when: control.policy === T.ScrollBar.AlwaysOn || (control.active && control.size < 1.0)
            PropertyChanges { control.contentItem.opacity: 1 }
        }
        transitions: Transition {
            from: "active"
            SequentialAnimation {
                PauseAnimation { duration: 600 }
                NumberAnimation { target: control.contentItem; property: "opacity"; to: 0; duration: Theme.motion }
            }
        }
    }
}
