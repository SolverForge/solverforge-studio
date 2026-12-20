import QtQuick
import QtQuick.Templates as T
import ai.solverforge.studio

// An instrument fader: a hairline track, the filled run in mint, and a
// narrow upright handle that reads as a cursor on a scale, not a knob.
T.Slider {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitHandleWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitHandleHeight + topPadding + bottomPadding)

    padding: 4
    hoverEnabled: true
    opacity: enabled ? 1 : 0.45

    handle: Rectangle {
        x: control.leftPadding + (control.horizontal ? control.visualPosition * (control.availableWidth - width) : (control.availableWidth - width) / 2)
        y: control.topPadding + (control.horizontal ? (control.availableHeight - height) / 2 : control.visualPosition * (control.availableHeight - height))
        implicitWidth: control.horizontal ? 6 : 16
        implicitHeight: control.horizontal ? 16 : 6
        radius: 2
        color: control.pressed ? Theme.mint : control.hovered || control.visualFocus ? Theme.text : Theme.muted
        border.width: control.visualFocus ? 1 : 0
        border.color: Theme.mint
    }

    background: Item {
        x: control.leftPadding + (control.horizontal ? 0 : (control.availableWidth - width) / 2)
        y: control.topPadding + (control.horizontal ? (control.availableHeight - height) / 2 : 0)
        implicitWidth: control.horizontal ? 160 : 16
        implicitHeight: control.horizontal ? 16 : 160
        width: control.horizontal ? control.availableWidth : 2
        height: control.horizontal ? 2 : control.availableHeight
        Rectangle { anchors.fill: parent; color: Theme.separator }
        Rectangle {
            x: control.horizontal ? 0 : 0
            y: control.horizontal ? 0 : control.visualPosition * parent.height
            width: control.horizontal ? control.position * parent.width : parent.width
            height: control.horizontal ? parent.height : control.position * parent.height
            color: Theme.mint
        }
    }
}
