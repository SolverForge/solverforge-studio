import QtQuick
import QtQuick.Controls.impl
import QtQuick.Templates as T
import ai.solverforge.studio

T.TextField {
    id: control

    implicitWidth: implicitBackgroundWidth + leftInset + rightInset
                   || Math.max(contentWidth, placeholder.implicitWidth) + leftPadding + rightPadding
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             contentHeight + topPadding + bottomPadding,
                             placeholder.implicitHeight + topPadding + bottomPadding)

    topPadding: 0
    bottomPadding: 0
    leftPadding: Theme.space(3)
    rightPadding: Theme.space(3)
    hoverEnabled: true
    opacity: enabled ? 1 : 0.45
    font.pixelSize: Theme.sizeUi
    color: Theme.text
    selectionColor: Theme.mint
    selectedTextColor: Theme.mintInk
    placeholderTextColor: Theme.faint
    verticalAlignment: TextInput.AlignVCenter
    selectByMouse: true

    TapHandler {
        acceptedButtons: Qt.RightButton
        onTapped: (editMenu.createObject(control, { editor: control }) as EditMenu).popup()
    }
    // The record or page around the text may answer the key with its own menu,
    // which then has the keyboard.
    function offerEditing() { if (activeFocus) (editMenu.createObject(control, { editor: control }) as EditMenu).openAtCursor() }
    Keys.onPressed: event => { if (Theme.asksForMenu(event)) Qt.callLater(control.offerEditing) }
    Component { id: editMenu; EditMenu {} }

    PlaceholderText {
        id: placeholder
        x: control.leftPadding
        y: control.topPadding
        width: control.width - (control.leftPadding + control.rightPadding)
        height: control.height - (control.topPadding + control.bottomPadding)
        text: control.placeholderText
        font: control.font
        color: control.placeholderTextColor
        verticalAlignment: control.verticalAlignment
        visible: !control.length && !control.preeditText && (!control.activeFocus || control.horizontalAlignment !== Qt.AlignHCenter)
        elide: Text.ElideRight
        renderType: control.renderType
    }

    background: FieldFrame {
        hovered: control.hovered
        focused: control.activeFocus
        invalid: control.length > 0 && !control.acceptableInput
    }
}
