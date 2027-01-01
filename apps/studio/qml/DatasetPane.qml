pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import ai.solverforge.studio

// One dataset: its name and tags, where it came from, its
// lineage, the changes that made it, and its data. Rename, duplicate,
// export and delete act through the service; every state is its reply.
ColumnLayout {
    id: pane

    required property AppController app
    required property string datasetId
    /// The dataset changed, or another one should open: its id ("" when deleted).
    signal opened(string id)
    signal follow(var link)
    property var links: null
    property int offset: 0
    /// The uses to list again after Back, or -1.
    property int resume: -1
    readonly property int listed: links ? offset : -1
    property int pageRequest: 0
    function related(start: int) {
        offset = start
        links = null
        call("related:" + (++pageRequest), "workbench.related", {kind: "dataset", id: datasetId, offset: start})
    }

    property var dataset: null
    property bool renaming
    property string editingToken: ""
    property bool conflict: false
    property int generation: 0
    readonly property string prefix: "dataset:" + generation + ":"
    property bool confirming
    readonly property int runCount: dataset?.runs?.length ?? 0
    onDatasetChanged: confirming = false
    property string notice: ""

    property var originProblem: ({})
    function call(tag: string, op: string, args: var) {
        if (op === "workbench.dataset_patch") args = Object.assign({}, args, originProblem)
        app.workbench(prefix + tag, op, JSON.stringify(args))
    }
    function beginRename() {
        editingToken = dataset.edit_token
        nameField.text = dataset.name
        tagsField.text = (dataset.tags ?? []).join(", ")
        notice = ""
        conflict = false
        renaming = true
    }
    function load() {
        ++generation
        links = null
        if (!datasetId) return
        call("loaded:" + datasetId, "workbench.dataset", {dataset: datasetId})
        if (resume >= 0) related(resume)
        resume = -1
    }
    function sizeText(size: var): string {
        return (size ?? []).map(s => s.count + " " + (s.count === 1 && s.one ? s.one : s.label)).join("  ·  ")
    }
    function madeFrom(d: var): string {
        switch (d.origin) {
        case "demo": return qsTr("the model's demo")
        case "upload": {
            const first = d.revisions?.find(v => v.number === 1)
            return first?.filename || (first?.original ? qsTr("inline JSON") : qsTr("an earlier import"))
        }
        case "patch": return qsTr("an edit of")
        case "copy": return qsTr("a copy of")
        case "run": return qsTr("a replan of a run of")
        case "fill": return qsTr("placing an open item in")
        case "input": return qsTr("input given to")
        case "import": return qsTr("an earlier Workbench")
        }
        return d.origin
    }

    onDatasetIdChanged: { dataset = null; renaming = false; conflict = false; confirming = false; notice = ""; load() }
    Component.onCompleted: load()

    Connections {
        target: pane.app
        function onWorkbenchReply(tag: string, text: string) {
            if (!tag.startsWith(pane.prefix)) return
            tag = tag.slice(pane.prefix.length)
            const reply = JSON.parse(text)
            if (reply.ok !== true) {
                if (tag === "deleted") { pane.confirming = false; pane.load() }
                if (tag === "renamed" && reply.code === "stale") { pane.conflict = true; pane.load() }
                pane.notice = reply.error ?? qsTr("The service did not answer")
                return
            }
            switch (tag) {
            case "loaded:" + pane.datasetId: pane.dataset = reply.dataset; break
            case "related:" + pane.pageRequest: pane.links = reply; break
            case "holdout": pane.load(); pane.notice = ""; pane.opened(pane.datasetId); break
            case "renamed": pane.renaming = false; pane.notice = ""; pane.load(); pane.opened(pane.datasetId); break
            case "copied": pane.opened(reply.dataset.id); break
            case "deleted": pane.opened(""); break
            case "exported": pane.notice = ""; exported.text = qsTr("Exported to %1").arg(reply.path); break
            }
        }
    }

    FileDialog {
        id: exportDialog
        fileMode: FileDialog.SaveFile
        nameFilters: [qsTr("JSON (*.json)")]
        title: qsTr("Export dataset")
        onAccepted: pane.call("exported", "workbench.export",
                              {dataset: pane.datasetId, path: pane.app.localPath(selectedFile)})
    }

    spacing: Theme.space(3)

    Caption { visible: !pane.dataset; text: qsTr("Reading the dataset…") }

    // Name and actions, or the rename form.
    RowLayout {
        Layout.fillWidth: true
        visible: !!pane.dataset && !pane.renaming && !pane.confirming
        spacing: Theme.space(2)
        Heading { Layout.fillWidth: true; Layout.minimumWidth: 0; text: pane.dataset?.name ?? "" }
        Caption { visible: pane.dataset?.held_out === true; color: Theme.heldOut; text: qsTr("Held out") }
        StudioButton { kind: "quiet"; text: qsTr("Rename"); onClicked: pane.beginRename() }
        StudioButton { kind: "quiet"; text: qsTr("Duplicate"); onClicked: pane.call("copied", "workbench.dataset_patch", {dataset: pane.datasetId, operations: []}) }
        StudioButton { kind: "quiet"; text: qsTr("Export…"); onClicked: Qt.platform.os === "wasm" ? exportDialog.accepted() : exportDialog.open() }
        StudioButton { kind: "quiet"; text: qsTr("Delete…"); onClicked: { pane.notice = ""; pane.confirming = true } }
    }
    RowLayout {
        Layout.fillWidth: true
        visible: !!pane.dataset && !pane.renaming && !pane.confirming
        CheckBox {
            text: qsTr("Hold out for final runs")
            checked: pane.dataset?.held_out === true
            onClicked: {
                const requested = checked
                checked = Qt.binding(() => pane.dataset?.held_out === true)
                pane.call("holdout", "workbench.dataset_update", {
                    dataset: pane.datasetId, expected_edit: pane.dataset.edit_token, held_out: requested
                })
            }
        }
        Caption {
            visible: !!pane.dataset?.held_out_runs
            text: qsTr("Held-out solves: %1").arg(pane.dataset?.held_out_runs ?? 0)
        }
        Caption {
            Layout.fillWidth: true
            visible: !!pane.dataset?.held_out_opened_at
            text: qsTr("Opened while held out: %1").arg(new Date(Number(pane.dataset?.held_out_opened_at ?? 0) * 1000).toLocaleString())
        }
    }
    RowLayout {
        visible: pane.renaming
        spacing: Theme.space(2)
        TextField { id: nameField; Layout.fillWidth: true; Layout.minimumWidth: 0; Layout.preferredWidth: 260; Layout.maximumWidth: 260; Accessible.name: qsTr("Dataset name"); onAccepted: if (saveName.enabled) saveName.clicked() }
        TextField { id: tagsField; Layout.fillWidth: true; Layout.minimumWidth: 0; Layout.preferredWidth: 220; Layout.maximumWidth: 220; Accessible.name: qsTr("Tags"); placeholderText: qsTr("tags, comma separated") }
        StudioButton {
            id: saveName
            enabled: !pane.conflict
            kind: "primary"
            text: qsTr("Save")
            onClicked: pane.call("renamed", "workbench.dataset_update", {
                dataset: pane.datasetId, expected_edit: pane.editingToken, name: nameField.text.trim() || pane.dataset.name,
                tags: tagsField.text.split(",").map(t => t.trim()).filter(t => t !== "")})
        }
        StudioButton { kind: "quiet"; text: qsTr("Cancel"); onClicked: { pane.renaming = false; pane.conflict = false; pane.notice = "" } }
    }
    RowLayout {
        visible: pane.conflict && pane.dataset?.edit_token !== pane.editingToken
        Caption {
            Layout.fillWidth: true
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            elide: Text.ElideNone
            text: qsTr("Currently saved: %1 · Tags: %2").arg(pane.dataset?.name ?? "").arg((pane.dataset?.tags ?? []).join(", ") || qsTr("none"))
        }
        StudioButton { text: qsTr("Use saved values"); onClicked: pane.beginRename() }
        StudioButton { text: qsTr("Keep my draft"); onClicked: { pane.editingToken = pane.dataset.edit_token; pane.conflict = false; pane.notice = "" } }
    }
    // Deleting takes the dataset's runs with it: asked once more.
    RemovalImpact { id: datasetImpact; app: pane.app; kind: "dataset"; subject: pane.confirming ? pane.datasetId : ""; onFollow: link => pane.follow(link) }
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
            Caption {
                Layout.fillWidth: true
                color: Theme.coral
                textFormat: Text.PlainText
                wrapMode: Text.WordWrap
                elide: Text.ElideNone
                text: pane.dataset?.protected_by?.length ? qsTr("Cannot delete “%1”").arg(pane.dataset.name)
                     : (pane.runCount === 0 ? qsTr("Delete the dataset “%1”?")
                     : pane.runCount === 1 ? qsTr("Delete the dataset “%1” and its 1 run?")
                     : qsTr("Delete the dataset “%2” and its %1 runs?").arg(pane.runCount)).arg(pane.dataset?.name ?? "")
                     + (pane.dataset?.children?.length ? " " + qsTr("Child datasets will lose their parent link: %1.").arg(pane.dataset.lineage.children.map(c => c.name).join(", ")) : "")
            }
            StudioButton { visible: !pane.dataset?.protected_by?.length; enabled: datasetImpact.allowed; text: qsTr("Delete"); onClicked: pane.call("deleted", "workbench.dataset_delete", {dataset: pane.datasetId, confirmed: true, impact_token: datasetImpact.token, expected_runs: pane.runCount, expected_deletion: pane.dataset.deletion_token}) }
            StudioButton { kind: "quiet"; text: qsTr("Keep it"); onClicked: pane.confirming = false }
        }
    }

    readonly property var headRevision: dataset?.revisions?.[0] ?? null
    Caption {
        Layout.fillWidth: true
        visible: !!pane.headRevision
        wrapMode: Text.WrapAnywhere
        elide: Text.ElideNone
        text: [qsTr("Input r%1").arg(pane.headRevision?.number ?? ""), pane.headRevision?.digest?.slice(0, 12),
               pane.headRevision?.check?.file].filter(Boolean).join("  ·  ")
    }
    readonly property var firstRevision: dataset?.revisions?.find(v => v.number === 1) ?? null
    // Size, origin, tags.
    Flow {
        Layout.fillWidth: true
        visible: !!pane.dataset
        spacing: Theme.space(3)
        Caption { text: pane.sizeText(pane.dataset?.size) }
        Caption {
            width: Math.min(implicitWidth, parent.width)
            wrapMode: Text.WrapAnywhere
            elide: Text.ElideNone
            text: {
                const d = pane.dataset
                if (!d) return ""
                if (d.parent_id) return (d.origin === "fill" ? qsTr("Made by %1 %2") : qsTr("Made as %1 %2")).arg(pane.madeFrom(d)).arg(d.parent_name ?? d.parent_id)
                if (pane.firstRevision?.source_dataset)
                    return qsTr("Source removed · %1").arg(pane.firstRevision.parent_label || pane.firstRevision.source_dataset)
                if (["patch", "copy", "run", "fill", "input"].includes(d.origin)) return qsTr("Earlier source unavailable")
                return qsTr("Made from %1").arg(pane.madeFrom(d))
            }
        }
        Crumb { visible: !!pane.headRevision?.source_run; text: qsTr("Source run  ›"); onClicked: pane.follow({kind: "run", id: pane.headRevision.source_run, model: pane.dataset.model}) }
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
        activeFocusOnTab: enabled
        Keys.onReturnPressed: clicked()
        Keys.onSpacePressed: clicked()
        Accessible.onPressAction: clicked()
        color: activeFocus || crumbHover.hovered ? Theme.mint : Theme.muted
        font.pixelSize: Theme.sizeUi
        textFormat: Text.PlainText
        Accessible.role: Accessible.Link
        Accessible.name: text
        HoverHandler { id: crumbHover; cursorShape: Qt.PointingHandCursor }
        TapHandler { onTapped: crumb.clicked() }
    }

    RowLayout {
        visible: !!pane.dataset
        StudioButton {
            text: pane.links ? qsTr("Hide history") : qsTr("History and uses")
            onClicked: if (pane.links) pane.links = null; else pane.related(0)
        }
        StudioButton { visible: !!pane.links && pane.offset > 0; text: qsTr("Previous"); onClicked: pane.related(pane.offset - 12) }
        StudioButton { visible: pane.links?.next != null; text: qsTr("Next"); onClicked: pane.related(pane.links.next) }
    }
    ColumnLayout {
        Layout.fillWidth: true
        visible: !!pane.links
        spacing: 0
        Repeater {
            model: pane.links?.items ?? []
            delegate: AbstractButton {
                id: link
                required property var modelData
                readonly property bool run: modelData.kind === "run"
                readonly property string title: run && modelData.name === modelData.id
                    ? modelData.profile_name ? modelData.profile_name + (modelData.profile_revision ? " v" + modelData.profile_revision : "") : modelData.optimizer ?? modelData.id
                    : modelData.name ?? modelData.id ?? ""
                readonly property string revision: modelData.number ? "r" + modelData.number
                    : modelData.kind === "problem" ? qsTr("Current link") : qsTr("Revision unknown")
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                enabled: !!modelData.available
                Accessible.name: [revision, modelData.role, title, run ? Theme.when(modelData.created_at) : "", run ? outcome.label : "", modelData.score, modelData.owner_name].filter(Boolean).join(", ")
                hoverEnabled: true
                padding: Theme.space(2)
                background: Rectangle {
                    color: link.hovered || link.activeFocus ? Theme.hover : Theme.surface
                    border.color: link.activeFocus ? Theme.mint : "transparent"
                    Rectangle { width: parent.width; height: 1; color: Theme.separator }
                }
                contentItem: RowLayout {
                    spacing: Theme.space(3)
                    Octagon { id: outcome; visible: link.run; status: link.modelData.status ?? ""; feasible: link.modelData.feasible ?? null }
                    Caption {
                        Layout.preferredWidth: Math.min(140, link.width * 0.26) - (link.run ? outcome.width + Theme.space(3) : 0)
                        wrapMode: Text.WrapAnywhere
                        elide: Text.ElideNone
                        color: link.modelData.role === "Held out" ? Theme.heldOut : Theme.muted
                        text: link.modelData.role === "evaluate" ? qsTr("Evaluation") : link.modelData.role === "solve" ? qsTr("Solve") : link.modelData.role
                    }
                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        spacing: 0
                        Caption { Layout.fillWidth: true; color: Theme.text; wrapMode: Text.WrapAnywhere; elide: Text.ElideNone; text: link.title }
                        Meta {
                            Layout.fillWidth: true
                            wrapMode: Text.WrapAnywhere
                            elide: Text.ElideNone
                            text: [link.run ? Theme.when(link.modelData.created_at) : "", link.revision, link.modelData.owner_name ?? (link.run ? qsTr("Unfiled") : ""),
                                   link.modelData.kind === "artifact" ? link.modelData.id?.slice(0, 12) : ""].filter(Boolean).join(" · ")
                        }
                    }
                    ScoreReadout { visible: link.run && !!link.modelData.score; value: link.modelData.score ?? "" }
                    Caption { visible: !link.run || !link.enabled; color: link.enabled ? Theme.mint : Theme.muted; text: link.enabled ? qsTr("Open %1 ›").arg(link.modelData.kind) : qsTr("Unavailable") }
                }
                onClicked: pane.follow(modelData)
            }
        }
    }

    // The model's own changes that made it, in words.
    Repeater {
        model: (pane.dataset?.patch ?? []).filter(p => p.op === "edit" || p.op === "fill")
        delegate: Caption {
            required property var modelData
            Layout.fillWidth: true
            text: "·  " + (modelData.op === "edit" ? modelData.summary : (modelData.item_label ?? modelData.item) + "  →  " + (modelData.value_label ?? modelData.value))
        }
    }

    Caption { id: exported; visible: text !== ""; color: Theme.mint }
    Caption { Layout.fillWidth: true; wrapMode: Text.WordWrap; elide: Text.ElideNone; color: Theme.coral; visible: pane.notice !== ""; text: pane.notice }

    Rule { visible: !!pane.dataset }
    Meta { visible: !!pane.dataset; text: qsTr("Data") }
    DataEditor {
        Layout.minimumWidth: 0
        originProblem: pane.originProblem
        Layout.fillWidth: true
        visible: !!pane.dataset
        app: pane.app
        datasetId: pane.datasetId
        datasetName: pane.dataset?.name ?? ""
        hasRuns: (pane.dataset?.runs?.length ?? 0) > 0
        onSaved: id => { if (id === pane.datasetId) pane.load(); pane.opened(id) }
    }
}
