import QtQuick
import QtQuick.Templates as T
import ai.solverforge.studio

T.Menu {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            contentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             contentHeight + topPadding + bottomPadding)

    margins: 0
    padding: 4
    overlap: 1

    delegate: MenuItem {}

    contentItem: ListView {
        implicitHeight: contentHeight
        model: control.contentModel
        interactive: Window.window ? contentHeight + control.topPadding + control.bottomPadding > control.height : false
        clip: true
        currentIndex: control.currentIndex
        T.ScrollIndicator.vertical: ScrollIndicator {}
    }

    // It opens from the point it belongs to; Reduce motion shows it at once.
    enter: Transition {
        NumberAnimation { property: "opacity"; from: 0; to: 1; duration: Theme.motion; easing.type: Easing.OutCubic }
        NumberAnimation { property: "scale"; from: 0.97; to: 1; duration: Theme.motion; easing.type: Easing.OutCubic }
    }
    transformOrigin: Item.TopLeft

    background: Rectangle {
        implicitWidth: 200
        implicitHeight: Theme.control
        color: Theme.raised
        border.color: Theme.separator
        radius: Theme.radius
        Repeater {
            model: 7
            delegate: Rectangle {
                required property int index
                z: -1
                x: -index * 2
                y: 5 - index * 2
                width: (parent?.width ?? 0) + index * 4
                height: (parent?.height ?? 0) + index * 4
                radius: Theme.radius + index * 2
                color: Qt.rgba(0, 0, 0, 0.09 - index * 0.012)
            }
        }
    }
}
