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
    function snapshot(): var { return {record, kind, source, query: search.text, selected: table.selected, y: table.contentY} }
    function restore(was: var) {
        record = was.record
        editing = confirming = false
        show(was.kind)
        source = was.source
        search.text = was.query
        table.selected = was.selected ?? ""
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
    /// What to do with a Problem once it has been read.
    property string intent: ""
    function readFor(id: string, purpose: string) {
        leaving()
        intent = purpose
        request("problem.get", {problem: id})
    }
    function showVersions(file: var) {
        leaving()
        source = file
        rows = []
        resting = 0
        refresh()
    }
    function useLatest(row: var) { request("problem.prefer", {problem: record.id, model: row.id, profile: row.profile}) }
    /// What the picked row is: the lists mix kinds, and versions have their own.
    readonly property string sort: !picked ? "" : source ? "version" : index ? "problem" : kind === "activity" ? picked.kind ?? "" : kind
    /// What the picked row offers, shared by the toolbar, its menu and keys.
    readonly property var act: {
        const r = picked, sort = view.sort, idle = !pending
        const folder = sort === "formulation" ? r?.path || r?.detail || "" : ""
        const compose = args => inspect("compose", args, index ? r : record)
        return {
            open: {text: qsTr("Open"), icon: "maximize-2", sequence: "Return", applies: !!r && !adding, enabled: idle, run: () => table.activated(r)},
            begin: {text: qsTr("New run"), icon: "play", applies: ["problem", "model", "dataset"].includes(sort),
                    run: () => compose(sort === "model" ? {model: r.id} : sort === "dataset" ? {dataset: r.id} : {})},
            repeat: {text: qsTr("Repeat"), icon: "copy", applies: sort === "run", run: () => compose({from_run: r.id})},
            edit: {text: qsTr("Edit"), icon: "pencil", sequence: "F2", applies: sort === "problem", enabled: idle, run: () => readFor(r.id, "edit")},
            versions: {text: qsTr("Versions"), icon: "history", applies: sort === "formulation" && kind === "formulation" && (r?.version ?? 0) > 0, run: () => showVersions(r)},
            owner: {text: qsTr("Open Problem"), icon: "folder", applies: files && !!r?.problem, run: () => openProblem(r.problem)},
            file: {text: qsTr("File in Problem…"), icon: "folder", applies: files && !source && !!r && !r.problem, run: () => filing.ask()},
            reveal: {text: Qt.platform.os === "wasm" ? qsTr("Download project copy…") : qsTr("Show folder"), icon: "folder-open", applies: folder !== "", run: () => app.openFolder(folder)},
            latest: {text: qsTr("Use v%1").arg(r?.profile_latest ?? ""), icon: "star", applies: sort === "model" && (r?.profile_latest ?? 0) > (r?.profile_revision ?? 0), enabled: idle, run: () => useLatest(r)},
            link: {text: r?.linked ? qsTr("Unlink") : qsTr("Link"), icon: r?.linked ? "unlink" : "link", applies: !!record && shared && !!r, enabled: idle, run: () => link(r)},
            copy: {text: sort === "version" ? qsTr("Copy SHA-256") : qsTr("Copy ID"), icon: "copy", sequence: "Ctrl+C", run: () => app.copyText(sort === "version" ? r.digest : r.id)},
            remove: {text: qsTr("Archive…"), icon: "archive", sequence: "Del", danger: true, applies: sort === "problem", enabled: idle, run: () => readFor(r.id, "archive")}
        }
    }
    function openRow(row: var) {
        if (index) { leaving(); request("problem.get", {problem: row.id}) }
        else if (adding) link(row)
        else if (source) inspect("version", Object.assign({file: source.name}, row), record)
        else if (row.kind === "formulation") inspect("formulation", {name: row.name, detail: row.path}, record)
        else inspect(kind === "activity" ? row.kind : kind, row, record)
    }
    function link(row: var) {
        resting = table.contentY
        request(row.linked ? "problem.unlink" : "problem.link", {problem: record.id, kind: kind, target: row.id})
    }
    readonly property var picked: table.row
    readonly property var found: rows.filter(r => (!record || !shared || source || r.linked !== adding || (!adding && r.used)) && (!files || source || owner.accepts(r))
        && (source || [r.name, r.model_name, r.detail, r.definition, r.profile_name, r.id].filter(Boolean).join(" ").toLowerCase().includes(search.text.trim().toLowerCase())))
    readonly property var columns: {
        const name = title => ({key: "name", title, width: 190, fill: true})
        const model = {key: "model_name", title: qsTr("Model"), width: 190, quiet: true}
        const link = {key: "link", title: qsTr("Link"), width: 150, quiet: true}
        const also = {key: "alsoNames", title: qsTr("Also in"), width: 200, quiet: true}
        const score = {key: "score", title: qsTr("Score"), width: 280, kind: "score"}
        const profile = {key: "profile_name", title: qsTr("Profile"), width: 160, quiet: true, above: 860}
        const mark = {key: "mark", title: "", width: 40, kind: "state"}
        const time = title => ({key: "time", title, width: 130, end: true, quiet: true, sort: r => Number(r.at ?? r.created_at ?? r.updated ?? 0)})
        if (source) return [name(qsTr("Version")), {key: "digest", title: qsTr("Content"), width: 180, kind: "digest"}, time(qsTr("Recorded"))]
        if (index) return [{key: "name", title: qsTr("Problem"), width: width > 1100 ? 360 : 240}, {key: "about", title: qsTr("Definition"), width: 200, fill: true, quiet: true}, time(qsTr("Changed"))]
        switch (kind) {
        case "activity": return [mark, name(qsTr("Work")), {key: "sort", title: qsTr("Kind"), width: 120, quiet: true, above: 780}, Object.assign({}, profile, {above: 940}), score, time(qsTr("Started"))]
        case "run": return [mark, name(qsTr("Input")), Object.assign({above: 1060}, model), profile, score, time(qsTr("Started"))]
        case "experiment": return [name(qsTr("Experiment")), model]
        case "model": return [name(qsTr("Model")), {key: "profile_name", title: qsTr("Preferred profile"), width: 190, quiet: true, above: 750}, link, also]
        case "dataset": return [name(qsTr("Dataset")), Object.assign({above: 750}, model), link, also]
        case "session": return [name(qsTr("Session")), {key: "detail", title: qsTr("Harness"), width: 160, quiet: true}]
        }
        const file = [name(qsTr("File")), {key: "detail", title: qsTr("Directory"), width: 300, quiet: true, above: 780}, {key: "revised", title: qsTr("Version"), width: 90, end: true, mono: true, sort: r => r.version ?? 0}]
        return files ? file.concat([{key: "problem_name", title: qsTr("Problem"), width: 180, quiet: true}]) : file
    }
    readonly property var kinds: ({run: qsTr("Run"), experiment: qsTr("Experiment"), formulation: qsTr("Formulation")})
    function entry(r: var): var {
        const work = ["run", "activity"].includes(kind) && !source && !index
        // An experiment has no outcome of its own, only runs still going or failed.
        const plain = r.kind === "experiment" && !["queued", "solving", "failed"].includes(r.status)
        return Object.assign({}, r, {
            id: r.id ?? r.digest,
            name: source ? "v" + r.version : r.name || r.id,
            about: (r.definition ?? "").split("\n")[0],
            mark: work && r.status && !plain ? r.status : "",
            sort: kinds[r.kind] ?? "",
            score: r.score ?? "",
            revised: r.version ? "v" + r.version : "",
            link: [r.linked ? qsTr("Linked") : "", r.used ? qsTr("Used") : ""].filter(Boolean).join("  ·  "),
            alsoNames: (r.also ?? []).map(p => p.name).join(", "),
            time: Theme.when(r.at ?? r.created_at ?? r.updated),
            tails: {name: r.operation === "evaluate" ? qsTr("Evaluate") : plain && String(r.status).includes("failed") ? r.status : "",
                    profile_name: r.profile_revision ? "v" + r.profile_revision : ""}
        })
    }
    onVisibleChanged: if (visible && !editing && !pending) { resting = table.contentY; refresh() }
    Component.onCompleted: if (visible && !pending) refresh()
    Connections {
        target: view.app
        function onWorkbenchReply(tag: string, text: string) {
            if (tag !== view.pending) return
            view.pending = ""
            const reply = JSON.parse(text)
            const purpose = view.intent
            view.intent = ""
            if (!reply.ok) { view.failure = reply.error; return }
            const rows = reply.items ?? reply.versions
            if (rows) {
                view.counts = reply.counts ?? {}
                view.rows = rows
                table.place(view.resting)
                return
            }
            if (view.operation !== "problem.get") view.changed()
            // Back from a new Problem returns to the list it was added to.
            if (view.operation === "problem.create" && view.visible) view.leaving()
            if (reply.problem) view.browse(reply.problem, view.record?.id === reply.problem.id ? view.kind : "activity")
            else if (view.operation === "problem.delete") view.browse(null)
            else view.refresh()
            if (purpose === "edit" && reply.problem) view.editDefinition()
            else if (purpose === "archive" && reply.problem) view.confirming = true
        }
    }
    readonly property var searchKeys: JSON.parse(view.app.keymap || "{}")["page.search"] ?? []
    Shortcut {
        sequences: view.searchKeys
        enabled: search.visible && !(view.Window.activeFocusItem instanceof TextInput) && !(view.Window.activeFocusItem instanceof TextEdit)
        onActivated: search.forceActiveFocus()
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
                results: table
                Layout.fillWidth: true
                Layout.minimumWidth: 80
                placeholderText: view.adding ? qsTr("Find one to use") : qsTr("Search")
                Accessible.name: placeholderText
                sequences: view.searchKeys
            }
            ProblemFilter { id: owner; visible: view.files; problems: view.problems }
            StudioButton {
                visible: view.act.versions.applies
                text: view.act.versions.text
                onClicked: view.act.versions.run()
            }
            StudioButton { visible: view.act.owner.applies; text: view.act.owner.text; onClicked: view.act.owner.run() }
            ProblemPicker {
                id: filing
                visible: view.act.file.applies
                Layout.fillWidth: false
                Layout.preferredWidth: 200
                app: view.app
                problems: view.problems
                filing: ({op: "formulation.link", args: {directory: view.picked?.directory ?? "", file: view.picked?.name ?? ""}})
                onChosen: view.refresh()
            }
            StudioButton {
                visible: view.act.latest.applies
                text: view.act.latest.text
                Accessible.name: qsTr("Use version %1 of %2").arg(view.picked?.profile_latest ?? "").arg(view.picked?.profile_name ?? "")
                onClicked: view.act.latest.run()
            }
            StudioButton {
                visible: view.act.link.applies
                enabled: view.act.link.enabled
                text: view.act.link.text
                Accessible.name: text + " " + (view.picked?.name ?? "")
                onClicked: view.act.link.run()
            }
            StudioButton {
                visible: !!view.record && ["activity", "run"].includes(view.kind) && table.rows.length > 0
                kind: "primary"
                text: qsTr("New run")
                onClicked: view.inspect("run", null, view.record)
            }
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
        Item {
            visible: !view.editing
            Layout.fillWidth: true
            Layout.fillHeight: true
            RecordTable {
                id: table
                anchors.fill: parent
                visible: rows.length > 0
                name: view.source ? qsTr("Versions") : view.index ? qsTr("Problems") : view.tabs.find(t => t.kind === view.kind).name
                settled: !view.pending
                columns: view.columns
                rows: view.found.map(r => view.entry(r))
                actions: [view.act.open, view.act.begin, view.act.repeat, "-", view.act.edit, view.act.versions, view.act.latest, view.act.link, "-",
                          view.act.owner, view.act.file, view.act.reveal, view.act.copy, "-", view.act.remove]
                onActivated: row => { if (!view.pending) view.openRow(view.found.find(r => (r.id ?? r.digest) === row.id)) }
            }
            Vacancy {
                anchors.fill: parent
                visible: !table.rows.length && !view.failure && !view.pending
                readonly property var starts: search.text || owner.value ? [] : view.index ? [{text: qsTr("New Problem"), kind: "primary", run: () => view.editDefinition()}]
                    : view.files ? [{text: qsTr("Open file…"), kind: "primary", run: () => view.openFile()}]
                    : view.kind === "activity" ? [{text: qsTr("New run"), kind: "primary", run: () => view.inspect("run", null, view.record)},
                                                  {text: qsTr("Import formulation…"), run: () => view.inspect("formulation", null, view.record)},
                                                  {text: qsTr("Use dataset…"), run: () => view.show("dataset", true)}]
                    : view.kind === "run" ? [{text: qsTr("New run"), kind: "primary", run: () => view.inspect("run", null, view.record)}] : []
                title: search.text || owner.value ? qsTr("No matches") : view.index ? qsTr("Problems") : view.adding ? qsTr("Nothing left to add")
                       : view.kind === "activity" ? view.record?.name ?? "" : view.tabs.find(t => t.kind === view.kind).name
                actions: starts
                onTriggered: index => starts[index].run()
            }
        }
    }
}
