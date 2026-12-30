import QtQuick
import QtQuick.Controls
import ai.solverforge.studio

// Renames a record where its name stands. Return saves; Escape and a click
// elsewhere leave the name as it was.
Popup {
    id: editor

    property string original: ""
    property var subject: null
    signal renamed(var subject, string name)

    function begin(record: var, name: string) {
        subject = record
        original = name
        field.text = name
        open()
        field.forceActiveFocus()
        field.selectAll()
    }
    padding: 0
    margins: Theme.space(1)
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
    background: Rectangle { color: Theme.raised; border.color: Theme.mint; radius: 3 }
    contentItem: TextField {
        id: field
        objectName: "nameEditor"
        background: Item {}
        maximumLength: 120
        Accessible.name: qsTr("Name")
        onAccepted: {
            const name = text.trim()
            editor.close()
            if (name !== editor.original) editor.renamed(editor.subject, name)
        }
    }
}
