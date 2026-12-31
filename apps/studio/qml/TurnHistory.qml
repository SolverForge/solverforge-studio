pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

WorkPage {
    id: panel
    required property Conversation chat
    property var entries: []
    property var target: null
    property string action: ""
    origin: qsTr("Session")
    destinationName: qsTr("Message history")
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
    body: ColumnLayout {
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
            delegate: Item {
                id: row
                required property var modelData
                width: turns.width - 12
                implicitHeight: lines.implicitHeight
                Keys.forwardTo: [offered]
                ColumnLayout {
                    id: lines
                    width: parent.width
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
                // Each of these asks before it changes the conversation.
                ContextArea {
                    id: offered
                    actions: () => [
                        {text: qsTr("Edit…"), icon: "pencil", applies: !!row.modelData.editable, run: () => panel.choose(row.modelData, "edit")},
                        {text: qsTr("Regenerate…"), icon: "play", applies: !!row.modelData.editable, run: () => panel.choose(row.modelData, "retry")},
                        {text: qsTr("Rewind…"), icon: "history", applies: row.modelData.role === "user", run: () => panel.choose(row.modelData, "rewind")},
                        {text: qsTr("Branch…"), icon: "external-link", run: () => panel.choose(row.modelData, "branch")}, "-",
                        {text: qsTr("Copy message"), icon: "copy", run: () => Theme.desktop?.copyText(row.modelData.text)}]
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
