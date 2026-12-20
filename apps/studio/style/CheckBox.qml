import QtQuick
import QtQuick.Controls.impl
import QtQuick.Templates as T
import ai.solverforge.studio

// The same square tick the lists use to pick rows: an outline when off,
// mint with an ink check when on, a short ink bar when partly on.
T.CheckBox {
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
        implicitWidth: 16
        implicitHeight: 16
        x: control.text ? (control.mirrored ? control.width - width - control.rightPadding : control.leftPadding) : control.leftPadding + (control.availableWidth - width) / 2
        y: control.topPadding + (control.availableHeight - height) / 2
        radius: 2
        color: control.checkState !== Qt.Unchecked ? Theme.mint : Theme.rail
        border.width: 1
        border.color: control.checkState !== Qt.Unchecked ? Theme.mint
                      : control.visualFocus ? Theme.mint : control.hovered ? Theme.faint : Theme.edge
        Behavior on color { ColorAnimation { duration: Theme.motion; easing.type: Easing.OutCubic } }
        IconImage {
            anchors.centerIn: parent
            width: 12
            height: 12
            sourceSize: Qt.size(12, 12)
            source: "../assets/icons/check.svg"
            color: Theme.mintInk
            visible: control.checkState === Qt.Checked
        }
        Rectangle {
            anchors.centerIn: parent
            width: 8
            height: 2
            color: Theme.mintInk
            visible: control.checkState === Qt.PartiallyChecked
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
