pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import ai.solverforge.studio

// One dataset (PLAN §5, S05): its name and tags, where it came from, its
// lineage, the changes that made it, and its data. Rename, duplicate,
// export and delete act through the service; every state is its reply.
ColumnLayout {
    id: pane

    required property AppController app
    required property string datasetId
    /// The dataset changed, or another one should open: its id ("" when deleted).
    signal opened(string id)

    property var dataset: null
    property bool renaming
    property bool confirming
    property string notice: ""

    function call(tag: string, op: string, args: var) { app.workbench("dataset:" + tag, op, JSON.stringify(args)) }
    function load() { if (datasetId) call("loaded:" + datasetId, "workbench.dataset", {dataset: datasetId}) }
    function sizeText(size: var): string {
        return (size ?? []).map(s => s.count + " " + (s.count === 1 && s.one ? s.one : s.label)).join("  ·  ")
    }
    function madeFrom(d: var): string {
        switch (d.origin) {
        case "demo": return qsTr("the model's demo")
        case "upload": return qsTr("an imported file")
        case "patch": return qsTr("an edit of")
        case "copy": return qsTr("a copy of")
        case "run": return qsTr("a replan of a run of")
        case "fill": return qsTr("open items placed in")
        case "input": return qsTr("input given to")
        case "import": return qsTr("an earlier Workbench")
        }
        return d.origin
    }

    onDatasetIdChanged: { dataset = null; renaming = false; confirming = false; notice = ""; load() }
    Component.onCompleted: load()

    Connections {
        target: pane.app
        function onWorkbenchReply(tag: string, text: string) {
            if (!tag.startsWith("dataset:") || (tag.startsWith("dataset:loaded:") && tag !== "dataset:loaded:" + pane.datasetId))
                return
            const reply = JSON.parse(text)
            if (reply.ok !== true) {
                pane.notice = reply.error ?? qsTr("The service did not answer")
                return
            }
            switch (tag) {
            case "dataset:loaded:" + pane.datasetId: pane.dataset = reply.dataset; break
            case "dataset:renamed": pane.renaming = false; pane.dataset = reply.dataset; pane.opened(pane.datasetId); break
            case "dataset:copied": pane.opened(reply.dataset.id); break
            case "dataset:deleted": pane.opened(""); break
            case "dataset:exported": pane.notice = ""; exported.text = qsTr("Exported to %1").arg(reply.path); break
            }
        }
    }

    FileDialog {
        id: exportDialog
        fileMode: FileDialog.SaveFile
        nameFilters: [qsTr("JSON (*.json)")]
        title: qsTr("Export dataset")
        onAccepted: pane.call("exported", "workbench.export",
                              {dataset: pane.datasetId, path: decodeURIComponent(selectedFile.toString().replace(/^file:\/\//, ""))})
    }

    spacing: Theme.space(3)

    Caption { visible: !pane.dataset; text: qsTr("Reading the dataset…") }

    // Name and actions, or the rename form.
    RowLayout {
        Layout.fillWidth: true
        visible: !!pane.dataset && !pane.renaming
        spacing: Theme.space(2)
        Heading { Layout.fillWidth: true; text: pane.dataset?.name ?? "" }
        StudioButton { kind: "quiet"; text: qsTr("Rename"); onClicked: { nameField.text = pane.dataset.name; tagsField.text = (pane.dataset.tags ?? []).join(", "); pane.renaming = true } }
        StudioButton { kind: "quiet"; text: qsTr("Duplicate"); onClicked: pane.call("copied", "workbench.dataset_patch", {dataset: pane.datasetId, operations: []}) }
        StudioButton { kind: "quiet"; text: qsTr("Export…"); onClicked: exportDialog.open() }
        StudioButton { kind: "quiet"; text: qsTr("Delete"); onClicked: pane.confirming = true }
    }
    RowLayout {
        visible: pane.renaming
        spacing: Theme.space(2)
        TextField { id: nameField; Layout.preferredWidth: 260; Accessible.name: qsTr("Dataset name"); onAccepted: saveName.clicked() }
        TextField { id: tagsField; Layout.preferredWidth: 220; Accessible.name: qsTr("Tags"); placeholderText: qsTr("tags, comma separated") }
        StudioButton {
            id: saveName
            kind: "primary"
            text: qsTr("Save")
            onClicked: pane.call("renamed", "workbench.dataset_update", {
                dataset: pane.datasetId, name: nameField.text.trim() || pane.dataset.name,
                tags: tagsField.text.split(",").map(t => t.trim()).filter(t => t !== "")})
        }
        StudioButton { kind: "quiet"; text: qsTr("Cancel"); onClicked: pane.renaming = false }
    }
    // Deleting takes the dataset's runs with it: asked once more.
    Rectangle {
        Layout.fillWidth: true
        visible: pane.confirming
        implicitHeight: confirm.implicitHeight + Theme.space(4)
        color: Theme.surface
        border.color: Theme.coral
        RowLayout {
            id: confirm
            anchors.fill: parent
            anchors.margins: Theme.space(2)
            Caption { Layout.fillWidth: true; color: Theme.coral; text: qsTr("Delete this dataset and every run of it?") }
            StudioButton { text: qsTr("Delete"); onClicked: pane.call("deleted", "workbench.dataset_delete", {dataset: pane.datasetId}) }
            StudioButton { kind: "quiet"; text: qsTr("Keep it"); onClicked: pane.confirming = false }
        }
    }

    // Size, origin, tags.
    Flow {
        Layout.fillWidth: true
        visible: !!pane.dataset
        spacing: Theme.space(3)
        Caption { text: pane.sizeText(pane.dataset?.size) }
        Caption {
            text: pane.dataset ? (pane.dataset.parent_id ? qsTr("Made as %1 %2").arg(pane.madeFrom(pane.dataset)).arg(pane.dataset.parent_name ?? qsTr("its parent"))
                                                       : qsTr("Made from %1").arg(pane.madeFrom(pane.dataset))) : ""
        }
        Meta { text: Theme.when(pane.dataset?.created_at) }
        Repeater {
            model: pane.dataset?.tags ?? []
            delegate: Rectangle {
                required property string modelData
                implicitWidth: tag.implicitWidth + Theme.space(3)
                implicitHeight: 20
                color: "transparent"
                border.color: Theme.separator
                radius: Theme.radius
                Meta { id: tag; anchors.centerIn: parent; text: parent.modelData }
            }
        }
    }

    // Lineage: where it came from and what was made from it.
    Flow {
        Layout.fillWidth: true
        visible: (pane.dataset?.lineage?.ancestors?.length ?? 0) + (pane.dataset?.lineage?.children?.length ?? 0) > 0
        spacing: Theme.space(2)
        Meta { text: qsTr("Lineage") }
        Repeater {
            model: pane.dataset?.lineage?.ancestors ?? []
            delegate: Crumb { required property var modelData; text: modelData.name + "  ›"; onClicked: pane.opened(modelData.id) }
        }
        Caption { color: Theme.text; text: pane.dataset?.name ?? "" }
        Repeater {
            model: pane.dataset?.lineage?.children ?? []
            delegate: Crumb { required property var modelData; text: "›  " + modelData.name; onClicked: pane.opened(modelData.id) }
        }
    }
    component Crumb: Text {
        id: crumb
        signal clicked
        color: crumbHover.hovered ? Theme.mint : Theme.muted
        font.pixelSize: Theme.sizeUi
        textFormat: Text.PlainText
        Accessible.role: Accessible.Link
        Accessible.name: text
        HoverHandler { id: crumbHover; cursorShape: Qt.PointingHandCursor }
        TapHandler { onTapped: crumb.clicked() }
    }

    // The model's own changes that made it, in words.
    Repeater {
        model: (pane.dataset?.patch ?? []).filter(p => p.op === "edit" || p.op === "fill")
        delegate: Caption {
            required property var modelData
            Layout.fillWidth: true
            text: "·  " + (modelData.op === "edit" ? modelData.summary : qsTr("Placed %1 at %2.").arg(modelData.item).arg(modelData.value))
        }
    }

    Caption { id: exported; visible: text !== ""; color: Theme.mint }
    Caption { Layout.fillWidth: true; wrapMode: Text.WordWrap; elide: Text.ElideNone; color: Theme.coral; visible: pane.notice !== ""; text: pane.notice }

    Rule { visible: !!pane.dataset }
    Meta { visible: !!pane.dataset; text: qsTr("Data") }
    DataEditor {
        Layout.fillWidth: true
        visible: !!pane.dataset
        app: pane.app
        datasetId: pane.datasetId
        datasetName: pane.dataset?.name ?? ""
        hasRuns: (pane.dataset?.runs?.length ?? 0) > 0
        onSaved: id => pane.opened(id)
    }
}
