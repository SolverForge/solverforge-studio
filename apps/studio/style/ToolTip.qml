import QtQuick
import QtQuick.Templates as T
import ai.solverforge.studio

// A small raised plate with one line in the interface face. It appears
// where it was asked for and does not animate in.
T.ToolTip {
    id: control

    x: parent ? (parent.width - implicitWidth) / 2 : 0
    y: -implicitHeight - 4

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            contentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             contentHeight + topPadding + bottomPadding)

    margins: 6
    topPadding: 5
    bottomPadding: 5
    leftPadding: Theme.space(2)
    rightPadding: Theme.space(2)
    delay: 500
    font.pixelSize: Theme.sizeMeta

    closePolicy: T.Popup.CloseOnEscape | T.Popup.CloseOnPressOutsideParent | T.Popup.CloseOnReleaseOutsideParent

    contentItem: Text {
        text: control.text
        font: control.font
        color: Theme.text
        wrapMode: Text.Wrap
        textFormat: Text.PlainText
    }

    background: Rectangle {
        color: Theme.raised
        border.color: Theme.edge
        radius: Theme.radius
    }
}
