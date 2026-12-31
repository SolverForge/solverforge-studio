import QtQuick
import QtQuick.Controls.impl
import QtQuick.Templates as T
import ai.solverforge.studio

// A number field: the value in mono, left-aligned like every other field,
// and a narrow stepper column at the edge (up over down).
T.SpinBox {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            contentItem.implicitWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitContentHeight + topPadding + bottomPadding)

    padding: 0
    leftPadding: Theme.space(3)
    rightPadding: 22 + Theme.space(2)
    hoverEnabled: true
    editable: true
    opacity: enabled ? 1 : 0.45
    font.pixelSize: Theme.sizeUi
    font.family: "JetBrains Mono"

    validator: IntValidator {
        locale: control.locale.name
        bottom: Math.min(control.from, control.to)
        top: Math.max(control.from, control.to)
    }

    contentItem: TextInput {
        text: control.displayText
        clip: width < implicitWidth
        font: control.font
        color: Theme.text
        selectionColor: Theme.mint
        selectedTextColor: Theme.mintInk
        horizontalAlignment: Qt.AlignLeft
        verticalAlignment: Qt.AlignVCenter
        readOnly: !control.editable
        validator: control.validator
        inputMethodHints: control.inputMethodHints
        selectByMouse: true
        TapHandler {
            acceptedButtons: Qt.RightButton
            onTapped: (editMenu.createObject(control, { editor: control.contentItem }) as EditMenu).popup()
        }
    }

    // The record or page around the text may answer the key with its own menu,
    // which then has the keyboard.
    function offerEditing() { if (contentItem.activeFocus) (editMenu.createObject(control, { editor: control.contentItem }) as EditMenu).openAtCursor() }
    Keys.onPressed: event => { if (Theme.asksForMenu(event)) Qt.callLater(control.offerEditing) }
    Component { id: editMenu; EditMenu {} }

    up.indicator: Item {
        x: control.width - width - 1
        y: 1
        implicitWidth: 22
        width: 22
        height: (control.height - 2) / 2
        IconImage {
            anchors.centerIn: parent
            anchors.verticalCenterOffset: 1
            width: 12
            height: 12
            sourceSize: Qt.size(12, 12)
            source: "../assets/icons/chevron-up.svg"
            color: !control.up.indicator.enabled ? Theme.separator : control.up.pressed ? Theme.mint : control.up.hovered ? Theme.text : Theme.faint
        }
    }

    down.indicator: Item {
        x: control.width - width - 1
        y: control.height / 2
        implicitWidth: 22
        width: 22
        height: (control.height - 2) / 2
        IconImage {
            anchors.centerIn: parent
            anchors.verticalCenterOffset: -1
            width: 12
            height: 12
            sourceSize: Qt.size(12, 12)
            source: "../assets/icons/chevron-down.svg"
            color: !control.down.indicator.enabled ? Theme.separator : control.down.pressed ? Theme.mint : control.down.hovered ? Theme.text : Theme.faint
        }
    }

    background: FieldFrame {
        implicitWidth: 120
        hovered: control.hovered
        focused: control.activeFocus
        // The stepper column, set off by a hairline.
        Rectangle {
            x: parent.width - 23
            y: 1
            width: 1
            height: parent.height - 2
            color: Theme.separator
        }
    }
}
