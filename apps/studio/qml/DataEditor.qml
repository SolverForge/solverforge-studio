pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// A dataset's records, table by table. The service reads the
// tables, addresses each row and words each cell; this shows them, opens
// a row for editing and stages changes as JSON Patch against the plan as
// stored. Saving makes a child dataset, or changes this one in place while
// no run has used it. The model reads the change before anything is saved.
ColumnLayout {
    id: editor

    required property AppController app
    required property string datasetId
    required property string datasetName
    required property bool hasRuns
    /// A save made a new dataset (or changed this one): its id.
    signal saved(string id)

    property var tables: []
    property var table: null
    property var rows: []
    property int total: 0
    property var choices: ({})
    property string tab: ""
    property string query: ""
    property string open: ""
    /// Staged changes by JSON Patch path: {path, had, value, words}.
    property var staged: ({})
    property string notice: ""
    property string rowRevision: ""
    property bool stale: false
    property bool saving: false
    enabled: !saving
    readonly property var changes: Object.values(staged)
    readonly property var openRow: table?.single ? (rows[0] ?? null) : rows.find(r => r.address === open) ?? null

    property var originProblem: ({})
    function call(tag: string, op: string, args: var) {
        if (op === "workbench.dataset_patch") args = Object.assign({}, args, originProblem)
        app.workbench("editor:" + tag, op, JSON.stringify(args))
    }
    property int generation: 0
    function load() {
        if (stale || saving) return
        ++generation
        if (!datasetId) return
        notice = ""
        call("table:" + generation, "workbench.dataset_table", {dataset: datasetId, table: tab, query: query})
    }
    function words(column: var, value: var): string {
        if (value === undefined || value === null || value === "")
            return qsTr("not set")
        if (typeof value === "boolean")
            return value ? qsTr("yes") : qsTr("no")
        return typeof value === "object" ? JSON.stringify(value) : String(value)
    }
    function stage(row: var, column: var, value: var) {
        if (stale || saving) return
        const path = row.address + "/" + column.name
        const had = row.fields[column.name] !== undefined
        const same = JSON.stringify(value) === JSON.stringify(row.fields[column.name])
        const next = Object.assign({}, staged)
        if (same || (!had && value === undefined))
            delete next[path]
        else
            next[path] = {
                path: path, had: had, value: value,
                words: (table.single ? table.label : row.title) + ": " + (column.label ?? column.name).toLowerCase()
                       + " " + words(column, value)
            }
        staged = next
    }
    /// A row's fields with its staged changes over them.
    function withStaged(row: var): var {
        const record = Object.assign({}, row?.fields ?? {})
        if (!row)
            return record
        const prefix = row.address + "/"
        for (const change of changes) {
            if (change.path.startsWith(prefix))
                record[change.path.slice(prefix.length)] = change.value
        }
        return record
    }
    function operations(): var {
        return changes.map(c => c.value === undefined ? {op: "remove", path: c.path}
                                                    : {op: c.had ? "replace" : "add", path: c.path, value: c.value})
    }
    function save(inPlace: bool) {
        notice = ""
        const args = {dataset: datasetId, operations: operations(), expected_revision: rowRevision}
        if (inPlace)
            args.in_place = true
        else
            args.name = newName.text.trim() || qsTr("%1, edited").arg(datasetName)
        saving = true
        ++generation
        call("saved:" + generation, "workbench.dataset_patch", args)
    }

    function reloadRows() {
        staged = {}
        stale = false
        rowRevision = ""
        rows = []
        open = ""
        load()
    }
    onDatasetIdChanged: { saving = false; query = ""; tab = ""; tables = []; table = null; reloadRows() }
    Component.onCompleted: load()

    Connections {
        target: editor.app
        function onWorkbenchReply(tag: string, text: string) {
            if (tag !== "editor:table:" + editor.generation && tag !== "editor:saved:" + editor.generation)
                return
            editor.saving = false
            const reply = JSON.parse(text)
            if (reply.ok !== true) {
                editor.stale = reply.code === "stale"
                editor.notice = reply.error ?? qsTr("The service did not answer")
                return
            }
            switch (tag) {
            case "editor:table:" + editor.generation:
                if (editor.changes.length && editor.rowRevision !== reply.revision) {
                    editor.stale = true
                    editor.notice = qsTr("Dataset changed. Your edits are still shown against the previous version.")
                    return
                }
                editor.rowRevision = reply.revision ?? ""
                editor.tables = reply.tables
                editor.table = reply.table
                editor.rows = reply.rows
                editor.total = reply.total
                editor.choices = reply.choices
                if (reply.table)
                    editor.tab = reply.table.id
                break
            case "editor:saved:" + editor.generation:
                editor.staged = {}
                editor.saved(reply.dataset.id)
                if (reply.dataset.id === editor.datasetId)
                    editor.reloadRows()
                break
            }
        }
    }

    spacing: Theme.space(2)

    Caption {
        visible: editor.tables.length === 0
        Layout.fillWidth: true
        wrapMode: Text.WordWrap
        elide: Text.ElideNone
        text: qsTr("No record lists to edit. Export, edit the JSON, import as a new dataset.")
    }

    // One tab per table, with how many rows it has.
    Flow {
        Layout.fillWidth: true
        spacing: Theme.space(1)
        Repeater {
            model: editor.tables
            delegate: Rectangle {
                id: tabItem
                required property var modelData
                readonly property bool current: editor.tab === modelData.id
                implicitWidth: tabText.implicitWidth + Theme.space(5)
                implicitHeight: 30
                color: current ? Theme.raised : tabHover.hovered ? Theme.hover : "transparent"
                Accessible.role: Accessible.PageTab
                Accessible.name: modelData.label
                Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 2; color: Theme.mint; visible: tabItem.current }
                HoverHandler { id: tabHover; cursorShape: Qt.PointingHandCursor }
                activeFocusOnTab: true
                border.width: activeFocus ? 1 : 0
                border.color: Theme.mint
                function selectTable() {
                    editor.tab = modelData.id
                    editor.query = ""
                    editor.open = ""
                    grid.contentX = 0
                    editor.load()
                }
                Keys.onReturnPressed: selectTable()
                Keys.onSpacePressed: selectTable()
                Accessible.onPressAction: selectTable()
                TapHandler { onTapped: tabItem.selectTable() }
                Text {
                    id: tabText
                    anchors.centerIn: parent
                    color: tabItem.current ? Theme.text : Theme.muted
                    font.pixelSize: Theme.sizeUi
                    textFormat: Text.PlainText
                    text: tabItem.modelData.label + "  " + tabItem.modelData.count
                }
            }
        }
    }

    TextField {
        Layout.preferredWidth: 320
        visible: !!editor.table && !editor.table.single
        placeholderText: qsTr("Search %1").arg((editor.table?.label ?? "").toLowerCase())
        Accessible.name: qsTr("Search rows")
        text: editor.query
        onTextEdited: { editor.query = text; searchDelay.restart() }
        Timer { id: searchDelay; interval: 180; onTriggered: editor.load() }
    }

    Caption { Layout.fillWidth: true; wrapMode: Text.WordWrap; elide: Text.ElideNone; color: Theme.coral; visible: editor.notice !== ""; text: editor.notice }
    // What is staged, and how to keep it.
    Rectangle {
        Layout.fillWidth: true
        visible: editor.changes.length > 0
        implicitHeight: pending.implicitHeight + Theme.space(6)
        color: Theme.surface
        border.color: Theme.mint
        ColumnLayout {
            id: pending
            anchors.fill: parent
            anchors.margins: Theme.space(3)
            spacing: Theme.space(1)
            Text {
                color: Theme.text
                font.pixelSize: Theme.sizeUi
                font.weight: Font.DemiBold
                text: editor.changes.length === 1 ? qsTr("1 change not saved") : qsTr("%1 changes not saved").arg(editor.changes.length)
            }
            Repeater {
                model: editor.changes
                delegate: Caption { required property var modelData; Layout.fillWidth: true; text: "·  " + modelData.words }
            }
            RowLayout {
                spacing: Theme.space(2)
                TextField {
                    id: newName
                    Layout.preferredWidth: 240
                    Accessible.name: qsTr("Name of the new dataset")
                    placeholderText: qsTr("%1, edited").arg(editor.datasetName)
                }
                StudioButton { kind: "primary"; enabled: !editor.stale; text: qsTr("Save as a new dataset"); onClicked: editor.save(false) }
                StudioButton {
                    text: qsTr("Save here")
                    enabled: !editor.hasRuns && !editor.stale
                    ToolTip.visible: hovered && editor.hasRuns
                    ToolTip.text: qsTr("Runs used this dataset as it is; save the change as a new one.")
                    onClicked: editor.save(true)
                }
                StudioButton { kind: "quiet"; text: editor.stale ? qsTr("Discard and reload") : qsTr("Discard"); onClicked: editor.reloadRows() }
            }
            Meta { text: qsTr("Saved only if the model reads it.") }
        }
    }
    // The open row: every column with its editor; what the solver wrote
    // is shown as it stands, never edited.
    Rectangle {
        Layout.fillWidth: true
        visible: !!editor.openRow
        implicitHeight: openColumn.implicitHeight + Theme.space(6)
        color: Theme.surface
        border.color: Theme.separator
        ColumnLayout {
            id: openColumn
            anchors.fill: parent
            anchors.margins: Theme.space(3)
            spacing: Theme.space(2)
            RowLayout {
                Layout.fillWidth: true
                Text {
                    Layout.fillWidth: true
                    color: Theme.text
                    font.pixelSize: Theme.sizeUi
                    font.weight: Font.DemiBold
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    text: editor.table?.single ? editor.table.label : (editor.openRow?.title ?? "")
                }
                StudioButton { visible: !editor.table?.single; kind: "quiet"; text: qsTr("Close"); onClicked: editor.open = "" }
            }
            Repeater {
                model: editor.openRow ? (editor.table?.columns ?? []) : []
                delegate: RowLayout {
                    id: column
                    required property var modelData
                    readonly property string path: (editor.openRow?.address ?? "") + "/" + modelData.name
                    readonly property var record: editor.withStaged(editor.openRow)
                    visible: !modelData.when || modelData.when.values.includes(record[modelData.when.field])
                    Layout.fillWidth: true
                    spacing: Theme.space(3)
                    Text {
                        Layout.preferredWidth: 150
                        Layout.alignment: Qt.AlignTop
                        Layout.topMargin: 8
                        color: editor.staged[column.path] ? Theme.mint : Theme.muted
                        font.pixelSize: Theme.sizeUi
                        elide: Text.ElideRight
                        textFormat: Text.PlainText
                        text: column.modelData.label ?? column.modelData.name
                    }
                    Caption {
                        visible: column.modelData.read_only === true
                        Layout.fillWidth: true
                        wrapMode: Text.WrapAnywhere
                        elide: Text.ElideNone
                        text: editor.openRow?.texts?.[column.modelData.name] ?? "—"
                    }
                    FieldEditor {
                        visible: column.modelData.read_only !== true
                        Layout.fillWidth: true
                        param: column.modelData
                        choices: editor.choices
                        changed: !!editor.staged[column.path]
                        value: column.record[column.modelData.name]
                        onEdited: v => editor.stage(editor.openRow, column.modelData,
                                                    column.modelData.reference && v === "" ? undefined : v)
                    }
                }
            }
        }
    }

    // The grid: each row's name, its parent, and the next five columns.
    ScrollBar {
        id: columns
        Layout.fillWidth: true
        visible: grid.visible && size < 1
        orientation: Qt.Horizontal
        policy: ScrollBar.AlwaysOn
        Accessible.name: qsTr("Scroll data columns")
        size: grid.visibleArea.widthRatio
        position: grid.visibleArea.xPosition
        onPositionChanged: if (pressed) grid.contentX = position * grid.contentWidth
    }
    Flickable {
        id: grid
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        visible: !!editor.table && !editor.table.single
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        flickableDirection: Flickable.HorizontalFlick
        implicitHeight: records.implicitHeight
        contentHeight: records.implicitHeight
        contentWidth: Math.max(width, records.implicitWidth)
        Keys.onLeftPressed: contentX = Math.max(0, contentX - 150)
        Keys.onRightPressed: contentX = Math.min(contentWidth - width, contentX + 150)
        ColumnLayout {
            id: records
            width: grid.contentWidth
            spacing: 0
            RowLayout {
                Layout.fillWidth: true
                Layout.preferredHeight: 28
                spacing: Theme.space(3)
                Meta { Layout.preferredWidth: 200; leftPadding: Theme.space(2); text: editor.table?.title_label ?? "" }
                Meta { Layout.preferredWidth: 140; visible: !!editor.table?.parent_label; text: qsTr("Of") }
                Repeater {
                    model: editor.table?.shown ?? []
                    delegate: Meta { required property string modelData; Layout.preferredWidth: 150; text: modelData }
                }
                Item { Layout.fillWidth: true }
            }
            Rule {}
            Caption { visible: editor.rows.length === 0; Layout.margins: Theme.space(2); text: qsTr("No %1.").arg((editor.table?.label ?? "").toLowerCase()) }
            Repeater {
                model: editor.rows
                delegate: Rectangle {
                    id: line
                    required property var modelData
                    readonly property bool isOpen: editor.open === modelData.address
                    readonly property bool touched: editor.changes.some(c => c.path.startsWith(modelData.address + "/"))
                    Layout.fillWidth: true
                    implicitHeight: 32
                    color: isOpen ? Theme.raised : activeFocus || lineHover.hovered ? Theme.hover : "transparent"
                    Accessible.role: Accessible.Button
                    Accessible.name: modelData.title
                    Rectangle { width: 2; height: parent.height; color: Theme.mint; visible: line.isOpen }
                    Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Theme.separator }
                    HoverHandler { id: lineHover; cursorShape: Qt.PointingHandCursor }
                    function toggle() { editor.open = isOpen ? "" : modelData.address }
                    activeFocusOnTab: true
                    Keys.onReturnPressed: toggle()
                    Keys.onSpacePressed: toggle()
                    Accessible.onPressAction: toggle()
                    TapHandler { onTapped: line.toggle() }
                    Keys.forwardTo: [lineMenu]
                    ContextArea {
                        id: lineMenu
                        actions: at => {
                            // The value under the pointer, or the record's name.
                            const value = at.x < 0 ? "" : (values.childAt(at.x, values.height / 2) as Text)?.text ?? ""
                            const words = value || line.modelData.title
                            return [{text: line.isOpen ? qsTr("Close") : qsTr("Edit"), icon: "pencil", sequence: "Return", run: () => line.toggle()}, "-",
                                    {text: qsTr("Copy “%1”").arg(words), icon: "copy", run: () => editor.app.copyText(words)}]
                        }
                        onOpening: line.forceActiveFocus()
                    }
                    RowLayout {
                        id: values
                        anchors.fill: parent
                        spacing: Theme.space(3)
                        Text {
                            Layout.preferredWidth: 200
                            leftPadding: Theme.space(2)
                            color: Theme.text
                            font.pixelSize: Theme.sizeUi
                            font.weight: line.isOpen ? Font.DemiBold : Font.Normal
                            elide: Text.ElideRight
                            textFormat: Text.PlainText
                            text: line.modelData.title + (line.touched ? "  •" : "")
                        }
                        Caption { Layout.preferredWidth: 140; visible: !!editor.table?.parent_label; text: line.modelData.parent ?? "" }
                        Repeater {
                            model: line.modelData.cells
                            delegate: Caption { required property string modelData; Layout.preferredWidth: 150; text: modelData }
                        }
                        Item { Layout.fillWidth: true }
                    }
                }
            }
            Meta {
                visible: editor.total > editor.rows.length
                Layout.topMargin: Theme.space(1)
                text: qsTr("%1 of %2 rows").arg(editor.rows.length).arg(editor.total)
            }
        }
    }
}
