import QtQuick
import ai.solverforge.studio

// Copying from text that can be read but not edited.
ContextArea {
    required property TextEdit editor
    actions: () => {
        const picked = editor.selectedText
        return [{text: qsTr("Copy selection"), icon: "copy", sequence: "Ctrl+C", applies: picked !== "", run: () => Theme.desktop.copyText(picked)},
                {text: qsTr("Copy all"), icon: "copy", applies: editor.length > 0, run: () => Theme.desktop.copyText(editor.getText(0, editor.length))}]
    }
}
