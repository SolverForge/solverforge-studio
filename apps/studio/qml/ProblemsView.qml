pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// Problems, one Problem's work, and (with `files`) every formulation. A
// Problem owns its formulations, runs and experiments and uses shared models,
// datasets and sessions, so only the shared kinds can be added or removed.
ColumnLayout {
    id: view
    required property AppController app
    required property bool files
    property var problems: []
    property var record: null
    property var rows: []
    property var counts: ({})
    /// The formulation whose recorded versions are listed.
    property var source: null
    property string kind: files ? "formulation" : "activity"
    property bool editing: false
    property bool adding: false
    property bool confirming: false
    property string failure: ""
    property int serial: 0
    property string pending: ""
    property string operation: ""
    /// The list position to return to once the rows are back.
    property real resting: 0

    readonly property bool wide: width > 1000
    readonly property bool shared: ["model", "dataset", "session"].includes(kind)
    readonly property bool index: !files && !record
    readonly property var tabs: [
        {kind: "activity", name: qsTr("Activity")}, {kind: "formulation", name: qsTr("Formulations")},
        {kind: "run", name: qsTr("Runs")}, {kind: "experiment", name: qsTr("Experiments")},
        {kind: "model", name: qsTr("Models")}, {kind: "dataset", name: qsTr("Datasets")},
        {kind: "session", name: qsTr("Sessions")}]
    signal inspect(string resource, var entry, var problem)
    signal openFile()
    signal openProblem(string id)
    signal changed()
    /// The page is about to show another record: Back returns here.
    signal leaving()
    spacing: 0

    function tabName(tab: var): string { return tab.kind === "activity" ? tab.name : tab.name + "  " + (counts[tab.kind] ?? 0) }
    function request(op: string, args: var) {
        failure = ""
        operation = op
        pending = (files ? "files:" : "problems:") + (++serial)
        app.workbench(pending, op, JSON.stringify(args))
    }
    function refresh() {
        if (source) request("formulation.versions", {formulation: source.id})
        else if (files) request("formulation.list", {})
        else if (!record) request("problem.list", {})
        else if (kind === "activity") request("problem.activity", {problem: record.id})
        else request("problem.targets", {problem: record.id, kind: kind})
    }
    function show(tab: string, add = false) {
        kind = tab
        source = null
        adding = add
        rows = []
        resting = 0
        search.clear()
        refresh()
    }
    function browse(problem: var, tab = "activity") {
        record = problem
        editing = confirming = false
        show(tab)
    }
    function snapshot(): var { return {record, kind, source, query: search.text, y: list.contentY} }
    function restore(was: var) {
        record = was.record
        editing = confirming = false
        show(was.kind)
        source = was.source
        search.text = was.query
        resting = was.y
        refresh()
    }
    function editDefinition() {
        titleField.text = record?.name ?? ""
        definition.text = record?.definition ?? ""
        editing = true
        confirming = false
        const field = record ? definition : titleField
        field.forceActiveFocus()
    }
    function save() {
        if (titleField.text.trim() && !pending)
            request(record ? "problem.update" : "problem.create",
                    {problem: record?.id, problem_revision: record?.revision, name: titleField.text, definition: definition.text})
    }
    function openRow(row: var) {
        if (index) { leaving(); request("problem.get", {problem: row.id}) }
        else if (adding) link(row)
        else if (source) inspect("version", Object.assign({file: source.name}, row), record)
        else if (row.kind === "formulation") inspect("formulation", {name: row.name, detail: row.path}, record)
        else inspect(row.kind ?? kind, row, record)
    }
    function link(row: var) {
        resting = list.contentY
        request(row.linked ? "problem.unlink" : "problem.link", {problem: record.id, kind: kind, target: row.id})
    }
    function day(seconds: var): string {
        const date = new Date(seconds * 1000)
        const today = new Date()
        if (date.toDateString() === today.toDateString()) return qsTr("Today")
        today.setDate(today.getDate() - 1)
        return date.toDateString() === today.toDateString() ? qsTr("Yesterday") : date.toLocaleDateString(Qt.locale(), "dddd d MMMM yyyy")
    }
    function about(row: var): string {
        if (index) return row.definition.split("\n")[0]
        if (source) return row.digest.slice(0, 8)
        if (record && ["model", "dataset"].includes(kind)) {
            const label = row.model_name ?? row.detail
            const profile = row.profile_name ? row.profile_name + "  v" + row.profile_revision : ""
            return [row.linked ? qsTr("Linked") : "", row.used ? qsTr("Used in history") : "", label, profile].filter(Boolean).join("  ·  ")
        }
        if (row.model_name) return row.model_name
        if (row.kind) return row.detail
        if (kind === "formulation") return "v" + row.version + "  ·  " + row.detail
        if (kind === "model") return row.profile_name ? row.profile_name + "  v" + row.profile_revision : ""
        return row.detail ?? ""
    }
    function time(row: var): string {
        if (row.at) return Qt.formatDateTime(new Date(row.at * 1000), "hh:mm")
        return Theme.when(row.created_at ?? row.updated)
    }
    onVisibleChanged: if (visible && !editing && !pending) { resting = list.contentY; refresh() }
    Component.onCompleted: if (visible && !pending) refresh()
    Connections {
        target: view.app
        function onWorkbenchReply(tag: string, text: string) {
            if (tag !== view.pending) return
            view.pending = ""
            const reply = JSON.parse(text)
            if (!reply.ok) { view.failure = reply.error; return }
            const rows = reply.items ?? reply.versions
            if (rows) {
                for (const row of rows) if (row.at) row.day = view.day(row.at)
                view.counts = reply.counts ?? {}
                view.rows = rows
                list.forceLayout()
                list.contentY = Math.max(0, Math.min(view.resting, list.contentHeight - list.height))
                return
            }
            if (view.operation !== "problem.get") view.changed()
            if (reply.problem) view.browse(reply.problem, view.record?.id === reply.problem.id ? view.kind : "activity")
            else if (view.operation === "problem.delete") view.browse(null)
            else view.refresh()
        }
    }
    Shortcut {
        sequences: [StandardKey.Save, "Ctrl+Return"]
        enabled: view.visible && view.editing
        onActivated: view.save()
    }

    PageHeader {
        Crumb {
            text: view.files ? qsTr("Formulations") : qsTr("Problems")
            current: !view.record && !view.source && !view.editing
            onClicked: { view.editing = false; view.browse(null, view.files ? "formulation" : "activity") }
        }
        Meta { visible: !!view.record; text: "›" }
        Crumb {
            visible: !!view.record
            Layout.minimumWidth: 0
            Layout.maximumWidth: Math.max(60, view.width - 560)
            elide: Text.ElideRight
            text: view.record?.name ?? ""
            current: !view.source
            onClicked: view.show("formulation")
            HoverHandler { id: nameHover }
            ToolTip.visible: truncated && nameHover.hovered
            ToolTip.text: text
        }
        Meta { visible: !!view.record && !view.source; text: "r" + (view.record?.revision ?? "") }
        Meta { visible: !!view.source; text: "›" }
        Crumb { visible: !!view.source; Layout.minimumWidth: 0; elide: Text.ElideMiddle; text: view.source?.name ?? "" }
        Item { Layout.fillWidth: true }
        StudioButton {
            visible: (view.files || view.index) && !view.editing && !view.source
            enabled: !view.pending
            text: view.files ? qsTr("Open file…") : qsTr("New Problem")
            kind: "primary"
            onClicked: if (view.files) view.openFile(); else view.editDefinition()
        }
        StudioButton {
            visible: !!view.record && !view.editing && !view.confirming && !view.source
            enabled: !view.pending
            kind: "quiet"
            text: qsTr("Edit")
            onClicked: view.editDefinition()
        }
        StudioButton {
            visible: !!view.record && !view.editing && !view.source
            enabled: !view.pending && (!view.confirming || archiveImpact.allowed)
            text: view.confirming ? qsTr("Archive Problem") : qsTr("Archive…")
            kind: "quiet"
            onClicked: if (view.confirming) view.request("problem.delete", {problem: view.record.id, problem_revision: view.record.revision, impact_token: archiveImpact.token}); else view.confirming = true
        }
        StudioButton {
            visible: view.editing || view.confirming
            enabled: !view.pending
            text: qsTr("Cancel")
            onClicked: { view.editing = false; view.confirming = false; view.failure = "" }
        }
        StudioButton {
            visible: view.editing
            kind: "primary"
            enabled: !!titleField.text.trim() && !view.pending
            text: view.record ? qsTr("Save") : qsTr("Create")
            onClicked: view.save()
        }
    }
    RemovalImpact { id: archiveImpact; app: view.app; kind: "problem"; subject: view.confirming ? view.record?.id ?? "" : "" }
    ColumnLayout {
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.margins: Theme.space(6)
        Layout.topMargin: Theme.space(4)
        spacing: Theme.space(3)
        Caption { visible: !!text; Layout.fillWidth: true; color: Theme.coral; text: view.failure; wrapMode: Text.Wrap; elide: Text.ElideNone }
        TextField {
            id: titleField
            visible: view.editing
            Layout.fillWidth: true
            font.pixelSize: Theme.sizeTitle
            color: Theme.text
            placeholderText: qsTr("Problem name")
            Accessible.name: placeholderText
            onAccepted: view.save()
            Keys.onEscapePressed: view.editing = false
        }
        ScrollView {
            visible: view.editing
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
                KeyNavigation.priority: KeyNavigation.BeforeItem
                KeyNavigation.backtab: titleField
                Keys.onEscapePressed: view.editing = false
            }
        }
        ScrollView {
            visible: !view.editing && !view.source && !!view.record?.definition
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(view.height / 5, body.implicitHeight)
            clip: true
            TextArea {
                id: body
                text: view.record?.definition ?? ""
                readOnly: true
                selectByMouse: true
                color: Theme.text
                font.pixelSize: Theme.sizeBody
                textFormat: TextEdit.PlainText
                wrapMode: TextEdit.Wrap
                leftPadding: 0
                background: null
            }
        }
        // What the Problem owns, then what it uses.
        RowLayout {
            visible: view.wide && !!view.record && !view.editing && !view.source
            Layout.fillWidth: true
            spacing: 0
            Repeater {
                model: view.tabs
                delegate: StudioButton {
                    id: tabButton
                    required property var modelData
                    required property int index
                    Layout.leftMargin: index === 4 ? Theme.space(6) : 0
                    text: view.tabName(modelData)
                    kind: "quiet"
                    Accessible.role: Accessible.PageTab
                    Accessible.selected: modelData.kind === view.kind
                    onClicked: view.show(modelData.kind)
                    Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 2; color: Theme.mint; visible: tabButton.modelData.kind === view.kind }
                }
            }
            Item { Layout.fillWidth: true }
        }
        RowLayout {
            visible: !view.editing && !view.source
            Layout.fillWidth: true
            ComboBox {
                visible: !view.wide && !!view.record
                Accessible.name: qsTr("Section")
                model: view.tabs.map(t => view.tabName(t))
                currentIndex: view.tabs.findIndex(t => t.kind === view.kind)
                onActivated: index => {
                    view.show(view.tabs[index].kind)
                    currentIndex = Qt.binding(() => view.tabs.findIndex(t => t.kind === view.kind))
                }
            }
            SearchField {
                id: search
                Layout.fillWidth: true
                Layout.minimumWidth: 80
                placeholderText: view.adding ? qsTr("Find one to use") : qsTr("Search")
                Accessible.name: placeholderText
                sequences: JSON.parse(view.app.keymap || "{}")["page.search"] ?? []
            }
            ProblemFilter { id: owner; visible: view.files; problems: view.problems }
            StudioButton {
                visible: !!view.record && view.shared
                text: view.adding ? qsTr("Done") : view.kind === "model" ? qsTr("Use model…") : view.kind === "dataset" ? qsTr("Use dataset…") : qsTr("Add session…")
                onClicked: { view.show(view.kind, !view.adding); search.forceActiveFocus() }
            }
            StudioButton {
                visible: !!view.record && !view.adding && ["model", "session", "experiment", "formulation"].includes(view.kind)
                kind: view.shared ? "secondary" : "primary"
                text: view.kind === "model" ? qsTr("Register…") : view.kind === "experiment" ? qsTr("New experiment") : view.kind === "session" ? qsTr("New session") : qsTr("Import…")
                onClicked: view.inspect(view.kind, null, view.record)
            }
        }
        ListView {
            id: list
            visible: !view.editing
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            activeFocusOnTab: true
            keyNavigationEnabled: true
            boundsBehavior: Flickable.StopAtBounds
            model: view.rows.filter(r => (!view.record || !view.shared || view.source || r.linked !== view.adding || (!view.adding && r.used)) && (!view.files || view.source || owner.accepts(r))
                                    && (view.source || [r.name, view.about(r), r.id].join(" ").toLowerCase().includes(search.text.trim().toLowerCase())))
            Keys.onReturnPressed: if (!view.pending && currentIndex >= 0) view.openRow(model[currentIndex])
            Keys.onEnterPressed: if (!view.pending && currentIndex >= 0) view.openRow(model[currentIndex])
            ScrollBar.vertical: ScrollBar {}
            section.property: view.kind === "activity" && view.record && !view.source ? "day" : ""
            section.delegate: Item {
                required property string section
                width: ListView.view.width
                height: 36
                Meta { anchors.left: parent.left; anchors.leftMargin: Theme.space(3); anchors.bottom: parent.bottom; anchors.bottomMargin: 6; text: parent.section }
            }
            Vacancy {
                anchors.fill: parent
                visible: !list.count && !view.failure && !view.pending
                readonly property var starts: search.text || owner.value ? [] : view.index ? [{text: qsTr("New Problem"), kind: "primary", run: () => view.editDefinition()}]
                    : view.files ? [{text: qsTr("Open file…"), kind: "primary", run: () => view.openFile()}]
                    : view.kind === "activity" ? [{text: qsTr("Import formulation…"), kind: "primary", run: () => view.inspect("formulation", null, view.record)},
                                                  {text: qsTr("Use model…"), run: () => view.show("model", true)},
                                                  {text: qsTr("Use dataset…"), run: () => view.show("dataset", true)}]
                    : view.kind === "run" ? [{text: qsTr("Choose model"), kind: "primary", run: () => view.show("model", !view.counts.model)}] : []
                title: search.text || owner.value ? qsTr("No matches") : view.index ? qsTr("Problems") : view.adding ? qsTr("Nothing left to add")
                       : view.kind === "activity" ? view.record?.name ?? "" : view.tabs.find(t => t.kind === view.kind).name
                actions: starts
                onTriggered: index => starts[index].run()
            }
            delegate: Rectangle {
                id: row
                required property var modelData
                required property int index
                readonly property bool lit: entry.hovered || (list.activeFocus && list.currentIndex === index)
                width: list.width
                height: 48
                color: lit ? Theme.hover : "transparent"
                border.color: entry.visualFocus || (list.activeFocus && list.currentIndex === index) ? Theme.mint : "transparent"
                Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Theme.separator }
                AbstractButton {
                    id: entry
                    anchors.left: parent.left
                    anchors.right: actions.left
                    height: parent.height
                    focusPolicy: Qt.NoFocus
                    text: [view.source ? "v" + row.modelData.version : row.modelData.operation ? row.modelData.name + "  ·  " + row.modelData.operation : row.modelData.name || row.modelData.id,
                           view.about(row.modelData), row.modelData.status ?? ""].filter(Boolean).join(", ")
                    ToolTip.visible: hovered && (title.truncated || about.truncated)
                    ToolTip.text: text
                    ToolTip.delay: 600
                    onClicked: { list.currentIndex = row.index; view.openRow(row.modelData) }
                    contentItem: RowLayout {
                        spacing: Theme.space(4)
                        Meta {
                            Layout.leftMargin: Theme.space(3)
                            Layout.preferredWidth: 96
                            visible: !!row.modelData.kind && view.width > 700
                            text: ({run: qsTr("Run"), experiment: qsTr("Experiment"), formulation: qsTr("Formulation")})[row.modelData.kind] ?? ""
                        }
                        Text {
                            id: title
                            Layout.leftMargin: row.modelData.kind && view.width > 700 ? 0 : Theme.space(3)
                            // A share of the page, so columns line up whatever a row's actions are.
                            Layout.preferredWidth: list.width * (view.index ? 0.28 : 0.36)
                            color: Theme.text
                            font.pixelSize: Theme.sizeUi
                            font.weight: Font.Medium
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            text: view.source ? "v" + row.modelData.version : row.modelData.operation ? row.modelData.name + "  ·  " + row.modelData.operation : row.modelData.name || row.modelData.id
                        }
                        Text {
                            id: about
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            color: Theme.muted
                            font.pixelSize: Theme.sizeMeta
                            textFormat: Text.PlainText
                            elide: view.kind === "formulation" ? Text.ElideMiddle : Text.ElideRight
                            text: view.about(row.modelData)
                        }
                        Text {
                            visible: !!row.modelData.status && view.width > 560
                            Layout.preferredWidth: 84
                            color: ["queued", "solving"].includes(row.modelData.status) ? Theme.amber : ["completed", "incomplete"].includes(row.modelData.status) ? Theme.muted : Theme.coral
                            font.pixelSize: Theme.sizeMeta
                            text: row.modelData.status ?? ""
                        }
                        Meta {
                            visible: !!text
                            Layout.rightMargin: Theme.space(3)
                            font.family: view.app.monoFamily
                            text: view.time(row.modelData)
                        }
                    }
                }
                RowLayout {
                    id: actions
                    anchors.right: parent.right
                    anchors.rightMargin: Theme.space(2)
                    height: parent.height
                    Crumb {
                        visible: view.files && !view.source && !!row.modelData.problem
                        Layout.preferredWidth: 200
                        leftPadding: Theme.space(3)
                        current: false
                        elide: Text.ElideRight
                        text: row.modelData.problem_name ?? ""
                        onClicked: view.openProblem(row.modelData.problem)
                    }
                    ProblemPicker {
                        visible: view.files && !view.source && !row.modelData.problem
                        Layout.preferredWidth: 200
                        app: view.app
                        problems: view.problems
                        filing: ({op: "formulation.link", args: {directory: row.modelData.directory ?? "", file: row.modelData.name ?? ""}})
                        onChosen: view.refresh()
                    }
                    StudioButton {
                        visible: view.kind === "formulation" && !view.source && (row.modelData.version ?? 0) > 0
                        kind: "quiet"
                        text: qsTr("Versions")
                        Accessible.name: qsTr("Versions of %1").arg(row.modelData.name)
                        onClicked: { view.leaving(); view.source = row.modelData; view.rows = []; view.resting = 0; view.refresh() }
                    }
                    StudioButton {
                        visible: view.kind === "model" && (row.modelData.profile_latest ?? 0) > (row.modelData.profile_revision ?? 0)
                        text: qsTr("Use v%1").arg(row.modelData.profile_latest ?? "")
                        Accessible.name: qsTr("Use version %1 of %2").arg(row.modelData.profile_latest ?? "").arg(row.modelData.profile_name ?? "")
                        onClicked: view.request("problem.prefer", {problem: view.record.id, model: row.modelData.id, profile: row.modelData.profile})
                    }
                    StudioButton {
                        visible: !!view.record && view.shared && !view.source
                        enabled: !view.pending
                        text: row.modelData.linked ? qsTr("Remove") : qsTr("Use")
                        Accessible.name: text + " " + row.modelData.name
                        kind: "quiet"
                        onClicked: view.link(row.modelData)
                    }
                }
            }
        }
    }
}
