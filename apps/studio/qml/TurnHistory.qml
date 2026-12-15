pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

Popup {
    id: panel
    required property Conversation chat
    property var entries: []
    property var target: null
    property string action: ""
    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(720, parent.width - 64)
    height: Math.min(520, parent.height - 64)
    padding: 20
    modal: true
    focus: true
    background: Rectangle { color: Theme.surface; border.color: Theme.separator; radius: Theme.radius }
    onChatChanged: close()
    Connections {
        target: panel.chat
        function onHistoryChanged() {
            if (!panel.chat.history) { panel.close(); return }
            panel.entries = JSON.parse(panel.chat.history)
            panel.action = ""
            panel.target = null
            panel.open()
            turns.positionViewAtEnd()
        }
        function onBackendStateChanged() { panel.close() }
    }
    function choose(row: var, verb: string) {
        target = row
        action = verb
        replacement.text = row.text
        if (verb === "edit") replacement.forceActiveFocus()
    }
    contentItem: ColumnLayout {
        spacing: 12
        Label {
            color: Theme.text
            font.bold: true
            text: panel.action === "" ? qsTr("Conversation history")
                : panel.action === "branch" ? qsTr("Branch through this message?")
                : panel.action === "edit" ? qsTr("Edit and resend?")
                : panel.action === "retry" ? qsTr("Regenerate the reply?") : qsTr("Rewind to before this message?")
        }
        Caption {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: panel.action === "" ? (panel.entries.length ? qsTr("Choose a message from the current transcript.") : qsTr("No live messages to edit."))
                : panel.action === "branch" ? qsTr("A new session will open. This conversation stays intact.")
                : qsTr("This removes the selected message and everything after it. Files and tool actions are not undone.")
        }
        ListView {
            id: turns
            visible: !panel.action
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            model: panel.entries
            spacing: 8
            ScrollBar.vertical: ScrollBar {}
            delegate: ColumnLayout {
                id: row
                required property var modelData
                width: turns.width - 12
                RowLayout {
                    Caption { Layout.fillWidth: true; text: row.modelData.role === "user" ? qsTr("You") : qsTr("Hermes") }
                    StudioButton { kind: "quiet"; text: qsTr("Edit"); visible: row.modelData.editable; onClicked: panel.choose(row.modelData, "edit") }
                    StudioButton { kind: "quiet"; text: qsTr("Regenerate"); visible: row.modelData.editable; onClicked: panel.choose(row.modelData, "retry") }
                    StudioButton { kind: "quiet"; text: qsTr("Rewind"); visible: row.modelData.role === "user"; onClicked: panel.choose(row.modelData, "rewind") }
                    StudioButton { text: qsTr("Branch"); onClicked: panel.choose(row.modelData, "branch") }
                }
                Label {
                    Layout.fillWidth: true
                    color: Theme.text
                    text: row.modelData.text
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    maximumLineCount: 4
                    elide: Text.ElideRight
                }
            }
        }
        ScrollView {
            visible: panel.action !== ""
            Layout.fillWidth: true
            Layout.fillHeight: true
            TextArea {
                id: replacement
                Accessible.name: qsTr("Selected message")
                readOnly: panel.action !== "edit"
                color: Theme.text
                wrapMode: TextArea.Wrap
                textFormat: TextEdit.PlainText
                background: Rectangle { color: Theme.raised; radius: Theme.radius }
            }
        }
        RowLayout {
            Layout.alignment: Qt.AlignRight
            StudioButton { text: qsTr("Cancel"); onClicked: panel.close() }
            StudioButton {
                kind: "primary"
                visible: panel.action !== ""
                enabled: !panel.chat.busy && (panel.action !== "edit" || replacement.text.trim() !== "")
                text: panel.action === "branch" ? qsTr("Open branch") : panel.action === "edit" ? qsTr("Replace and send")
                    : panel.action === "retry" ? qsTr("Rewind and regenerate") : qsTr("Rewind conversation")
                onClicked: panel.chat.historyAction(panel.action, panel.target.id, replacement.text)
            }
        }
    }
}
