pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import ai.solverforge.studio

// Register a solverforge-cli project as a model. Studio
// reads the project, generates its engine and builds it with cargo; the
// build's phase, crate count and last lines show while it runs.
WorkPage {
    id: popup

    required property AppController app
    /// A project to build again, when the popup opens for one.
    property string path: ""
    property string modelId: ""
    property string suggestedName: ""
    signal registered(string model)

    property var build: null
    property bool reading: false
    property bool submitting: false
    property var review: null
    readonly property bool locked: submitting || running
    property var warnings: []
    property string notice: ""
    readonly property bool running: build?.status === "queued" || build?.status === "building"

    property var originProblem: ({})
    function call(tag: string, op: string, args: var) {
        if (op === "workbench.model_register") args = Object.assign({}, args, originProblem)
        app.workbench("register:" + tag, op, JSON.stringify(args))
    }
    function buildVariant(candidate: string) {
        submitting = true
        call("started", "workbench.model_register", {path: pathField.text.trim(),
            model: idField.text.trim(), name: nameField.text.trim(), candidate: candidate})
    }
    function start() {
        notice = ""
        build = null
        const args = {path: pathField.text.trim()}
        if (idField.text.trim() !== "")
            args.model = idField.text.trim()
        if (nameField.text.trim() !== "")
            args.name = nameField.text.trim()
        submitting = true
        if (review) {
            call("started", "workbench.model_register", Object.assign(args, {review: review}))
        } else {
            call("preview", "workbench.model_preview", args)
        }
    }

    onOpened: {
        if (locked) return
        review = null
        pathField.text = path
        idField.text = modelId
        nameField.text = suggestedName
        suggestedName = ""
        build = null
        warnings = []
        notice = ""
    }

    Connections {
        target: popup.app
        function onWorkbenchReply(tag: string, text: string) {
            if (tag === "jobs:watch" && popup.running && !popup.reading) {
                const update = JSON.parse(text)
                const id = popup.build.id
                if (!update.ok) return
                const current = update.cursor["build:" + id]
                if (!current || current.status !== popup.build.status || current.phase !== popup.build.phase
                    || current.compiled !== popup.build.compiled || current.total !== popup.build.total) {
                    popup.reading = true
                    popup.call("progress", "workbench.model_build", {build: id})
                }
                return
            }
            if (!tag.startsWith("register:"))
                return
            if (tag === "register:progress") popup.reading = false
            if (tag === "register:preview" || tag === "register:started") {
                popup.submitting = false
                popup.review = null
            }
            const reply = JSON.parse(text)
            if (reply.ok !== true) {
                popup.notice = reply.error ?? qsTr("The service did not answer")
                return
            }
            if (tag === "register:upload") {
                pathField.text = reply.path
                popup.notice = qsTr("Working on a copy in this workspace")
            } else if (tag === "register:preview") {
                popup.review = reply.review
                popup.warnings = reply.warnings ?? []
            } else if (tag === "register:started") {
                popup.warnings = reply.warnings ?? []
                if (!reply.built) {
                    popup.registered(reply.model.id)
                    popup.notice = ""
                    popup.build = {status: "done", phase: qsTr("Up to date"), build_identity: reply.model.build_identity}
                    return
                }
                popup.build = reply.build
            } else if (tag === "register:progress") {
                if (reply.build.id !== popup.build?.id) return
                popup.build = reply.build
                if (reply.build.status === "done")
                    popup.registered(reply.build.model_id)
            }
        }
    }

    FolderDialog {
        id: folder
        title: qsTr("A solverforge-cli project")
        onAccepted: pathField.text = popup.app.localPath(selectedFolder)
    }

    origin: qsTr("Models")
    destinationName: popup.modelId ? qsTr("Rebuild model") : qsTr("Register model from folder")
    guarded: popup.locked
    facts: [[qsTr("Model"), idField.text || qsTr("From project")],
            [qsTr("Version"), popup.review?.version ?? "—"],
            [qsTr("Build"), popup.build?.status ?? qsTr("Not started")]]

    body: ColumnLayout {
        spacing: Theme.space(3)

        RowLayout {
            enabled: !popup.locked && !popup.review
            Layout.fillWidth: true
            TextField { id: pathField; Layout.fillWidth: true; Accessible.name: qsTr("Project folder"); placeholderText: qsTr("Folder containing solverforge.app.toml") }
            StudioButton {
                text: Qt.platform.os === "wasm" ? qsTr("Upload copy…") : qsTr("Choose…")
                onClicked: Qt.platform.os === "wasm" ? popup.call("upload", "workbench.model_upload", {}) : folder.open()
            }
        }
        RowLayout {
            enabled: !popup.locked && !popup.review
            Layout.fillWidth: true
            TextField { id: idField; Layout.preferredWidth: 220; Accessible.name: qsTr("Model id"); placeholderText: qsTr("id (from the crate name)") }
            TextField { id: nameField; Layout.fillWidth: true; Accessible.name: qsTr("Model name"); placeholderText: qsTr("name (from the crate name)") }
        }

        Caption {
            visible: !!popup.review
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            elide: Text.ElideNone
            text: popup.review ? qsTr("%1 · %2\n%3\n\nRuns this project’s code: cargo build --release. Cargo may reach registries and Git hosts.")
                .arg(popup.review.name).arg(popup.review.version.slice(0, 12)).arg(popup.review.path) : ""
        }

        // The build as it runs.
        ColumnLayout {
            Layout.fillWidth: true
            visible: !!popup.build
            spacing: Theme.space(1)
            RowLayout {
                Layout.fillWidth: true
                Caption {
                    Layout.fillWidth: true
                    color: popup.build?.status === "failed" ? Theme.coral : popup.build?.status === "done" ? Theme.mint : Theme.text
                    text: popup.build?.phase ?? ""
                }
                Meta { visible: (popup.build?.total ?? 0) > 0; text: qsTr("%1 of %2 crates").arg(popup.build?.compiled ?? 0).arg(popup.build?.total ?? 0) }
            }
            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 3
                visible: popup.running && (popup.build?.total ?? 0) > 0
                color: Theme.separator
                Rectangle { height: parent.height; width: parent.width * (popup.build?.compiled ?? 0) / Math.max(1, popup.build?.total ?? 1); color: Theme.mint }
            }
            BuildIdentity {
                Layout.fillWidth: true
                identity: popup.build?.build_identity ?? null
                monoFamily: popup.app.monoFamily
            }
            ScrollView {
                Layout.fillWidth: true
                Layout.preferredHeight: 140
                visible: popup.build?.status !== "done" && ((popup.build?.log ?? "") !== "" || (popup.build?.error?.errors?.length ?? 0) > 0)
                clip: true
                TextArea {
                    readOnly: true
                    font.family: popup.app.monoFamily
                    font.pixelSize: Theme.sizeMeta
                    wrapMode: TextEdit.NoWrap
                    color: Theme.muted
                    text: (popup.build?.error?.errors ?? []).length > 0
                          ? popup.build.error.errors.join("\n")
                          : (popup.build?.log ?? "").split("\n").slice(-12).join("\n")
                }
            }
            Caption {
                Layout.fillWidth: true
                visible: popup.build?.status === "failed"
                wrapMode: Text.WordWrap
                elide: Text.ElideNone
                color: Theme.coral
                text: popup.build?.error?.message ?? ""
                Accessible.role: Accessible.AlertMessage
                Accessible.name: text
            }
        }
        Repeater {
            model: popup.warnings
            delegate: Caption { required property string modelData; Layout.fillWidth: true; wrapMode: Text.WordWrap; elide: Text.ElideNone; color: Theme.amber; text: modelData; Accessible.role: Accessible.AlertMessage; Accessible.name: text }
        }
        Caption { Layout.fillWidth: true; wrapMode: Text.WordWrap; elide: Text.ElideNone; color: Theme.coral; visible: popup.notice !== ""; text: popup.notice; Accessible.role: Accessible.AlertMessage; Accessible.name: text }

        RowLayout {
            Layout.alignment: Qt.AlignRight
            StudioButton { kind: "quiet"; text: popup.build?.status === "done" ? qsTr("Done") : qsTr("Close"); enabled: !popup.locked; onClicked: popup.close() }
            StudioButton { kind: "quiet"; text: qsTr("Edit"); visible: !!popup.review; enabled: !popup.locked; onClicked: { popup.review = null; popup.warnings = [] } }
            StudioButton {
                kind: "primary"
                text: popup.review ? qsTr("Build and register") : qsTr("Review project")
                enabled: !popup.locked && pathField.text.trim() !== ""
                visible: popup.build?.status !== "done"
                onClicked: popup.start()
            }
        }
    }
}
