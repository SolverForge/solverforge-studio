pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import ai.solverforge.studio

// Workbench models (PLAN §5, S04): the vendored engine's stock models, their
// demo datasets, background solves with live score history, cancel, rename,
// explain and export. Every state change comes from a service reply.
Item {
    id: view
    required property AppController app
    property var models: []
    property string modelId: ""
    property var card: null
    property string datasetId: ""
    property var roads: null
    property var runs: []
    property string runId: ""
    property var run: null
    property var status: null
    property string notice: ""
    /// Runs ticked for comparison, and the comparison when one is open.
    property var picked: []
    property var comparison: null
    property var trends: null
    /// The run's explanation: one constraint's matches, or an entity's.
    property var explained: null
    /// Which rail place opened the view: models, datasets, profiles or runs.
    property string place: "models"
    /// The right-hand pane when no run is open: the dataset, or "profiles".
    property string pane: ""
    property bool removing
    readonly property bool live: (everyRun ? allRuns : runs).some(r => r.status === "queued" || r.status === "solving")
    /// The list searches: models, a model's datasets and its runs.
    property string modelQuery: ""
    property string datasetQuery: ""
    property string runQuery: ""
    /// Every run of the project, for Runs with no model open.
    property var records: []
    readonly property bool profiles: place === "profiles"
    readonly property bool listing: profiles || place === "datasets"
    readonly property var shownRecords: found(records, recordSearch.text, item => [item.name, item.model_name, item.detail])
    property var allRuns: []
    property string allRunQuery: ""
    readonly property bool everyRun: place === "runs" && modelId === ""
    readonly property var shownAllRuns: found(allRuns, allRunQuery, r => [
        (r.dataset_name ?? "") + " " + (r.label || r.kind),
        (models.find(m => m.id === r.model)?.name ?? r.model) + " " + r.status, r.score ?? ""])
    readonly property var shownModels: found(models, modelQuery, m => [m.name, m.summary ?? "", m.source ?? ""])
    readonly property var shownDatasets: found(card?.datasets ?? [], datasetQuery,
                                              d => [d.name, (d.tags ?? []).join(" "), d.origin ?? ""])
    readonly property var shownRuns: found(runs, runQuery, r => [r.label || r.kind, r.status, r.score ?? ""])
    /// Asks Main to show another rail place ("g" then a letter).
    signal navigate(string section)
    signal networkSettings()

    /// `items` that match every term of `query`, best first; all of them,
    /// in order, when it is empty (the desktop search's rules).
    function found(items: var, query: string, words: var): var {
        if (!query.trim())
            return items
        const keyed = items.map((item, i) => {
            const [title, group, detail] = words(item)
            return {title: title, group: group, detail: detail, i: i}
        })
        return JSON.parse(app.search(query, JSON.stringify(keyed))).map(hit => items[hit.item.i])
    }
    /// Whether a text field has the keyboard: single-key actions wait.
    readonly property bool typing: {
        const focused = Window.activeFocusItem
        return !!focused && (focused instanceof TextInput || focused instanceof TextEdit)
    }
    function focusSearch() {
        const field = modelId ? datasetSearch : everyRun ? allRunSearch : listing ? recordSearch : modelSearch
        field.grab()
    }

    function call(tag: string, op: string, args: var) { app.workbench(tag, op, JSON.stringify(args)) }
    function refresh() {
        call("status", "workbench.status", {})
        if (everyRun)
            call("allRuns", "workbench.runs", {})
        if (modelId !== "")
            call("runs", "workbench.runs", {model: modelId})
        if (runId !== "")
            call("run", "workbench.run", {run: runId, max_matches: 3})
    }
    function openModel(id: string) {
        runs = []
        profileEditor.selected = Qt.binding(() => view.card?.default_profile ?? "")
        modelId = id
        pane = ""
        removing = false
        card = null
        datasetId = ""
        roads = null
        runId = ""
        run = null
        picked = []
        comparison = null
        explained = null
        if (place === "profiles")
            pane = "profiles"
        call("model", "workbench.model", {model: id})
        call("runs", "workbench.runs", {model: id})
    }
    function openDataset(id: string) {
        if (datasetId !== id) { freeze.clear(); resetLimits() }
        datasetId = id
        roads = null
        if (id !== "")
            call("roads", "workbench.roads", {dataset: id})
    }
    /// Back to the dataset: no run or comparison open.
    function showDataset(id: string) {
        runId = ""
        run = null
        comparison = null
        explained = null
        pane = ""
        openDataset(id)
    }
    function reloadModel() { call("model", "workbench.model", {model: modelId}) }
    // A destination always opens its index, including a second click from a detail.
    function arrive() {
        if (inspector.visible) inspector.close()
        if (modelId) {
            freeze.clear()
            resetLimits()
        }
        modelId = ""
        card = null
        runs = []
        showDataset("")
        picked = []
        trends = null
        notice = ""
        records = []
        recordSearch.text = ""
        modelSearch.text = ""
        allRunSearch.text = ""
        call("models", "workbench.models", listing ? {list: place} : {})
        if (everyRun) call("allRuns", "workbench.runs", {})
    }
    PlanInspector {
        id: inspector
        app: view.app
        card: view.card
        record: view.run
        onCreated: id => { view.showDataset(id); view.reloadModel() }
    }
    function inspect(op: string) {
        if (runId && run?.id === runId)
            inspector.inspect(run.dataset, runId, run.label || run.dataset_name, op)
        else if (!runId && datasetId)
            inspector.inspect(datasetId, "", card.datasets.find(d => d.id === datasetId)?.name ?? card.name, op)
    }
    // The page's own keys while no field has focus (the plugin's
    // PAGE_KEYS), as Settings → Keyboard binds them: search, import, solve,
    // replan, and the go-to chords.
    readonly property var keymap: JSON.parse(app.keymap || "{}")
    Shortcut { sequences: view.keymap["page.search"] ?? []; enabled: view.visible && !view.typing && !inspector.visible; onActivated: view.focusSearch() }
    Shortcut { sequences: view.keymap["page.import"] ?? []; enabled: view.visible && !view.typing && !inspector.visible && view.modelId !== ""; onActivated: uploadDialog.open() }
    Shortcut {
        sequences: view.keymap["page.solve"] ?? []
        enabled: view.visible && !view.typing && !inspector.visible && view.runId === "" && view.datasetId !== "" && !!view.roads && !view.roads.needs_permission
        onActivated: view.start(true)
    }
    Shortcut { sequences: view.keymap["page.replan"] ?? []; enabled: view.visible && !view.typing && planButton.enabled && planButton.visible && !inspector.visible; onActivated: view.inspect("edits") }
    Shortcut { sequences: view.keymap["go.dataset"] ?? []; enabled: view.visible && !view.typing && view.modelId !== ""; onActivated: view.showDataset(view.datasetId) }
    Shortcut { sequences: view.keymap["go.datasets"] ?? []; enabled: view.visible && !view.typing; onActivated: view.navigate("datasets") }
    Shortcut { sequences: view.keymap["go.runs"] ?? []; enabled: view.visible && !view.typing; onActivated: view.navigate("runs") }
    Shortcut { sequences: view.keymap["go.profiles"] ?? []; enabled: view.visible && !view.typing; onActivated: view.navigate("profiles") }
    Shortcut {
        sequences: view.keymap["go.models"] ?? []
        enabled: view.visible && !view.typing
        onActivated: {
            view.modelId = ""
            view.navigate("models")
        }
    }
    function resetLimits() {
        limit.clear()
        idleLimit.clear()
        priority.value = 5
        profileChoice.currentIndex = 0
    }
    function start(solving: bool) {
        notice = ""
        const args = {dataset: datasetId}
        if (freeze.visible && freeze.text.trim()) {
            const until = freeze.text.trim().replace(/^[0-9]{4}-[0-9]{2}-[0-9]{2}[tT ]([0-9]{2}):?([0-9]{2})$/, (all, hour, minute) => all.slice(0, 10) + "T" + hour + ":" + minute)
            args.overrides = {solve: {freeze_before: until}}
        }
        if (solving) {
            if ((limit.text && !limit.acceptableInput) || (idleLimit.text && !idleLimit.acceptableInput)) {
                notice = qsTr("Enter positive whole seconds or leave the limit blank.")
                return
            }
            const solve = args.overrides?.solve ?? {}
            if (limit.text) solve.seconds = Number(limit.text)
            if (idleLimit.text) solve.unimproved_seconds = Number(idleLimit.text)
            args.overrides = {solve: solve}
            args.priority = priority.value
            if (profileChoice.currentIndex > 0)
                args.profile = card.profiles[profileChoice.currentIndex - 1].id
        }
        call("started", solving ? "workbench.solve" : "workbench.evaluate", args)
    }
    function openRun(id: string) {
        if (id !== runId) {
            explained = null
            run = null
        }
        comparison = null
        pane = ""
        runId = id
        call("run", "workbench.run", {run: id, max_matches: 3})
    }
    function pick(id: string) {
        picked = picked.includes(id) ? picked.filter(p => p !== id) : picked.concat([id])
    }
    function compare() {
        call("compared", "workbench.compare", {runs: picked})
    }
    function explain(args: var) {
        call("explained", "workbench.explain", Object.assign({run: runId, limit: 20}, args))
    }
    function fail(reply: var) { notice = reply.error ?? qsTr("The service did not answer") }

    Component.onCompleted: {
        arrive()
        call("status", "workbench.status", {})
    }

    Connections {
        target: view.app
        function onWorkbenchReply(tag: string, text: string) {
            // Panes and popups answer their own tagged replies.
            if (tag.includes(":"))
                return
            const reply = JSON.parse(text)
            if (reply.ok !== true) {
                view.fail(reply)
                return
            }
            switch (tag) {
            case "models":
                view.models = reply.models
                if (reply.list === view.place) view.records = reply.records
                break
            case "trends": if (reply.model_id === view.modelId) view.trends = reply; break
            case "status": view.status = reply.status; break
            case "model":
                if (reply.model.id !== view.modelId) return
                view.card = reply.model
                if (view.datasetId === "" && reply.model.datasets.length > 0)
                    view.openDataset(reply.model.datasets[0].id)
                break
            case "roads": if (reply.roads.dataset === view.datasetId) view.roads = reply.roads; break
            case "allRuns": view.allRuns = reply.runs; break
            case "runs":
                if (view.pane === "trends" && reply.runs.some(r => (r.status === "completed" || r.status === "incomplete") && !view.runs.some(old => old.id === r.id && old.status === r.status)))
                    view.call("trends", "workbench.trends", {model: view.modelId})
                view.runs = reply.runs
                if (view.place === "runs" && !view.pane && view.runId === "" && reply.runs.length > 0 && !view.comparison)
                    view.openRun(reply.runs[0].id)
                break
            case "run":
                if (reply.run.id === view.runId) {
                    view.run = reply.run
                    if (view.datasetId !== reply.run.dataset) view.openDataset(reply.run.dataset)
                }
                break
            case "started":
                if (reply.run.dataset !== view.datasetId) return
                if (reply.run.kind === "solve") view.resetLimits()
                view.openRun(reply.run.id)
                view.refresh()
                break
            case "changed": view.refresh(); break
            case "exported": view.notice = qsTr("Exported to %1").arg(reply.path); break
            case "compared": view.comparison = reply; break
            case "explained": view.explained = reply; break
            case "uploaded": view.reloadModel(); view.showDataset(reply.dataset.id); break
            case "removed": view.modelId = ""; view.call("models", "workbench.models", {}); break
            }
        }
    }

    Timer {
        // An external client can enqueue work while this list is idle.
        readonly property bool activeRun: view.live || view.run?.status === "solving" || view.run?.status === "queued"
        interval: activeRun ? 1000 : 5000
        repeat: true
        running: view.visible && (activeRun || view.everyRun)
        onTriggered: view.refresh()
    }

    FileDialog {
        id: uploadDialog
        fileMode: FileDialog.OpenFile
        nameFilters: [qsTr("JSON (*.json)")]
        title: qsTr("Import a dataset")
        onAccepted: view.call("uploaded", "workbench.dataset_create",
                              {model: view.modelId, path: decodeURIComponent(selectedFile.toString().replace(/^file:\/\//, ""))})
    }
    RegisterPopup {
        id: registerPopup
        app: view.app
        onRegistered: model => {
            view.call("models", "workbench.models", {})
            if (view.modelId === model)
                view.reloadModel()
        }
    }
    ImportPopup {
        id: importPopup
        app: view.app
        onImported: view.call("models", "workbench.models", {})
    }

    FileDialog {
        id: exportDialog
        fileMode: FileDialog.SaveFile
        nameFilters: [qsTr("JSON (*.json)")]
        title: qsTr("Export solved plan")
        onAccepted: {
            const path = decodeURIComponent(selectedFile.toString().replace(/^file:\/\//, ""))
            view.call("exported", "workbench.export", {run: view.runId, path: path})
        }
    }

    component Row2: Rectangle {
        id: row2
        property bool selected
        property alias title: titleText.text
        property alias detail: detailText.text
        property color tone: Theme.text
        property bool pickable
        property bool picked
        signal clicked
        signal pickToggled
        Layout.fillWidth: true
        implicitHeight: 52
        color: selected ? Theme.raised : hover.hovered ? Theme.hover : "transparent"
        Accessible.role: Accessible.Button
        // Tab reaches each row; Enter or Space opens it, as a click does.
        activeFocusOnTab: true
        Keys.onReturnPressed: row2.clicked()
        Keys.onEnterPressed: row2.clicked()
        Keys.onSpacePressed: row2.clicked()
        border.color: activeFocus ? Theme.mint : "transparent"
        Rectangle { width: 2; height: parent.height; color: Theme.mint; visible: row2.selected }
        Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Theme.separator }
        Accessible.name: titleText.text
        HoverHandler { id: hover }
        // One handler: a tap on the tick's strip picks, anywhere else opens.
        TapHandler {
            onTapped: point => {
                row2.forceActiveFocus()
                if (row2.pickable && point.position.x > row2.width - 40) row2.pickToggled()
                else row2.clicked()
            }
        }
        Column {
            anchors.verticalCenter: parent.verticalCenter
            x: Theme.space(3)
            width: parent.width - Theme.space(6) - (row2.pickable ? 28 : 0)
            spacing: 2
            Text { id: titleText; width: parent.width; color: row2.tone; font.pixelSize: Theme.sizeUi; elide: Text.ElideRight; textFormat: Text.PlainText }
            Text { id: detailText; width: parent.width; color: Theme.faint; font.pixelSize: Theme.sizeMeta; elide: Text.ElideRight; textFormat: Text.PlainText }
        }
        // A square tick: picks the row for comparison.
        Rectangle {
            anchors.right: parent.right
            anchors.rightMargin: Theme.space(3)
            anchors.verticalCenter: parent.verticalCenter
            width: 14
            height: 14
            visible: row2.pickable
            color: row2.picked ? Theme.mint : "transparent"
            border.color: row2.picked ? Theme.mint : Theme.faint
            border.width: 1
            Accessible.role: Accessible.CheckBox
            Accessible.checked: row2.picked
            Accessible.name: qsTr("Compare %1").arg(titleText.text)
        }
    }

    function tone(status: string): color {
        return status === "completed" ? Theme.mint
             : status === "solving" || status === "queued" ? Theme.amber
             : status === "incomplete" ? Theme.blue : Theme.coral
    }
    function count(n: int, one: string, many: string): string { return n + " " + (n === 1 ? one : many) }
    function seconds(ms: var): string { return ms === null || ms === undefined ? "" : (ms / 1000).toFixed(1) + " s" }

    component Crumb: Text {
        id: crumb
        signal clicked
        property bool current
        color: current ? Theme.text : crumbHover.hovered ? Theme.mint : Theme.muted
        font.pixelSize: Theme.sizeUi
        textFormat: Text.PlainText
        Accessible.role: current ? Accessible.StaticText : Accessible.Link
        Accessible.name: text
        HoverHandler { id: crumbHover; enabled: !crumb.current; cursorShape: Qt.PointingHandCursor }
        TapHandler { enabled: !crumb.current; onTapped: crumb.clicked() }
    }
    /// A search over a list: "N of M" while searching, Escape clears.
    component ListSearch: RowLayout {
        id: search
        property alias text: searchField.text
        property int shown
        property int total
        property string noun
        property string nouns
        function grab() { searchField.forceActiveFocus() }
        Layout.fillWidth: true
        spacing: Theme.space(2)
        TextField {
            id: searchField
            Layout.fillWidth: true
            placeholderText: qsTr("Search %1  ( / )").arg(search.nouns)
            Accessible.name: qsTr("Search %1").arg(search.nouns)
            Keys.onEscapePressed: event => {
                if (text === "") { event.accepted = false; return }
                clear()
            }
        }
        Meta {
            text: searchField.text.trim() ? qsTr("%1 of %2").arg(search.shown).arg(search.total)
                                         : view.count(search.total, search.noun, search.nouns)
        }
    }
    component Cell: Text {
        Layout.preferredWidth: 140
        color: Theme.muted
        font.pixelSize: Theme.sizeUi
        textFormat: Text.PlainText
        elide: Text.ElideRight
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // Where the view is: Models › a model › a run.
        RowLayout {
            Layout.fillWidth: true
            Layout.preferredHeight: Theme.headerHeight
            Layout.leftMargin: Theme.space(6)
            Layout.rightMargin: Theme.space(6)
            spacing: Theme.space(2)
            Crumb {
                text: view.place === "runs" ? qsTr("Runs") : view.profiles ? qsTr("Profiles") : view.listing ? qsTr("Datasets") : qsTr("Models")
                current: view.modelId === ""
                onClicked: view.arrive()
            }
            Meta { text: "›"; visible: view.modelId !== "" }
            Crumb {
                text: view.card?.name ?? ""
                visible: view.modelId !== ""
                current: view.runId === "" && !view.comparison
                onClicked: view.showDataset(view.datasetId)
            }
            Meta { text: "›"; visible: view.runId !== "" || !!view.comparison }
            Crumb {
                text: view.comparison ? qsTr("Comparison")
                      : view.run ? (view.run.label ?? qsTr("Run of %1").arg(Theme.when(view.run.created_at))) : ""
                visible: view.runId !== "" || !!view.comparison
                current: true
            }
            Item { Layout.fillWidth: true }
            StudioButton {
                id: planButton
                visible: !!view.modelId && !!view.card && !view.pane && !view.comparison && (!!view.runId || !!view.datasetId)
                enabled: view.runId ? view.run?.id === view.runId && !!view.run?.plan_digest : !!view.roads && !view.roads.needs_permission
                text: qsTr("Inspect plan")
                onClicked: view.inspect("view")
            }
            StudioButton {
                visible: view.modelId === "" && view.place === "models"
                kind: "quiet"
                text: qsTr("Register a project…")
                onClicked: { registerPopup.path = ""; registerPopup.modelId = ""; registerPopup.open() }
            }
            StudioButton {
                visible: view.modelId === "" && view.place === "models"
                kind: "quiet"
                text: qsTr("Import earlier work…")
                onClicked: importPopup.open()
            }
            Meta {
                text: view.status ? qsTr("Engine %1  ·  %2 solving  ·  %3 queued  ·  %4")
                                    .arg(view.status.engine.version).arg(view.status.solving)
                                    .arg(view.status.queued).arg(view.count(view.status.parallel_solves, qsTr("slot"), qsTr("slots"))) : ""
            }
        }
        Rule {}

        // The catalog: every model in one table.
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.leftMargin: Theme.space(6)
            Layout.rightMargin: Theme.space(6)
            visible: view.modelId === ""
            spacing: 0
            ListSearch {
                id: recordSearch
                Layout.topMargin: Theme.space(3)
                visible: view.listing
                noun: view.profiles ? qsTr("profile") : qsTr("dataset")
                nouns: view.profiles ? qsTr("profiles") : qsTr("datasets")
                shown: view.shownRecords.length
                total: view.records.length
            }
            Caption {
                Layout.topMargin: Theme.space(3)
                visible: view.listing && !view.shownRecords.length
                text: view.records.length ? qsTr("No matches. Try a model name or clear the search.")
                    : view.profiles ? qsTr("Register a model to start with its standard settings.")
                                    : qsTr("Open a model to import a dataset or create an example.")
            }
            ListView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                visible: view.listing
                clip: true
                model: view.shownRecords
                ScrollBar.vertical: ScrollBar {}
                delegate: Row2 {
                    required property var modelData
                    width: ListView.view.width
                    title: modelData.name + (modelData.is_default ? qsTr("  ·  Default") : "")
                    detail: modelData.model_name + "  ·  " + Theme.when(modelData.time) + (modelData.detail ? "  ·  " + modelData.detail : "")
                    onClicked: {
                        view.openModel(modelData.model_id)
                        if (view.profiles) profileEditor.selected = modelData.id
                        else view.showDataset(modelData.id)
                    }
                }
            }
            // Runs with no model open: every run of the project.
            ListSearch {
                id: allRunSearch
                Layout.topMargin: Theme.space(3)
                visible: view.everyRun
                noun: qsTr("run")
                nouns: qsTr("runs")
                shown: view.shownAllRuns.length
                total: view.allRuns.length
                onTextChanged: view.allRunQuery = text
            }
            Caption {
                Layout.topMargin: Theme.space(3)
                visible: view.everyRun && view.allRuns.length === 0
                text: qsTr("No runs yet. Solve a dataset from a model.")
            }
            Caption {
                Layout.topMargin: Theme.space(3)
                visible: view.everyRun && view.allRuns.length > 0 && view.shownAllRuns.length === 0
                text: qsTr("No run matches “%1”.").arg(view.allRunQuery.trim())
            }
            ScrollView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                visible: view.everyRun
                contentWidth: availableWidth
                clip: true
                ColumnLayout {
                    width: parent.width
                    spacing: 0
                    Repeater {
                        model: view.everyRun ? view.shownAllRuns : []
                        delegate: Row2 {
                            required property var modelData
                            tone: view.tone(modelData.status)
                            title: (modelData.dataset_name ?? qsTr("Dataset")) + "  ·  " + (modelData.label || modelData.kind) + "  ·  " + modelData.status
                            detail: (view.models.find(m => m.id === modelData.model)?.name ?? modelData.model) + "  ·  "
                                    + (modelData.score ?? "") + (modelData.elapsed_ms ? "  ·  " + view.seconds(modelData.elapsed_ms) : "")
                            onClicked: {
                                view.openModel(modelData.model)
                                view.openRun(modelData.id)
                            }
                        }
                    }
                }
            }
            ListSearch {
                id: modelSearch
                visible: view.place === "models"
                Layout.topMargin: Theme.space(3)
                noun: qsTr("model")
                nouns: qsTr("models")
                shown: view.shownModels.length
                total: view.models.length
                onTextChanged: view.modelQuery = text
            }
            RowLayout {
                Layout.fillWidth: true
                Layout.preferredHeight: 36
                visible: view.place === "models"
                spacing: Theme.space(4)
                Meta { Layout.fillWidth: true; leftPadding: Theme.space(3); text: qsTr("Model") }
                Meta { Layout.preferredWidth: 220; text: qsTr("Constraints  hard / medium / soft") }
                Meta { Layout.preferredWidth: 80; text: qsTr("Datasets") }
                Meta { Layout.preferredWidth: 240; text: qsTr("Latest solve") }
            }
            Rule { visible: view.place === "models" }
            Caption {
                Layout.topMargin: Theme.space(3)
                visible: view.place === "models" && view.models.length > 0 && view.shownModels.length === 0
                text: qsTr("No model matches “%1”.").arg(view.modelQuery.trim())
            }
            Repeater {
                model: view.place === "models" ? view.shownModels : []
                delegate: Rectangle {
                    id: modelRow
                    required property var modelData
                    Layout.fillWidth: true
                    implicitHeight: 52
                    color: rowHover.hovered ? Theme.hover : "transparent"
                    activeFocusOnTab: true
                    border.color: activeFocus ? Theme.mint : "transparent"
                    Keys.onReturnPressed: view.openModel(modelRow.modelData.id)
                    Keys.onEnterPressed: view.openModel(modelRow.modelData.id)
                    Keys.onSpacePressed: view.openModel(modelRow.modelData.id)
                    Accessible.role: Accessible.Button
                    Accessible.name: modelData.name
                    HoverHandler { id: rowHover; cursorShape: Qt.PointingHandCursor }
                    TapHandler { onTapped: view.openModel(modelRow.modelData.id) }
                    Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Theme.separator }
                    RowLayout {
                        anchors.fill: parent
                        spacing: Theme.space(4)
                        Column {
                            Layout.fillWidth: true
                            leftPadding: Theme.space(3)
                            spacing: 2
                            Text { width: parent.width - Theme.space(3); color: Theme.text; font.pixelSize: Theme.sizeUi; elide: Text.ElideRight; textFormat: Text.PlainText; text: modelRow.modelData.name }
                            Text { width: parent.width - Theme.space(3); color: Theme.faint; font.pixelSize: Theme.sizeMeta; elide: Text.ElideRight; textFormat: Text.PlainText; text: modelRow.modelData.summary ?? "" }
                        }
                        Cell {
                            Layout.preferredWidth: 220
                            font.family: view.app.monoFamily
                            text: modelRow.modelData.constraints + "   " + modelRow.modelData.levels.hard + " / "
                                  + modelRow.modelData.levels.medium + " / " + modelRow.modelData.levels.soft
                        }
                        Cell { Layout.preferredWidth: 80; text: modelRow.modelData.datasets }
                        Cell {
                            Layout.preferredWidth: 240
                            font.family: view.app.monoFamily
                            text: modelRow.modelData.latest_run?.score ?? "—"
                        }
                    }
                }
            }
            Item { Layout.fillHeight: true; visible: view.place === "models" }
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: view.modelId !== ""
            spacing: 0

            // Model, datasets and runs.
            ScrollView {
                Layout.fillHeight: true
                Layout.preferredWidth: 380
                contentWidth: availableWidth
                clip: true
                ColumnLayout {
                    width: parent.width
                    spacing: Theme.space(2)
                    Item { Layout.preferredHeight: Theme.space(2) }
                    Caption {
                        Layout.margins: Theme.space(4)
                        visible: !view.card
                        text: view.modelId === "" ? qsTr("Choose a model.") : qsTr("Describing the model…")
                    }
                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.space(4)
                        Layout.rightMargin: Theme.space(4)
                        visible: !!view.card
                        spacing: Theme.space(2)
                        Heading { Layout.fillWidth: true; text: view.card?.name ?? "" }
                        Caption { Layout.fillWidth: true; wrapMode: Text.WordWrap; elide: Text.ElideNone; text: view.card?.summary ?? "" }
                        // A custom model: its project, whether it changed, what to fix.
                        ColumnLayout {
                            Layout.fillWidth: true
                            visible: view.card?.kind === "custom"
                            spacing: Theme.space(1)
                            Meta { Layout.fillWidth: true; wrapMode: Text.WrapAnywhere; elide: Text.ElideNone; text: view.card?.source ?? "" }
                            Caption {
                                Layout.fillWidth: true
                                visible: view.card?.changed === true
                                wrapMode: Text.WordWrap
                                elide: Text.ElideNone
                                color: Theme.amber
                                text: qsTr("The project changed since its engine was built.")
                            }
                            Repeater {
                                model: view.card?.warnings ?? []
                                delegate: Caption { required property string modelData; Layout.fillWidth: true; wrapMode: Text.WordWrap; elide: Text.ElideNone; color: Theme.amber; text: modelData }
                            }
                            RowLayout {
                                spacing: Theme.space(2)
                                visible: !view.removing
                                StudioButton {
                                    text: qsTr("Build again")
                                    onClicked: { registerPopup.path = view.card.source; registerPopup.modelId = view.modelId; registerPopup.open() }
                                }
                                StudioButton { kind: "quiet"; text: qsTr("Remove…"); onClicked: view.removing = true }
                            }
                            RowLayout {
                                spacing: Theme.space(2)
                                visible: view.removing
                                Caption { Layout.fillWidth: true; wrapMode: Text.WordWrap; elide: Text.ElideNone; color: Theme.coral; text: qsTr("Remove the model with its datasets, runs and profiles? The project stays.") }
                                StudioButton { text: qsTr("Remove"); onClicked: view.call("removed", "workbench.model_remove", {model: view.modelId}) }
                                StudioButton { kind: "quiet"; text: qsTr("Keep"); onClicked: view.removing = false }
                            }
                        }
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: Theme.space(2)
                            Meta { Layout.fillWidth: true; text: qsTr("Datasets") }
                            StudioButton { kind: "quiet"; text: qsTr("Profiles"); onClicked: { view.runId = ""; view.run = null; view.comparison = null; view.pane = "profiles" } }
                            StudioButton { kind: "quiet"; text: qsTr("Import…"); onClicked: uploadDialog.open() }
                        }
                        ListSearch {
                            id: datasetSearch
                            noun: qsTr("dataset")
                            nouns: qsTr("datasets")
                            shown: view.shownDatasets.length
                            total: view.card?.datasets?.length ?? 0
                            onTextChanged: view.datasetQuery = text
                        }
                        Caption {
                            visible: (view.card?.datasets?.length ?? 0) > 0 && view.shownDatasets.length === 0
                            text: qsTr("No dataset matches “%1”.").arg(view.datasetQuery.trim())
                        }
                        Repeater {
                            model: view.shownDatasets
                            delegate: Row2 {
                                required property var modelData
                                selected: view.datasetId === modelData.id && view.runId === "" && view.pane === "" && !view.comparison
                                title: modelData.name
                                detail: (modelData.size ?? []).map(s => s.count + " " + (s.count === 1 && s.one ? s.one : s.label)).join("  ·  ")
                                onClicked: view.showDataset(modelData.id)
                            }
                        }
                        // Road access is disclosed before anything is fetched.
                        Rectangle {
                            Layout.fillWidth: true
                            implicitHeight: disclosure.implicitHeight + Theme.space(6)
                            visible: !!view.roads?.travels && !view.roads.allowed && (!view.roads.cached || !!view.roads.source?.modes)
                            color: Theme.surface
                            border.color: Theme.amber
                            ColumnLayout {
                                id: disclosure
                                anchors.fill: parent
                                anchors.margins: Theme.space(3)
                                spacing: Theme.space(1)
                                Caption { Layout.fillWidth: true; wrapMode: Text.WordWrap; elide: Text.ElideNone; color: Theme.amber; text: view.roads?.blocked === "offline" ? qsTr("Offline mode prevents this road download.")
                                    : view.roads?.blocked === "openstreetmap_off" ? qsTr("OpenStreetMap roads are disabled in Network settings.")
                                    : view.roads?.due ? qsTr("Road access is needed to measure travel.") : qsTr("Drawing routes may download roads. Solving can use the stored matrix offline.") }
                                Meta {
                                    Layout.fillWidth: true
                                    wrapMode: Text.WrapAnywhere
                                    elide: Text.ElideNone
                                    text: [view.roads?.cached ? ""
                                           : view.roads?.source?.kind === "demo"
                                           ? qsTr("Download %1 MB from %2\nArea %3\nsha256 %4")
                                             .arg(((view.roads.source.bytes ?? 0) / 1e6).toFixed(1)).arg(view.roads.source.url)
                                             .arg((view.roads.source.bbox ?? []).join(", ")).arg(view.roads.source.sha256)
                                           : qsTr("Fetch %1 from %2").arg(view.roads?.source?.area ?? "").arg(view.roads?.source?.url ?? ""),
                                           view.roads?.source?.modes
                                           ? qsTr("Fetch %1 roads around the dataset's places from %2")
                                             .arg(view.roads.source.modes.travel.join(", ")).arg(view.roads.source.modes.url)
                                           : ""].filter(line => line !== "").join("\n")
                                }
                                Meta { text: view.roads?.attribution ?? "" }
                                StudioButton {
                                    text: view.roads?.blocked ? qsTr("Open network settings") : qsTr("Allow download")
                                    onClicked: {
                                        if (view.roads?.blocked) view.networkSettings()
                                        else view.call("roads", "workbench.roads_allow", {dataset: view.datasetId})
                                    }
                                }
                            }
                        }
                        Meta { visible: !!view.datasetId; text: qsTr("Next solve only · blank limits use the profile") }
                        ComboBox {
                            id: profileChoice
                            Layout.fillWidth: true
                            visible: !!view.datasetId
                            Accessible.name: qsTr("Run profile")
                            model: [qsTr("Model default · %1").arg(view.card?.profiles?.find(p => p.id === view.card.default_profile)?.name ?? "Standard")].concat((view.card?.profiles ?? []).map(p => p.name))
                        }
                        RowLayout {
                            visible: !!view.datasetId
                            TextField {
                                id: limit
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                Accessible.name: placeholderText
                                placeholderText: qsTr("Time limit (s)")
                                validator: IntValidator { bottom: 1; locale: "C" }
                            }
                            TextField {
                                id: idleLimit
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                Accessible.name: placeholderText
                                placeholderText: qsTr("No improvement (s)")
                                validator: IntValidator { bottom: 1; locale: "C" }
                            }
                        }
                        RowLayout {
                            visible: !!view.datasetId
                            Caption { Layout.fillWidth: true; text: qsTr("Queue priority · 10 first") }
                            SpinBox { id: priority; from: 0; to: 10; value: 5; Accessible.name: qsTr("Queue priority") }
                        }
                        TextField {
                            id: freeze
                            Layout.fillWidth: true
                            visible: !!view.datasetId && ["timeline", "routes"].includes(view.card?.view)
                            Accessible.name: qsTr("Freeze before")
                            placeholderText: qsTr("Freeze before · YYYY-MM-DDTHH:MM")
                        }
                        RowLayout {
                            visible: view.datasetId !== ""
                            StudioButton {
                                text: qsTr("Evaluate")
                                enabled: view.roads !== null && !view.roads.needs_permission
                                onClicked: view.start(false)
                            }
                            StudioButton {
                                kind: "primary"
                                text: qsTr("Solve")
                                enabled: view.roads !== null && !view.roads.needs_permission
                                onClicked: view.start(true)
                            }
                        }
                        Caption { Layout.fillWidth: true; wrapMode: Text.WordWrap; elide: Text.ElideNone; color: Theme.coral; text: view.notice; visible: view.notice !== "" }
                        Rule {}
                        RowLayout {
                            Layout.fillWidth: true
                            Meta { Layout.fillWidth: true; text: qsTr("Runs") }
                            StudioButton {
                                kind: "quiet"
                                text: qsTr("Trends")
                                onClicked: {
                                    view.runId = ""
                                    view.run = null
                                    view.comparison = null
                                    view.trends = null
                                    view.pane = "trends"
                                    view.call("trends", "workbench.trends", {model: view.modelId})
                                }
                            }
                            StudioButton {
                                visible: view.picked.length >= 2
                                text: qsTr("Compare %1").arg(view.picked.length)
                                onClicked: view.compare()
                            }
                            StudioButton {
                                visible: view.picked.length > 0
                                text: qsTr("Clear")
                                onClicked: view.picked = []
                            }
                        }
                        Caption { visible: view.runs.length === 0; text: qsTr("No runs yet.") }
                        ListSearch {
                            visible: view.runs.length > 0
                            noun: qsTr("run")
                            nouns: qsTr("runs")
                            shown: view.shownRuns.length
                            total: view.runs.length
                            onTextChanged: view.runQuery = text
                        }
                        Caption {
                            visible: view.runs.length > 0 && view.shownRuns.length === 0
                            text: qsTr("No run matches “%1”.").arg(view.runQuery.trim())
                        }
                        Repeater {
                            model: view.shownRuns
                            delegate: Row2 {
                                required property var modelData
                                selected: view.runId === modelData.id && !view.comparison
                                pickable: modelData.status === "completed" || modelData.status === "incomplete"
                                picked: view.picked.includes(modelData.id)
                                onPickToggled: view.pick(modelData.id)
                                tone: view.tone(modelData.status)
                                title: (modelData.label || modelData.kind) + "  ·  " + modelData.status
                                detail: (modelData.score ?? "") + (modelData.elapsed_ms ? "  ·  " + view.seconds(modelData.elapsed_ms) : "")
                                onClicked: view.openRun(modelData.id)
                            }
                        }
                        Item { Layout.preferredHeight: Theme.space(4) }
                    }
                }
            }
            Rectangle { Layout.fillHeight: true; Layout.preferredWidth: 1; color: Theme.separator }

            // The selected run.
            ScrollView {
                Layout.fillHeight: true
                Layout.fillWidth: true
                contentWidth: availableWidth
                clip: true
                ColumnLayout {
                    width: parent.width
                    spacing: Theme.space(3)
                    Item { Layout.preferredHeight: Theme.space(1) }
                    Caption {
                        Layout.margins: Theme.space(4)
                        visible: !view.run && !view.comparison && view.pane === "" && view.datasetId === ""
                        text: qsTr("Choose a dataset or a run, or tick runs to compare.")
                    }
                    DatasetPane {
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.space(6)
                        Layout.rightMargin: Theme.space(6)
                        visible: view.runId === "" && !view.comparison && view.pane === "" && view.datasetId !== ""
                        app: view.app
                        datasetId: visible ? view.datasetId : ""
                        onOpened: id => {
                            view.reloadModel()
                            view.showDataset(id)
                        }
                    }
                    TrendsPane {
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.space(6)
                        Layout.rightMargin: Theme.space(6)
                        visible: view.pane === "trends" && !view.runId && !view.comparison
                        report: view.trends
                        onInspect: id => view.openRun(id)
                    }
                    ProfilesPane {
                        id: profileEditor
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.space(6)
                        Layout.rightMargin: Theme.space(6)
                        visible: view.pane === "profiles" && view.runId === "" && !view.comparison
                        app: view.app
                        card: view.card
                        datasetId: view.datasetId
                        onChanged: view.reloadModel()
                    }
                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.space(6)
                        Layout.rightMargin: Theme.space(6)
                        visible: !!view.run && !view.comparison
                        spacing: Theme.space(3)
                        RowLayout {
                            Layout.fillWidth: true
                            Heading { text: view.run ? (view.run.kind === "solve" ? qsTr("Solve") : qsTr("Evaluate")) : "" }
                            Text { color: view.tone(view.run?.status ?? ""); font.pixelSize: Theme.sizeUi; text: view.run?.status ?? "" }
                            Item { Layout.fillWidth: true }
                            StudioButton {
                                visible: view.run?.status === "queued" || view.run?.status === "solving"
                                text: qsTr("Cancel")
                                onClicked: view.call("changed", "workbench.cancel", {run: view.runId})
                            }
                            StudioButton {
                                visible: !!view.run?.plan_digest && view.run?.status !== "solving"
                                text: qsTr("Export plan…")
                                onClicked: exportDialog.open()
                            }
                        }
                        RowLayout {
                            spacing: Theme.space(2)
                            TextField {
                                id: label
                                Layout.preferredWidth: 280
                                placeholderText: qsTr("Name this run")
                                text: view.run?.label ?? ""
                                Accessible.name: qsTr("Run name")
                                onAccepted: view.call("changed", "workbench.run_update", {run: view.runId, label: text})
                            }
                            StudioButton { text: qsTr("Rename"); onClicked: view.call("changed", "workbench.run_update", {run: view.runId, label: label.text}) }
                        }
                        GridLayout {
                            columns: 2
                            columnSpacing: Theme.space(6)
                            rowSpacing: Theme.space(1)
                            Meta { text: qsTr("Score") }
                            Text { color: Theme.text; font.family: view.app.monoFamily; font.pixelSize: Theme.sizeUi; text: view.run?.score ?? "—" }
                            Meta { text: qsTr("Starting score") }
                            Text { color: Theme.muted; font.family: view.app.monoFamily; font.pixelSize: Theme.sizeUi; text: view.run?.initial_score ?? "—" }
                            Meta { text: qsTr("Feasible") }
                            Caption { text: view.run?.feasible === true ? qsTr("yes") : view.run?.feasible === false ? qsTr("no") : "—" }
                            Meta { text: qsTr("Elapsed") }
                            Caption { text: view.seconds(view.run?.elapsed_ms) || "—" }
                            Meta { text: qsTr("Previous solve") }
                            Caption { text: view.run?.previous ? view.run.previous.score : "—" }
                            Meta { text: qsTr("Reason"); visible: !!view.run?.error }
                            Caption { visible: !!view.run?.error; color: Theme.coral; Layout.maximumWidth: 520; wrapMode: Text.WordWrap; elide: Text.ElideNone; text: view.run?.error ? view.run.error.code + ": " + view.run.error.message : "" }
                        }
                        SearchTrace {
                            Layout.fillWidth: true
                            visible: points.length > 0
                            points: view.run?.points ?? []
                            monoFamily: view.app.monoFamily
                        }
                        Rule {}
                        RowLayout {
                            Layout.fillWidth: true
                            Meta { Layout.fillWidth: true; text: qsTr("What the plan costs") }
                            TextField {
                                id: entity
                                Layout.preferredWidth: 240
                                placeholderText: qsTr("Explain a shift, person, visit…")
                                Accessible.name: qsTr("Explain an entity")
                                onAccepted: if (text.trim() !== "") view.explain({entity: text.trim()})
                            }
                        }
                        Repeater {
                            model: (view.run?.analysis ?? []).filter(c => c.score && !/^(-?0(\.0)?[a-z]*\/?)+$/.test(c.score))
                            delegate: Rectangle {
                                id: cost
                                required property var modelData
                                readonly property bool open: view.explained?.constraints?.length === 1
                                                             && !view.explained.entity
                                                             && view.explained.constraints[0].name === modelData.name
                                Layout.fillWidth: true
                                implicitHeight: 30
                                color: open ? Theme.raised : costHover.hovered ? Theme.hover : "transparent"
                                Accessible.role: Accessible.Button
                                Accessible.name: qsTr("Explain %1").arg(modelData.name)
                                HoverHandler { id: costHover; cursorShape: Qt.PointingHandCursor }
                                TapHandler { onTapped: view.explain({constraint: cost.modelData.name}) }
                                Rectangle { width: 2; height: parent.height; color: Theme.mint; visible: cost.open }
                                RowLayout {
                                    anchors.fill: parent
                                    anchors.leftMargin: Theme.space(2)
                                    anchors.rightMargin: Theme.space(2)
                                    Caption { Layout.fillWidth: true; text: cost.modelData.name }
                                    Meta { text: cost.modelData.match_count !== undefined ? view.count(cost.modelData.match_count, qsTr("match"), qsTr("matches")) : "" }
                                    Text { color: Theme.muted; font.family: view.app.monoFamily; font.pixelSize: Theme.sizeMeta; text: cost.modelData.score }
                                }
                            }
                        }
                        // Why: the engine's own matches for one constraint or one entity.
                        ColumnLayout {
                            Layout.fillWidth: true
                            visible: !!view.explained
                            spacing: Theme.space(1)
                            Rule {}
                            RowLayout {
                                Layout.fillWidth: true
                                Meta {
                                    Layout.fillWidth: true
                                    text: view.explained?.entity ? qsTr("Everything involving “%1”").arg(view.explained.entity)
                                                                 : qsTr("Why it costs")
                                }
                                StudioButton { text: qsTr("Close"); onClicked: view.explained = null }
                            }
                            Caption { visible: (view.explained?.constraints?.length ?? 0) === 0; text: qsTr("No constraint names it.") }
                            Repeater {
                                model: view.explained?.constraints ?? []
                                delegate: ColumnLayout {
                                    id: why
                                    required property var modelData
                                    Layout.fillWidth: true
                                    spacing: 0
                                    RowLayout {
                                        Layout.fillWidth: true
                                        Layout.topMargin: Theme.space(2)
                                        Text { Layout.fillWidth: true; color: Theme.text; font.pixelSize: Theme.sizeUi; font.weight: Font.DemiBold; elide: Text.ElideRight; textFormat: Text.PlainText; text: why.modelData.name }
                                        Text { color: Theme.muted; font.family: view.app.monoFamily; font.pixelSize: Theme.sizeMeta; text: why.modelData.score ?? "" }
                                    }
                                    Repeater {
                                        model: why.modelData.matches ?? []
                                        delegate: RowLayout {
                                            id: hit
                                            required property var modelData
                                            Layout.fillWidth: true
                                            Layout.preferredHeight: 26
                                            Rectangle { Layout.preferredWidth: 1; Layout.fillHeight: true; color: Theme.separator }
                                            Caption {
                                                Layout.fillWidth: true
                                                leftPadding: Theme.space(2)
                                                text: (hit.modelData.entities ?? []).map(e => e.label ?? e.id).join("  ·  ")
                                            }
                                            Text { color: Theme.faint; font.family: view.app.monoFamily; font.pixelSize: Theme.sizeMeta; text: hit.modelData.score ?? "" }
                                        }
                                    }
                                    Meta {
                                        // A constraint's count covers every match; an entity's are a subset.
                                        visible: !view.explained?.entity && (why.modelData.match_count ?? 0) > (why.modelData.matches?.length ?? 0)
                                        leftPadding: Theme.space(2)
                                        text: qsTr("%1 more").arg((why.modelData.match_count ?? 0) - (why.modelData.matches?.length ?? 0))
                                    }
                                }
                            }
                        }
                        Item { Layout.preferredHeight: Theme.space(4) }
                    }

                    // Runs side by side: the service judges every plan by the
                    // first run's weights so the scores compare.
                    ColumnLayout {
                        id: comparing
                        readonly property var runs: view.comparison?.runs ?? []
                        readonly property int column: Math.max(150, Math.min(240, (width - 300) / Math.max(1, runs.length)))
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.space(6)
                        Layout.rightMargin: Theme.space(6)
                        visible: !!view.comparison
                        spacing: Theme.space(1)
                        RowLayout {
                            Layout.fillWidth: true
                            Heading { Layout.fillWidth: true; text: qsTr("Comparison") }
                            StudioButton { text: qsTr("Close"); onClicked: view.comparison = null }
                        }
                        Meta {
                            Layout.fillWidth: true
                            wrapMode: Text.WordWrap
                            elide: Text.ElideNone
                            visible: !!view.comparison?.judged_by
                            text: qsTr("Every plan judged with the settings of the first run, so the scores compare.")
                        }
                        component CompareRow: RowLayout {
                            id: line
                            property string name
                            property var values: []
                            property bool strong
                            Layout.fillWidth: true
                            Layout.preferredHeight: 28
                            spacing: 0
                            Text { Layout.preferredWidth: 300; color: line.strong ? Theme.text : Theme.muted; font.pixelSize: Theme.sizeUi; elide: Text.ElideRight; textFormat: Text.PlainText; text: line.name }
                            Repeater {
                                model: line.values
                                delegate: Text {
                                    required property var modelData
                                    required property int index
                                    Layout.preferredWidth: comparing.column
                                    color: line.strong ? Theme.text : index > 0 && modelData !== line.values[0] ? Theme.amber : Theme.muted
                                    font.family: view.app.monoFamily
                                    font.pixelSize: Theme.sizeMeta
                                    elide: Text.ElideRight
                                    text: modelData === null || modelData === undefined ? "—" : modelData
                                }
                            }
                        }
                        CompareRow {
                            strong: true
                            name: qsTr("Run")
                            values: comparing.runs.map(r => r.label ?? ((r.kind === "solve" ? qsTr("Solve") : qsTr("Evaluate")) + " " + Theme.when(r.created_at)))
                        }
                        CompareRow { name: qsTr("Profile"); values: comparing.runs.map(r => r.profile_name ?? r.profile) }
                        CompareRow { name: qsTr("Solve time"); values: comparing.runs.map(r => view.seconds(r.elapsed_ms)) }
                        CompareRow { strong: true; name: qsTr("Score"); values: comparing.runs.map(r => r.score) }
                        Rule {}
                        Meta { text: qsTr("Indicators") }
                        Repeater {
                            model: view.comparison?.kpis ?? []
                            delegate: CompareRow {
                                required property var modelData
                                name: modelData.label + (modelData.unit ? "  (" + modelData.unit + ")" : "")
                                values: modelData.values
                            }
                        }
                        Rule {}
                        Meta { text: qsTr("Constraints") }
                        Repeater {
                            model: (view.comparison?.constraints ?? []).filter(c => c.scores.some(s => s && !/^(-?0(\.0)?[a-z]*\/?)+$/.test(s)))
                            delegate: CompareRow {
                                required property var modelData
                                name: modelData.name
                                values: modelData.scores
                            }
                        }
                        Item { Layout.preferredHeight: Theme.space(4) }
                    }
                }
            }
        }
    }
}
