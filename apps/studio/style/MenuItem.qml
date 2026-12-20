import QtQuick
import QtQuick.Controls.impl
import QtQuick.Templates as T
import ai.solverforge.studio

T.MenuItem {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitContentHeight + topPadding + bottomPadding,
                             implicitIndicatorHeight + topPadding + bottomPadding)

    padding: 0
    leftPadding: Theme.space(3) + (control.checkable ? 20 : 0)
    rightPadding: Theme.space(3) + (control.subMenu ? 16 : 0)
    hoverEnabled: true
    font.pixelSize: Theme.sizeUi

    contentItem: Text {
        text: control.text
        font: control.font
        color: !control.enabled ? Theme.faint : control.highlighted ? Theme.text : Theme.muted
        elide: Text.ElideRight
        verticalAlignment: Text.AlignVCenter
        textFormat: Text.PlainText
    }

    indicator: IconImage {
        x: Theme.space(3)
        y: (control.height - height) / 2
        width: 14
        height: 14
        sourceSize: Qt.size(14, 14)
        visible: control.checked
        source: "../assets/icons/check.svg"
        color: Theme.mint
    }

    arrow: IconImage {
        x: control.width - width - Theme.space(2)
        y: (control.height - height) / 2
        width: 14
        height: 14
        sourceSize: Qt.size(14, 14)
        rotation: -90
        visible: !!control.subMenu
        source: "../assets/icons/chevron-down.svg"
        color: Theme.faint
    }

    background: Rectangle {
        implicitWidth: 200
        implicitHeight: Theme.control
        color: control.highlighted ? Theme.hover : "transparent"
    }
}
