pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import ai.solverforge.studio

WorkPage {
    id: editor
    required property AppController app
    signal created(string folder, string modelId, string candidate)
    property string original
    property var baseBuild: null
    property string parentModel
    property var datasets: []
    property var checks: []
    readonly property bool checking: pending.endsWith(":variant_check")
    readonly property var check: checks.find(c => c.dataset === dataset.currentValue) ?? null
    function verdict(result: var): string {
        switch (result?.status) {
        case "pass": return qsTr("Pass")
        case "mismatch": return qsTr("Mismatch")
        case "unknown": return qsTr("Unknown")
        default: return "—"
        }
    }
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
    property var drafts: []
    property string draftId
    readonly property bool outdated: !!draftId && drafts.some(d => d.id === draftId && d.revision !== revision)
    property bool dirty: false
    property bool loading: false
    property string afterSave
    readonly property bool saving: pending.endsWith(":variant_draft_save")
    readonly property bool busy: pending !== "" || dirty
    Timer { id: autosave; interval: 1000; onTriggered: editor.flush("") }
    function flush(action: string) {
        autosave.stop()
        afterSave = action
        if (pending) return
        if (dirty && changed.length) {
            dirty = false
            const args = {model: original, revision: revision, edits: edits}
            if (draftId) args.id = draftId
            send("variant_draft_save", args)
            return
        }
        if (draftId && !changed.length) {
            send("variant_draft_discard", {id: draftId})
            return
        }
        dirty = false
        afterSave = ""
        if (action === "close") close()
        if (action === "review") send("variant_review", {model: original, revision: revision, edits: edits})
    }
    function loadDraft(index: int) {
        const draft = drafts[index]
        draftChoice.currentIndex = index
        draftId = draft?.id ?? ""
        edits = draft?.edits ?? ({})
        review = null
        notice = outdated ? qsTr("Source changed · Read only") : ""
        select(Object.keys(edits)[0] ?? (names.includes("solver.toml") ? "solver.toml" : names[0]))
    }
    readonly property var changed: Object.keys(edits)
    readonly property var names: Object.keys(sources).sort()
    function send(op: string, args: var) {
        notice = ""
        pending = "variant:" + (++serial) + ":" + op
        app.workbench(pending, "workbench." + op, JSON.stringify(args))
    }
    function begin(model: string, path: string, identity: var) {
        if (busy) {
            open()
            if (original !== model) notice = qsTr("Finish or discard the edits to %1 before opening another variant.").arg(original)
            return
        }
        original = model
        parentModel = ""
        datasets = []
        checks = []
        baseBuild = identity ?? null
        showBuild.checked = false
        selected = ""
        sources = ({})
        edits = ({})
        review = null
        drafts = []
        draftId = ""
        afterSave = ""
        folder.text = (Qt.platform.os === "wasm" ? editor.original : path) + "-variant"
        modelId.text = original.slice(0, 40) + "-variant"
        open()
        send("variant_source", {model})
    }
    function select(name: string) {
        selected = name
        files.currentIndex = files.model.indexOf(name)
        loading = true
        code.text = edits[name] ?? sources[name] ?? ""
        loading = false
        code.cursorPosition = 0
        diff.positionViewAtBeginning()
    }
    Connections {
        target: editor.app
        function onWorkbenchReply(tag: string, text: string) {
            if (!editor.pending || tag !== editor.pending) return
            const wasSaving = editor.saving
            editor.pending = ""
            const reply = JSON.parse(text)
            if (!reply.ok) {
                if (wasSaving || tag.endsWith(":variant_draft_discard")) editor.dirty = true
                editor.afterSave = ""
                editor.notice = reply.error ?? qsTr("Could not open project")
            } else if (reply.results) {
                editor.checks = reply.results
                if (editor.dirty) editor.flush("")
            } else if (reply.drafts) {
                editor.drafts = reply.drafts
                editor.loadDraft(0)
            } else if (wasSaving || reply.discarded) {
                const prior = editor.drafts.find(d => d.id === editor.draftId)
                const others = editor.drafts.filter(d => d.id !== editor.draftId)
                editor.draftId = reply.id ?? ""
                editor.drafts = reply.discarded ? others : [{id: reply.id, edits: editor.edits, revision: editor.revision,
                    proposed_by: prior?.proposed_by ?? "ui"}, ...others]
                draftChoice.currentIndex = reply.discarded ? others.length : 0
                if (reply.discarded) editor.dirty = false
                if (editor.afterSave || (editor.dirty && !autosave.running)) editor.flush(editor.afterSave)
            } else if (reply.changes) {
                editor.review = reply
                editor.select(reply.changes[0].file)
            } else if (reply.path) {
                editor.edits = ({})
                editor.close()
                editor.created(reply.path, modelId.text.trim(), reply.record.variant)
            } else {
                editor.revision = reply.revision
                editor.sources = reply.sources
                editor.parentModel = reply.parent ?? ""
                editor.datasets = reply.datasets ?? []
                editor.checks = reply.check?.results ?? []
                editor.send("variant_drafts", {model: editor.original})
            }
        }
    }
    origin: qsTr("Models")
    destinationName: editor.original
    guarded: editor.busy
    FolderDialog {
        id: destination
        title: qsTr("Choose the parent folder")
        onAccepted: folder.text = String(editor.app.localPath(selectedFolder)).replace(/[\\/]$/, "") + "/" + editor.original + "-variant"
    }
    body: ColumnLayout {
        spacing: 12
        RowLayout {
            ComboBox {
                id: draftChoice
                visible: !editor.reviewing
                enabled: !editor.busy && editor.names.length > 0
                Layout.fillWidth: true
                Accessible.name: qsTr("Draft")
                model: editor.drafts.map(d => Theme.actorLabel(d.proposed_by)
                    + "  ·  " + Object.keys(d.edits).join(", ") + "  ·  " + d.id.slice(0, 8)).concat([qsTr("New draft")])
                onActivated: index => editor.loadDraft(index)
            }
            Meta { text: editor.saving ? qsTr("Saving…") : editor.dirty ? qsTr("Unsaved") : qsTr("Files: %1").arg(editor.changed.length) }
            StudioButton {
                id: showBuild
                visible: !!editor.baseBuild
                checkable: true
                text: checked ? qsTr("Hide build") : qsTr("Base build")
            }
            StudioButton {
                visible: editor.dirty && !!editor.notice && !editor.pending
                text: qsTr("Abandon local edits")
                onClicked: {
                    autosave.stop()
                    editor.dirty = false
                    editor.edits = ({})
                    editor.close()
                }
            }
            StudioButton {
                enabled: !editor.pending
                visible: !editor.reviewing
                text: qsTr("Close")
                onClicked: editor.flush("close")
            }
        }
        RowLayout {
            Layout.fillWidth: true
            visible: !!editor.parentModel && !editor.reviewing
            ComboBox {
                id: dataset
                Layout.fillWidth: true
                model: editor.datasets
                textRole: "name"
                valueRole: "id"
                Accessible.name: qsTr("Parent dataset")
                onModelChanged: currentIndex = -1
                displayText: !count ? qsTr("No working datasets") : currentIndex < 0 ? qsTr("Choose a parent dataset") : currentText
            }
            Repeater {
                model: [qsTr("Fixed plan"), qsTr("Search")]
                delegate: RowLayout {
                    required property int index
                    required property string modelData
                    readonly property var outcome: index ? editor.check?.incremental : editor.check?.fixed
                    Caption { text: parent.modelData }
                    Meta {
                        text: editor.verdict(parent.outcome)
                        color: parent.outcome?.status === "pass" ? Theme.mint : parent.outcome?.status === "mismatch" ? Theme.coral : Theme.muted
                    }
                }
            }
            StudioButton {
                enabled: !editor.busy && dataset.currentIndex >= 0 && !editor.changed.length
                text: editor.checking ? qsTr("Checking…") : qsTr("Check against %1").arg(editor.parentModel)
                onClicked: editor.send("variant_check", {model: editor.original, datasets: [dataset.currentValue]})
            }
        }
        Caption {
            Layout.fillWidth: true
            visible: !!text && !editor.reviewing
            wrapMode: Text.Wrap
            color: Theme.amber
            text: [editor.check?.fixed, editor.check?.incremental].map(c => {
                if (!c || c.status === "pass") return ""
                const details = c.differences?.map(d => d.name + ": " + (d.parent?.score ?? "—") + " → " + (d.variant?.score ?? "—")).join(", ")
                return [c.message ?? c.error?.message ?? details, c.regression].filter(Boolean).join(" · ")
            }).filter(Boolean).join("  •  ")
        }
        BuildIdentity {
            Layout.fillWidth: true
            identity: showBuild.checked ? editor.baseBuild : null
            monoFamily: editor.app.monoFamily
        }
        RowLayout {
            ComboBox {
                id: files
                Layout.fillWidth: true
                model: editor.reviewing || editor.outdated ? editor.changed : editor.names
                Accessible.name: qsTr("Model source file")
                onActivated: editor.select(currentText)
            }
            StudioButton {
                visible: !editor.reviewing && !editor.outdated
                text: qsTr("Restore file")
                enabled: !editor.pending && editor.changed.includes(editor.selected)
                onClicked: code.text = editor.sources[editor.selected]
            }
            StudioButton {
                visible: !editor.outdated
                enabled: !editor.pending && editor.changed.length > 0
                text: editor.reviewing ? qsTr("Revise") : qsTr("Review")
                onClicked: {
                    if (editor.reviewing) {
                        editor.review = null
                        editor.select(editor.selected)
                    } else {
                        editor.flush("review")
                    }
                }
            }
            StudioButton {
                visible: editor.reviewing || editor.outdated
                enabled: !editor.pending
                text: qsTr("Discard")
                onClicked: {
                    editor.review = null
                    editor.edits = ({})
                    editor.flush("close")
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
                    Caption { text: qsTr("Dependencies unchanged · Local diff") }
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
                        readOnly: editor.reviewing || editor.outdated || (!!editor.pending && !editor.saving) || !!editor.afterSave || !editor.selected
                        selectByMouse: true
                        font.family: editor.app.monoFamily
                        textFormat: TextEdit.PlainText
                        Accessible.name: qsTr("Variant source")
                        onTextChanged: {
                            if (editor.loading || !editor.selected || readOnly) return
                            const copy = Object.assign({}, editor.edits)
                            if (text === editor.sources[editor.selected]) delete copy[editor.selected]
                            else copy[editor.selected] = text
                            editor.edits = copy
                            editor.dirty = true
                            autosave.restart()
                        }
                    }
                }
            }
        }
        Caption { visible: !!editor.notice; Layout.fillWidth: true; wrapMode: Text.Wrap; text: editor.notice; color: Theme.coral }
        Caption {
            visible: editor.reviewing
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: qsTr("Accept runs cargo build --release. Cargo may contact registries and Git hosts.")
        }
        RowLayout {
            visible: editor.reviewing
            enabled: !editor.pending
            TextField {
                id: modelId
                Accessible.name: qsTr("Variant model id")
                validator: RegularExpressionValidator { regularExpression: /[a-z][a-z0-9-]{1,47}/ }
            }
            TextField { id: folder; Layout.fillWidth: true; Accessible.name: qsTr("New project folder") }
            StudioButton { visible: Qt.platform.os !== "wasm"; text: qsTr("Choose parent…"); onClicked: destination.open() }
            StudioButton {
                text: qsTr("Accept")
                enabled: !!folder.text.trim() && modelId.acceptableInput && modelId.text !== editor.original
                onClicked: editor.send("variant_create", {id: editor.draftId, model: editor.original, revision: editor.revision, path: folder.text.trim(), edits: editor.edits})
            }
        }
    }
}
