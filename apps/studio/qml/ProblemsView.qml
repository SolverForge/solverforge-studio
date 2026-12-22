pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

ColumnLayout {
    id: view
    required property AppController app
    required property bool files
    property var record: null
    property var rows: []
    property var counts: ({})
    readonly property var labels: [qsTr("Models"), qsTr("Datasets"), qsTr("Formulations"), qsTr("Runs"), qsTr("Experiments"), qsTr("Sessions"), qsTr("Artifacts"), qsTr("Directories")]
    readonly property bool wide: width > 1180
    function categoryName(i: int): string { return labels[i] + "  " + (counts[kinds[i]] ?? 0) }
    function chooseCategory(i: int) {
        category.currentIndex = i
        rows = []
        adding = false
        search.clear()
        refresh()
    }
    property bool editing: false
    property bool adding: false
    property bool confirming: false
    property string failure: ""
    property int serial: 0
    property string pending: ""
    property string operation: ""
    readonly property var kinds: ["model", "dataset", "formulation", "run", "experiment", "session", "artifact", "directory"]
    readonly property string kind: files ? "formulation" : kinds[category.currentIndex] ?? "model"
    signal inspect(string resource, var entry, var problem)
    signal openFile()
    signal changed()
    spacing: 0

    function request(op: string, args: var) {
        failure = ""
        operation = op
        pending = (files ? "files:" : "problems:") + (++serial)
        app.workbench(pending, op, JSON.stringify(args))
    }
    function refresh() {
        if (files) request("formulation.list", {})
        else if (record) request("problem.targets", {problem: record.id, kind: kind})
        else request("problem.list", {})
    }
    function browse(problem: var) {
        record = problem
        editing = adding = confirming = false
        category.currentIndex = 0
        search.clear()
        rows = []
        refresh()
    }
    function editDefinition() {
        titleField.text = record?.name ?? ""
        definition.text = record?.definition ?? ""
        editing = true
        confirming = false
        titleField.forceActiveFocus()
    }
    function openRow(row: var) {
        if (!record && !files) request("problem.get", {problem: row.id})
        else if (adding && !files) link(row)
        else inspect(kind, row, files ? null : record)
    }
    function link(row: var) {
        request(row.linked ? "problem.unlink" : "problem.link", {problem: record.id, kind: kind, target: row.id})
    }
    onVisibleChanged: if (visible && !editing && !pending) refresh()
    Component.onCompleted: if (visible && !pending) refresh()
    Connections {
        target: view.app
        function onWorkbenchReply(tag: string, text: string) {
            if (tag !== view.pending) return
            view.pending = ""
            const reply = JSON.parse(text)
            if (!reply.ok) { view.failure = reply.error; return }
            if (reply.items) { view.rows = reply.items; view.counts = reply.counts ?? {}; return }
            if (view.operation !== "problem.get") view.changed()
            if (reply.problem || view.operation === "problem.delete") view.browse(reply.problem ?? null)
            else view.refresh()
        }
    }
    PageHeader {
        Crumb {
            text: view.files ? qsTr("Formulations") : qsTr("Problems")
            current: view.files || !view.record || !!view.pending || view.editing
            onClicked: view.browse(null)
        }
        Meta { visible: !view.files && !!view.record; text: "›" }
        Crumb {
            visible: !view.files && !!view.record
            Layout.minimumWidth: 0
            Layout.maximumWidth: Math.max(60, view.width - 500)
            elide: Text.ElideRight
            text: view.record?.name ?? ""
            HoverHandler { id: nameHover }
            ToolTip.visible: truncated && nameHover.hovered
            ToolTip.text: text
        }
        Meta { visible: !view.files && !!view.record; text: "r" + (view.record?.revision ?? "") }
        Item { Layout.fillWidth: true }
        StudioButton {
            visible: view.files || (!view.editing && !view.confirming)
            enabled: !view.pending
            text: view.files ? qsTr("Open file…") : view.record ? qsTr("Edit definition") : qsTr("New problem")
            kind: view.record && !view.files ? "quiet" : "primary"
            onClicked: if (view.files) view.openFile(); else view.editDefinition()
        }
        StudioButton {
            visible: !view.files && !!view.record && !view.editing
            enabled: !view.pending
            text: view.confirming ? qsTr("Confirm delete") : qsTr("Delete…")
            kind: "quiet"
            onClicked: if (view.confirming) view.request("problem.delete", {problem:view.record.id, problem_revision:view.record.revision}); else view.confirming = true
        }
        StudioButton {
            visible: !view.files && (view.editing || view.confirming)
            enabled: !view.pending
            text: qsTr("Cancel")
            onClicked: { view.editing = false; view.confirming = false; view.failure = "" }
        }
        StudioButton {
            visible: !view.files && view.editing
            kind: "primary"
            enabled: !!titleField.text.trim() && !view.pending
            text: view.record ? qsTr("Save") : qsTr("Create")
            onClicked: view.request(view.record ? "problem.update" : "problem.create", {problem:view.record?.id, problem_revision:view.record?.revision, name:titleField.text, definition:definition.text})
        }
    }
    ColumnLayout {
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.margins: Theme.space(6)
        spacing: Theme.space(3)
        Caption { visible: !!text; Layout.fillWidth: true; color: Theme.coral; text: view.failure; wrapMode: Text.Wrap }
        TextField {
            id: titleField
            visible: view.editing && !view.files
            Layout.fillWidth: true
            font.pixelSize: Theme.sizeTitle
            color: Theme.text
            placeholderText: qsTr("Problem name")
            Accessible.name: placeholderText
            onAccepted: definition.forceActiveFocus()
        }
        ScrollView {
            visible: view.editing && !view.files
            Layout.fillWidth: true
            Layout.fillHeight: true
            TextArea {
                id: definition
                color: Theme.text
                placeholderText: qsTr("Definition")
                Accessible.name: placeholderText
                textFormat: TextEdit.PlainText
                wrapMode: TextEdit.Wrap
                font.pixelSize: Theme.sizeUi
            }
        }
        ScrollView {
            visible: !view.files && !view.editing && !!view.record?.definition
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(view.height / 4, body.implicitHeight)
            clip: true
            TextArea {
                id: body
                text: view.record?.definition ?? ""
                readOnly: true
                selectByMouse: true
                color: Theme.text
                textFormat: TextEdit.PlainText
                wrapMode: TextEdit.Wrap
                background: null
            }
        }
        RowLayout {
            visible: view.wide && !view.files && !!view.record && !view.editing
            Layout.fillWidth: true
            spacing: 0
            Repeater {
                model: view.kinds.length
                delegate: StudioButton {
                    id: tabButton
                    required property int index
                    Layout.fillWidth: true
                    enabled: !view.pending
                    text: view.categoryName(index)
                    kind: "quiet"
                    onClicked: view.chooseCategory(index)
                    Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 2; color: Theme.mint; visible: tabButton.index === category.currentIndex }
                }
            }
        }
        RowLayout {
            visible: view.files || !view.editing
            Layout.fillWidth: true
            ComboBox {
                id: category
                visible: !view.wide && !view.files && !!view.record
                enabled: !view.pending
                Accessible.name: qsTr("Resources")
                model: view.labels
                onActivated: index => view.chooseCategory(index)
            }
            SearchField {
                id: search
                Layout.fillWidth: true
                Layout.minimumWidth: 80
                placeholderText: qsTr("Search…")
                Accessible.name: placeholderText
                sequences: JSON.parse(view.app.keymap || "{}")["page.search"] ?? []
            }
            StudioButton {
                visible: !view.files && !!view.record
                text: view.adding ? qsTr("Done") : qsTr("Add existing…")
                onClicked: { view.adding = !view.adding; search.clear(); search.forceActiveFocus() }
            }
            StudioButton {
                visible: !view.files && !!view.record && ["model", "session", "experiment", "formulation"].includes(view.kind)
                text: view.kind === "model" ? qsTr("Register…") : view.kind === "experiment" ? qsTr("New experiment") : view.kind === "session" ? qsTr("New session") : qsTr("Open file…")
                onClicked: view.inspect(view.kind, null, view.record)
            }
        }
        ListView {
            id: list
            visible: view.files || !view.editing
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            reuseItems: true
            activeFocusOnTab: true
            model: view.rows.filter(r => (view.files || !view.record || r.linked !== view.adding) && [r.name,r.detail,r.id].join(" ").toLowerCase().includes(search.text.trim().toLowerCase()))
            Keys.onReturnPressed: if (!view.pending && currentIndex >= 0) view.openRow(model[currentIndex])
            ScrollBar.vertical: ScrollBar {}
            Caption { anchors.centerIn: parent; visible: !list.count && !view.failure; text: view.pending ? qsTr("Loading…") : search.text ? qsTr("No matches") : view.files ? qsTr("No formulations") : !view.record ? qsTr("No problems") : view.adding ? qsTr("None available") : qsTr("None linked") }
            delegate: RowLayout {
                id: row
                required property var modelData
                required property int index
                width: list.width - 14
                height: 48
                AbstractButton {
                    id: entry
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    hoverEnabled: true
                    enabled: !view.pending
                    text: row.modelData.operation ? [row.modelData.name, row.modelData.operation, Theme.when(row.modelData.created_at)].join("  ·  ") : row.modelData.name || row.modelData.id
                    ToolTip.visible: hovered || visualFocus
                    ToolTip.text: [text, row.modelData.id].join("\n")
                    Accessible.name: text
                    onClicked: view.openRow(row.modelData)
                    background: Rectangle { color: entry.hovered || entry.visualFocus || (list.activeFocus && list.currentIndex === row.index) ? Theme.hover : "transparent" }
                    contentItem: RowLayout {
                        Caption { Layout.fillWidth: true; Layout.minimumWidth: 0; color: Theme.text; text: entry.text; elide: Text.ElideMiddle }
                        Meta { Layout.maximumWidth: entry.width * 0.55; elide: Text.ElideMiddle; text: row.modelData.detail ?? ("r" + row.modelData.revision) }
                    }
                }
                StudioButton {
                    visible: !view.files && !!view.record
                    enabled: !view.pending
                    text: row.modelData.linked ? qsTr("Remove") : qsTr("Add")
                    kind: "quiet"
                    onClicked: view.link(row.modelData)
                }
            }
        }
    }
}
