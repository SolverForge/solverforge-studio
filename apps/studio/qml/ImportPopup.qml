pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import ai.solverforge.studio

// Bring earlier work over from the Workbench plugin (PLAN §5.7). A preview
// counts what the plugin's database holds, what an earlier import already
// brought, references that lead nowhere and jobs still running there; the
// import itself only runs against the snapshot the preview saw.
WorkPage {
    id: popup

    required property AppController app
    signal imported

    property var preview: null
    property var result: null
    property string notice: ""
    property bool busy
    required property string requestScope
    readonly property string prefix: "import:" + requestScope + ":"

    function call(tag: string, op: string, args: var) {
        busy = true
        app.workbench(prefix + tag, op, JSON.stringify(args))
    }
    function source(): var { return pathField.text.trim() === "" ? {} : {path: pathField.text.trim()} }
    function words(kind: string): string {
        switch (kind) {
        case "models": return qsTr("Custom models")
        case "profiles": return qsTr("Profiles")
        case "datasets": return qsTr("Datasets")
        case "demos": return qsTr("Demos made")
        case "experiments": return qsTr("Experiments")
        case "runs": return qsTr("Runs")
        case "run_points": return qsTr("Score points")
        case "builds": return qsTr("Builds")
        }
        return kind
    }

    onOpened: { preview = null; result = null; notice = ""; busy = false; call("preview", "workbench.import_preview", {}) }

    Connections {
        target: popup.app
        function onWorkbenchReply(tag: string, text: string) {
            if (!tag.startsWith(popup.prefix))
                return
            popup.busy = false
            const reply = JSON.parse(text)
            if (reply.ok !== true) {
                popup.notice = reply.error ?? qsTr("The service did not answer")
                return
            }
            popup.notice = ""
            if (tag === popup.prefix + "preview") {
                popup.preview = reply.preview
                popup.result = null
                if (pathField.text === "")
                    pathField.text = reply.preview.source
            } else {
                popup.result = reply
                popup.imported()
            }
        }
    }

    FileDialog {
        id: chooser
        fileMode: FileDialog.OpenFile
        nameFilters: [qsTr("Workbench database (*.db)")]
        title: qsTr("The Workbench plugin's database")
        onAccepted: {
            pathField.text = popup.app.localPath(selectedFile)
            popup.call("preview", "workbench.import_preview", popup.source())
        }
    }

    origin: qsTr("Models")
    destinationName: qsTr("Import")
    guarded: popup.busy
    contextNote: qsTr("Before importing")
    guidance: qsTr("Review the available records and any skipped items. The preview reads the source database without changing it.")

    body: ColumnLayout {
        spacing: Theme.space(3)
        Heading { text: qsTr("Import earlier work") }
        Caption {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            elide: Text.ElideNone
            text: qsTr("Datasets, runs, profiles and builds from the Workbench plugin. Its database is only read; nothing there changes.")
        }
        RowLayout {
            Layout.fillWidth: true
            TextField {
                id: pathField
                Layout.fillWidth: true
                Accessible.name: qsTr("Workbench database")
                placeholderText: qsTr("workbench.db")
                onAccepted: popup.call("preview", "workbench.import_preview", popup.source())
            }
            StudioButton { text: qsTr("Choose…"); onClicked: chooser.open() }
        }
        Caption { visible: popup.busy; text: popup.result || !popup.preview ? qsTr("Reading…") : qsTr("Importing…") }

        GridLayout {
            Layout.fillWidth: true
            visible: !!popup.preview
            columns: 3
            columnSpacing: Theme.space(6)
            rowSpacing: Theme.space(1)
            Meta { text: qsTr("In the plugin") }
            Meta { text: popup.result ? qsTr("Imported now") : qsTr("Already here") }
            Item { Layout.fillWidth: true }
            Repeater {
                model: popup.preview ? Object.keys(popup.preview.counts) : []
                delegate: Item {
                    id: kind
                    required property string modelData
                    Layout.columnSpan: 3
                    Layout.fillWidth: true
                    implicitHeight: 22
                    RowLayout {
                        anchors.fill: parent
                        spacing: Theme.space(6)
                        Caption { Layout.preferredWidth: 160; text: popup.words(kind.modelData) }
                        Text { Layout.preferredWidth: 80; color: Theme.text; font.family: popup.app.monoFamily; font.pixelSize: Theme.sizeUi; text: popup.preview.counts[kind.modelData] }
                        Text {
                            Layout.fillWidth: true
                            color: popup.result ? Theme.mint : Theme.muted
                            font.family: popup.app.monoFamily
                            font.pixelSize: Theme.sizeUi
                            text: popup.result ? popup.result.added[kind.modelData] : popup.preview.already_imported[kind.modelData]
                        }
                    }
                }
            }
        }
        Caption {
            Layout.fillWidth: true
            visible: !!popup.preview && popup.preview.variants.length > 0
            wrapMode: Text.WordWrap
            elide: Text.ElideNone
            text: qsTr("An older plugin database: %1.").arg(popup.preview?.variants?.join("; ") ?? "")
        }
        Caption {
            Layout.fillWidth: true
            readonly property var d: popup.preview?.dangling ?? {}
            readonly property int count: Object.values(d).reduce((a, b) => a + b, 0)
            visible: count > 0
            wrapMode: Text.WordWrap
            elide: Text.ElideNone
            color: Theme.amber
            text: qsTr("%1 references lead to records the plugin no longer has; those records come in without them.").arg(count)
        }
        Caption {
            Layout.fillWidth: true
            visible: (popup.preview?.running?.runs ?? 0) + (popup.preview?.running?.builds ?? 0) > 0
            wrapMode: Text.WordWrap
            elide: Text.ElideNone
            color: Theme.amber
            text: qsTr("%1 solves and %2 builds are still running in the plugin; they stay its own and come in as stopped.")
                  .arg(popup.preview?.running?.runs ?? 0).arg(popup.preview?.running?.builds ?? 0)
        }
        Caption {
            Layout.fillWidth: true
            visible: (popup.preview?.custom_models?.length ?? 0) > 0
            wrapMode: Text.WordWrap
            elide: Text.ElideNone
            text: qsTr("Custom models (%1) come in with their data; register each project again to solve with it.")
                  .arg((popup.preview?.custom_models ?? []).map(m => m.name).join(", "))
        }
        Caption {
            visible: popup.result?.unchanged === true
            color: Theme.mint
            text: qsTr("Nothing new: this database was imported as it is.")
        }
        Caption { Layout.fillWidth: true; wrapMode: Text.WordWrap; elide: Text.ElideNone; color: Theme.coral; visible: popup.notice !== ""; text: popup.notice }

        RowLayout {
            Layout.alignment: Qt.AlignRight
            StudioButton { kind: "quiet"; text: popup.result ? qsTr("Done") : qsTr("Cancel"); enabled: !popup.busy; onClicked: popup.close() }
            StudioButton {
                kind: "primary"
                visible: !popup.result
                enabled: !!popup.preview && !popup.busy
                text: qsTr("Import")
                onClicked: popup.call("done", "workbench.import", Object.assign(popup.source(), {expected_digest: popup.preview.digest}))
            }
        }
    }
}
