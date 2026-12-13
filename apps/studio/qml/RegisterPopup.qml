pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import ai.solverforge.studio

// Register a solverforge-cli project as a model (PLAN §5, S05). Studio
// reads the project, generates its engine and builds it with cargo; the
// build's phase, crate count and last lines show while it runs.
Popup {
    id: popup

    required property AppController app
    /// A project to build again, when the popup opens for one.
    property string path: ""
    property string modelId: ""
    signal registered(string model)

    property var build: null
    property var warnings: []
    property string notice: ""
    readonly property bool running: build?.status === "queued" || build?.status === "building"

    function call(tag: string, op: string, args: var) { app.workbench("register:" + tag, op, JSON.stringify(args)) }
    function start() {
        notice = ""
        build = null
        const args = {path: pathField.text.trim()}
        if (idField.text.trim() !== "")
            args.model = idField.text.trim()
        if (nameField.text.trim() !== "")
            args.name = nameField.text.trim()
        call("started", "workbench.model_register", args)
    }

    onOpened: {
        pathField.text = path
        idField.text = modelId
        nameField.text = ""
        build = null
        warnings = []
        notice = ""
    }

    Connections {
        target: popup.app
        function onWorkbenchReply(tag: string, text: string) {
            if (!tag.startsWith("register:"))
                return
            const reply = JSON.parse(text)
            if (reply.ok !== true) {
                popup.notice = reply.error ?? qsTr("The service did not answer")
                return
            }
            if (tag === "register:started") {
                popup.warnings = reply.warnings ?? []
                if (!reply.built) {
                    popup.registered(reply.model.id)
                    popup.notice = ""
                    popup.build = {status: "done", phase: qsTr("Already built: the project has not changed."), compiled: 0, total: 0, log: ""}
                    return
                }
                popup.build = reply.build
            } else if (tag === "register:progress") {
                popup.build = reply.build
                if (reply.build.status === "done")
                    popup.registered(reply.build.model_id)
            }
        }
    }

    Timer {
        interval: 500
        repeat: true
        running: popup.visible && popup.running
        onTriggered: popup.call("progress", "workbench.model_build", {build: popup.build.id})
    }

    FolderDialog {
        id: folder
        title: qsTr("A solverforge-cli project")
        onAccepted: pathField.text = decodeURIComponent(selectedFolder.toString().replace(/^file:\/\//, ""))
    }

    focus: true
    modal: true
    closePolicy: popup.running ? Popup.NoAutoClose : Popup.CloseOnEscape | Popup.CloseOnPressOutside
    padding: Theme.space(5)
    width: 640
    anchors.centerIn: Overlay.overlay
    background: Rectangle { border.color: Theme.separator; border.width: 1; color: Theme.surface; radius: Theme.radius }
    Overlay.modal: Rectangle { color: "#99000000" }

    contentItem: ColumnLayout {
        spacing: Theme.space(3)
        Heading { text: qsTr("Register a project") }
        Caption {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            elide: Text.ElideNone
            text: qsTr("A project made with solverforge new. Studio builds an engine from it with cargo; the first build takes a few minutes.")
        }
        RowLayout {
            Layout.fillWidth: true
            TextField { id: pathField; Layout.fillWidth: true; Accessible.name: qsTr("Project folder"); placeholderText: qsTr("Project folder") }
            StudioButton { text: qsTr("Choose…"); onClicked: folder.open() }
        }
        RowLayout {
            Layout.fillWidth: true
            TextField { id: idField; Layout.preferredWidth: 220; Accessible.name: qsTr("Model id"); placeholderText: qsTr("id (from the crate name)") }
            TextField { id: nameField; Layout.fillWidth: true; Accessible.name: qsTr("Model name"); placeholderText: qsTr("name (from the crate name)") }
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
            ScrollView {
                Layout.fillWidth: true
                Layout.preferredHeight: 140
                visible: (popup.build?.log ?? "") !== "" || (popup.build?.error?.errors?.length ?? 0) > 0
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
            }
        }
        Repeater {
            model: popup.warnings
            delegate: Caption { required property string modelData; Layout.fillWidth: true; wrapMode: Text.WordWrap; elide: Text.ElideNone; color: Theme.amber; text: modelData }
        }
        Caption { Layout.fillWidth: true; wrapMode: Text.WordWrap; elide: Text.ElideNone; color: Theme.coral; visible: popup.notice !== ""; text: popup.notice }

        RowLayout {
            Layout.alignment: Qt.AlignRight
            StudioButton { kind: "quiet"; text: popup.build?.status === "done" ? qsTr("Done") : qsTr("Close"); enabled: !popup.running; onClicked: popup.close() }
            StudioButton {
                kind: "primary"
                text: popup.build?.status === "failed" ? qsTr("Build again") : qsTr("Register")
                enabled: !popup.running && pathField.text.trim() !== ""
                visible: popup.build?.status !== "done"
                onClicked: popup.start()
            }
        }
    }
}
