pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.impl
import QtQuick.Templates as T
import ai.solverforge.studio

// A closed combo box reads as a field with a chevron; its list opens as a
// raised plate directly under it, the current choice marked by the same
// mint edge the rail uses for the current destination.
T.ComboBox {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitContentHeight + topPadding + bottomPadding,
                             implicitIndicatorHeight + topPadding + bottomPadding)

    padding: 0
    leftPadding: Theme.space(3)
    rightPadding: Theme.space(3) + chevron.width + Theme.space(2)
    hoverEnabled: true
    opacity: enabled ? 1 : 0.45
    font.pixelSize: Theme.sizeUi

    delegate: T.ItemDelegate {
        id: choice
        required property var model
        required property int index
        required property var modelData
        readonly property bool current: control.currentIndex === index
        width: ListView.view.width
        implicitHeight: Theme.control
        leftPadding: Theme.space(3)
        rightPadding: Theme.space(3)
        hoverEnabled: control.hoverEnabled
        highlighted: control.highlightedIndex === index
        text: control.textRole ? (Array.isArray(control.model) ? modelData[control.textRole] : model[control.textRole]) : modelData
        font: control.font
        contentItem: Text {
            text: choice.text
            font: choice.font
            color: choice.current ? Theme.text : Theme.muted
            elide: Text.ElideRight
            verticalAlignment: Text.AlignVCenter
            textFormat: Text.PlainText
        }
        background: Rectangle {
            color: choice.highlighted ? Theme.hover : "transparent"
            Rectangle {
                visible: choice.current
                anchors.left: parent.left
                anchors.verticalCenter: parent.verticalCenter
                width: 2
                height: 16
                color: Theme.mint
            }
        }
    }

    indicator: IconImage {
        id: chevron
        x: control.width - width - Theme.space(3)
        y: (control.height - height) / 2
        width: 14
        height: 14
        sourceSize: Qt.size(14, 14)
        source: "../assets/icons/chevron-down.svg"
        color: control.hovered || control.popup.visible ? Theme.text : Theme.faint
    }

    contentItem: T.TextField {
        topPadding: 0
        bottomPadding: 0
        leftPadding: 0
        rightPadding: 0
        text: control.editable ? control.editText : control.displayText
        enabled: control.editable
        autoScroll: control.editable
        readOnly: control.down
        inputMethodHints: control.inputMethodHints
        validator: control.validator
        selectByMouse: control.selectTextByMouse
        font: control.font
        color: Theme.text
        selectionColor: Theme.mint
        selectedTextColor: Theme.mintInk
        verticalAlignment: Text.AlignVCenter
    }

    background: FieldFrame {
        implicitWidth: 160
        color: control.editable ? Theme.rail : control.down ? Theme.hover : Theme.surface
        hovered: control.hovered
        focused: control.visualFocus || control.popup.visible || (control.editable && control.activeFocus)
    }

    popup: T.Popup {
        y: control.height + 4
        width: control.width
        height: Math.min(contentItem.implicitHeight + topPadding + bottomPadding, (T.Overlay.overlay?.height ?? 600) - topMargin - bottomMargin)
        topMargin: Theme.space(2)
        bottomMargin: Theme.space(2)
        padding: 4
        font: control.font

        contentItem: ListView {
            clip: true
            implicitHeight: contentHeight
            model: control.delegateModel
            currentIndex: control.highlightedIndex
            highlightMoveDuration: 0
            boundsBehavior: Flickable.StopAtBounds
            T.ScrollBar.vertical: ScrollBar {}
        }

        background: Rectangle {
            color: Theme.raised
            border.color: Theme.separator
            radius: Theme.radius
        }
    }
}
