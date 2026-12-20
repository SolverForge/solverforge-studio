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
    property var review: null
    readonly property bool reviewing: review !== null
    readonly property var change: review?.changes.find(item => item.file === selected) ?? null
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
        review = null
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
        diff.positionViewAtBeginning()
    }
    Connections {
        target: editor.app
        function onWorkbenchReply(tag: string, text: string) {
            if (!editor.pending || tag !== editor.pending) return
            editor.pending = ""
            const reply = JSON.parse(text)
            if (!reply.ok) {
                editor.notice = reply.error ?? qsTr("Could not open project")
            } else if (reply.changes) {
                editor.review = reply
                editor.select(reply.changes[0].file)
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
                visible: !editor.reviewing
                text: editor.confirming ? qsTr("Discard edits") : qsTr("Close")
                onClicked: {
                    if (editor.changed.length && !editor.confirming) editor.confirming = true
                    else { editor.edits = ({}); editor.close() }
                }
            }
            StudioButton { visible: editor.confirming && !editor.reviewing; text: qsTr("Keep editing"); onClicked: editor.confirming = false }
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
                text: editor.reviewing ? qsTr("Revise") : qsTr("Review")
                onClicked: {
                    if (editor.reviewing) {
                        editor.review = null
                        editor.select(editor.selected)
                    } else {
                        editor.confirming = false
                        editor.send("variant_review", {model: editor.original, revision: editor.revision, edits: editor.edits})
                    }
                }
            }
            StudioButton {
                visible: editor.reviewing
                enabled: !editor.pending
                text: qsTr("Discard")
                onClicked: {
                    editor.review = null
                    editor.edits = ({})
                    editor.close()
                }
            }
        }
        RowLayout {
            Layout.fillHeight: true
            ColumnLayout {
                visible: editor.reviewing
                Layout.fillWidth: true
                RowLayout {
                    Meta { text: editor.change?.before_sha256.slice(0, 12) ?? ""; color: Theme.coral }
                    Meta { text: "→" }
                    Meta { text: editor.change?.after_sha256.slice(0, 12) ?? ""; color: Theme.mint }
                    Item { Layout.fillWidth: true }
                    Caption { text: qsTr("Dependencies unchanged · No network") }
                }
                Rectangle {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    color: Theme.canvas
                    border.color: Theme.separator
                    ListView {
                        id: diff
                        anchors.fill: parent
                        anchors.margins: 1
                        clip: true
                        model: editor.change?.hunks ?? []
                        ScrollBar.vertical: ScrollBar {}
                        delegate: Rectangle {
                            id: line
                            required property string modelData
                            readonly property color ink: modelData.startsWith("+") ? Theme.mint
                                : modelData.startsWith("-") ? Theme.coral : Theme.muted
                            width: diff.width
                            height: sourceLine.implicitHeight + 6
                            color: modelData.startsWith(" ") ? "transparent" : Qt.alpha(ink, 0.1)
                            Text {
                                id: sourceLine
                                x: 12
                                y: 3
                                width: Math.max(1, line.width - 30)
                                text: line.modelData.replace(/\r?\n$/, "")
                                textFormat: Text.PlainText
                                wrapMode: Text.WrapAnywhere
                                font.family: editor.app.monoFamily
                                color: line.ink
                            }
                        }
                    }
                }
            }
            ColumnLayout {
                visible: !editor.reviewing
                Layout.fillWidth: true
                Caption { text: qsTr("Variant source") }
                ScrollView {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    TextArea {
                        id: code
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
                text: qsTr("Accept")
                enabled: !!folder.text.trim()
                onClicked: editor.send("variant_create", {model: editor.original, revision: editor.revision, path: folder.text.trim(), edits: editor.edits})
            }
        }
    }
}
