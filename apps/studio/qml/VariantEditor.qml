pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import ai.solverforge.studio

WorkPage {
    id: editor
    required property AppController app
    signal created(string folder, string modelId)
    property string original
    property string revision
    property string selected
    property var sources: ({})
    property var edits: ({})
    property string notice
    property string pending
    property int serial
    property bool reviewing
    property bool confirming
    readonly property var changed: Object.keys(edits)
    readonly property var names: Object.keys(sources).sort()
    function send(op: string, args: var) {
        notice = ""
        pending = "variant:" + (++serial) + ":" + op
        app.workbench(pending, "workbench." + op, JSON.stringify(args))
    }
    function begin(model: string, path: string) {
        if (changed.length || pending) {
            open()
            if (original !== model) notice = qsTr("Finish or discard the edits to %1 before opening another variant.").arg(original)
            return
        }
        original = model
        selected = ""
        sources = ({})
        edits = ({})
        reviewing = false
        confirming = false
        folder.text = path + "-variant"
        open()
        send("variant_source", {model})
    }
    function select(name: string) {
        selected = name
        files.currentIndex = files.model.indexOf(name)
        code.text = edits[name] ?? sources[name] ?? ""
        code.cursorPosition = 0
        before.cursorPosition = 0
        if (reviewing) {
            const oldText = sources[name]
            const newText = edits[name]
            let start = 0
            while (start < oldText.length && oldText[start] === newText[start]) ++start
            let end = 0
            while (end < Math.min(oldText.length, newText.length) - start && oldText[oldText.length - end - 1] === newText[newText.length - end - 1]) ++end
            before.select(oldText.length - end, start)
            code.select(newText.length - end, start)
        }
    }
    Connections {
        target: editor.app
        function onWorkbenchReply(tag: string, text: string) {
            if (!editor.pending || tag !== editor.pending) return
            editor.pending = ""
            const reply = JSON.parse(text)
            if (!reply.ok) {
                editor.notice = reply.error ?? qsTr("Could not open project")
            } else if (reply.path) {
                editor.edits = ({})
                editor.close()
                editor.created(reply.path, editor.original.slice(0, 40) + "-variant")
            } else {
                editor.revision = reply.revision
                editor.sources = reply.sources
                editor.select(editor.names.includes("solver.toml") ? "solver.toml" : editor.names[0])
            }
        }
    }
    origin: qsTr("Models")
    destinationName: editor.original
    guarded: !!editor.pending || editor.changed.length > 0
    FolderDialog {
        id: destination
        title: qsTr("Choose the parent folder")
        onAccepted: folder.text = String(editor.app.localPath(selectedFolder)).replace(/[\\/]$/, "") + "/" + editor.original + "-variant"
    }
    body: ColumnLayout {
        spacing: 12
        RowLayout {
            Heading { Layout.fillWidth: true; text: qsTr("Model variant · %1").arg(editor.original) }
            Meta { text: editor.pending ? qsTr("Working…") : qsTr("Files changed: %1").arg(editor.changed.length) }
            StudioButton {
                enabled: !editor.pending
                text: editor.confirming ? qsTr("Discard edits") : qsTr("Close")
                onClicked: {
                    if (editor.changed.length && !editor.confirming) editor.confirming = true
                    else { editor.edits = ({}); editor.close() }
                }
            }
            StudioButton { visible: editor.confirming; text: qsTr("Keep editing"); onClicked: editor.confirming = false }
        }
        RowLayout {
            ComboBox {
                id: files
                Layout.fillWidth: true
                model: editor.reviewing ? editor.changed : editor.names
                Accessible.name: qsTr("Model source file")
                onActivated: editor.select(currentText)
            }
            StudioButton {
                visible: !editor.reviewing
                text: qsTr("Restore file")
                enabled: editor.changed.includes(editor.selected)
                onClicked: code.text = editor.sources[editor.selected]
            }
            StudioButton {
                enabled: !editor.pending && editor.changed.length > 0
                text: editor.reviewing ? qsTr("Back to editing") : qsTr("Review changes")
                onClicked: {
                    editor.reviewing = !editor.reviewing
                    editor.select(editor.reviewing ? editor.changed[0] : editor.selected)
                }
            }
        }
        RowLayout {
            Layout.fillHeight: true
            ColumnLayout {
                visible: editor.reviewing
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                Caption { text: qsTr("Original · %1").arg(editor.revision.slice(0, 12)) }
                ScrollView {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    TextArea {
                        id: before
                        persistentSelection: true
                        textFormat: TextEdit.PlainText
                        readOnly: true
                        selectByMouse: true
                        font.family: editor.app.monoFamily
                        text: editor.sources[editor.selected] ?? ""
                        Accessible.name: qsTr("Original source")
                    }
                }
            }
            ColumnLayout {
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                Caption { text: editor.reviewing ? qsTr("Proposed source") : qsTr("Edit a separate copy. The registered project stays unchanged.") }
                ScrollView {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    TextArea {
                        id: code
                        persistentSelection: editor.reviewing
                        readOnly: editor.reviewing || !!editor.pending || !editor.selected
                        selectByMouse: true
                        font.family: editor.app.monoFamily
                        textFormat: TextEdit.PlainText
                        Accessible.name: qsTr("Variant source")
                        onTextChanged: {
                            if (!editor.selected || readOnly) return
                            const copy = Object.assign({}, editor.edits)
                            if (text === editor.sources[editor.selected]) delete copy[editor.selected]
                            else copy[editor.selected] = text
                            editor.edits = copy
                            editor.confirming = false
                        }
                    }
                }
            }
        }
        Caption { visible: !!editor.notice; Layout.fillWidth: true; wrapMode: Text.Wrap; text: editor.notice; color: Theme.coral }
        RowLayout {
            visible: editor.reviewing
            enabled: !editor.pending
            TextField { id: folder; Layout.fillWidth: true; Accessible.name: qsTr("New project folder") }
            StudioButton { text: qsTr("Choose parent…"); onClicked: destination.open() }
            StudioButton {
                text: qsTr("Create and register…")
                enabled: !!folder.text.trim()
                onClicked: editor.send("variant_create", {model: editor.original, revision: editor.revision, path: folder.text.trim(), edits: editor.edits})
            }
        }
    }
}
