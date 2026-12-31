import QtQuick

// Cut, copy, paste and select all for any text editor; text that can only be
// read offers no cut or paste. Created when asked for, destroyed on closing.
Menu {
    id: edit
    required property var editor

    /// Open at the text cursor, on the first action that can run.
    function openAtCursor() {
        const at = edit.editor.cursorRectangle
        popup(edit.editor, at.x, at.y + at.height)
        for (let i = 0; i < count; ++i) {
            if (!itemAt(i).enabled || !(itemAt(i) as MenuItem)) continue
            currentIndex = i
            break
        }
    }
    Component.onCompleted: {
        if (!edit.editor.readOnly) return
        removeItem(cut)
        removeItem(paste)
    }
    // Qt may give the keyboard to what had it before a tooltip opened.
    onClosed: {
        editor.forceActiveFocus(Qt.PopupFocusReason)
        destroy()
    }

    MenuItem {
        id: cut
        text: qsTr("Cut")
        enabled: edit.editor.selectedText.length > 0
        onTriggered: edit.editor.cut()
    }
    MenuItem {
        text: qsTr("Copy")
        enabled: edit.editor.selectedText.length > 0
        onTriggered: edit.editor.copy()
    }
    MenuItem {
        id: paste
        text: qsTr("Paste")
        enabled: edit.editor.canPaste
        onTriggered: edit.editor.paste()
    }
    MenuSeparator {}
    MenuItem {
        text: qsTr("Select all")
        enabled: edit.editor.length > 0
        onTriggered: edit.editor.selectAll()
    }
}
