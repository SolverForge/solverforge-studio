import QtQuick

// Cut, copy, paste and select all for any text editor. Created on the
// right-click that asks for it and destroyed when it closes.
Menu {
    id: edit
    required property var editor

    onClosed: destroy()

    MenuItem {
        text: qsTr("Cut")
        enabled: !edit.editor.readOnly && edit.editor.selectedText.length > 0
        onTriggered: edit.editor.cut()
    }
    MenuItem {
        text: qsTr("Copy")
        enabled: edit.editor.selectedText.length > 0
        onTriggered: edit.editor.copy()
    }
    MenuItem {
        text: qsTr("Paste")
        enabled: !edit.editor.readOnly && edit.editor.canPaste
        onTriggered: edit.editor.paste()
    }
    MenuSeparator {}
    MenuItem {
        text: qsTr("Select all")
        enabled: edit.editor.length > 0
        onTriggered: edit.editor.selectAll()
    }
}
