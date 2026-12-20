import QtQuick
import QtQuick.Templates as T
import ai.solverforge.studio

// The same body as Toggle: a mint track when on, graphite when off.
T.Switch {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitContentHeight + topPadding + bottomPadding,
                             implicitIndicatorHeight + topPadding + bottomPadding)

    padding: 0
    spacing: Theme.space(2)
    hoverEnabled: true
    opacity: enabled ? 1 : 0.45
    font.pixelSize: Theme.sizeUi

    indicator: Rectangle {
        implicitWidth: 36
        implicitHeight: 20
        x: control.text ? (control.mirrored ? control.width - width - control.rightPadding : control.leftPadding) : control.leftPadding + (control.availableWidth - width) / 2
        y: control.topPadding + (control.availableHeight - height) / 2
        radius: Theme.radius
        color: control.checked ? Theme.mint : Theme.raised
        border.color: control.visualFocus || control.checked ? Theme.mint : control.hovered ? Theme.faint : Theme.edge
        Behavior on color { ColorAnimation { duration: Theme.motion; easing.type: Easing.OutCubic } }
        Rectangle {
            width: 14
            height: 14
            y: 3
            x: control.checked ? parent.width - width - 3 : 3
            radius: Theme.radius - 2
            color: control.checked ? Theme.mintInk : Theme.muted
            Behavior on x { NumberAnimation { duration: Theme.motion; easing.type: Easing.OutCubic } }
        }
    }

    contentItem: Text {
        leftPadding: control.indicator && !control.mirrored ? control.indicator.width + control.spacing : 0
        rightPadding: control.indicator && control.mirrored ? control.indicator.width + control.spacing : 0
        text: control.text
        font: control.font
        color: Theme.text
        elide: Text.ElideRight
        verticalAlignment: Text.AlignVCenter
        textFormat: Text.PlainText
    }
}
