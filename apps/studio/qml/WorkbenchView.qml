pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import ai.solverforge.studio

// Workbench models: the engine's stock models, their
// demo datasets, background solves with live score history, cancel, rename,
// explain and export. Every state change comes from a service reply.
Item {
    id: view
    /// The Problem this page was opened in; null on the global pages.
    property var problem: null
    /// The Problem chosen for the next run on a global page.
    property var chosen: null
    property var problems: []
    readonly property var origin: {
        const p = problem ?? chosen
        return p ? {problem: p.id, problem_revision: p.revision} : ({})
    }
    /// The breadcrumb names the open run's owner, however it was reached.
    readonly property var owner: problem ?? (runId && run?.problem ? {id: run.problem, name: run.problem_name} : null)
    signal openProblem(string id, string tab)
    signal openExperiment(string id, string run)
    signal beginExperiment(var seed)
    signal openSource(string digest, string name)
    /// The page is about to show another record: Back returns here.
    signal leaving()
    function snapshot(): var {
        return {problem, chosen, modelId, runId, datasetId, pane, profile: profileEditor.selected, models: modelSearch.text, records: recordSearch.text, tag: selectedTag, inputs: datasetSearch.text, runs: runSearch.text, uses: datasetPage.listed, table: runTable.snapshot()}
    }
    function restore(was: var) {
        arrive()
        problem = was.problem
        chosen = was.chosen
        modelSearch.text = was.models ?? ""
        recordSearch.text = was.records ?? ""
        selectedTag = was.tag ?? ""
        runTable.restore(was.table)
        if (!was.modelId) return
        openModel(was.modelId)
        datasetSearch.text = was.inputs ?? ""
        runSearch.text = was.runs ?? ""
        if (was.profile) profileEditor.selected = was.profile
        if (was.runId) openRun(was.runId)
        else if (was.datasetId) {
            datasetPage.resume = was.uses ?? -1
            showDataset(was.datasetId)
        }
        if (was.pane) pane = was.pane
    }
    function registerModel() {
        registerPopup.path = ""
        registerPopup.modelId = ""
        registerPopup.open()
    }
    required property AppController app
    property var models: []
    /// The place whose index the service has answered since the last arrival.
    /// Until then an empty list is unloaded, not empty: the page keeps its
    /// surface instead of flashing the wallpaper and an empty state.
    property string answered: ""
    readonly property bool indexed: answered === place && !!status
    readonly property bool vacant: modelId === "" && indexed && (listing ? !shownRecords.length
                                         : everyRun ? runTable.vacant : !models.length)
    property string modelId: ""
    property var card: null
    property string datasetId: ""
    property var roads: null
    onVisibleChanged: {
        if (!visible) experimentTarget = null
        else if (datasetId) openDataset(datasetId)
    }
    property var runs: []
    property string runId: ""
    property var run: null
    property var status: null
    property string notice: ""
    /// Whether the notice says what went wrong, not what was done.
    property bool mishap: true
    /// Runs ticked for comparison, and the comparison when one is open.
    property var picked: []
    property var comparison: null
    readonly property bool trending: pane === "trends" && !runId && !comparison
    property var trends: null
    /// The run's explanation: one constraint's matches, or an entity's.
    property var explained: null
    /// Which rail place opened the view: models, datasets, profiles or runs.
    property string place: "models"
    /// The right-hand pane when no run is open: the dataset, or "profiles".
    property string pane: ""
    property bool removing

    /// The list searches: models, a model's datasets and its runs.
    property string modelQuery: ""
    property string datasetQuery: ""
    property string runQuery: ""
    /// Every run of the project, for Runs with no model open.
    property var records: []
    readonly property bool profiles: place === "profiles"
    readonly property bool listing: profiles || place === "datasets"
    readonly property var datasetTags: tagsFor(records)
    function tagsFor(items: var): var {
        const tags = new Set()
        for (const item of items)
            for (const tag of item.tags ?? []) tags.add(tag)
        return Array.from(tags).sort()
    }
    readonly property var shownRecords: found(records.filter(item => profiles || !selectedTag || (item.tags ?? []).includes(selectedTag)),
                                              recordSearch.text, item => [item.name, item.model_name, [item.detail, item.id, ...(item.tags ?? [])].join(" ")])
    /// Unsearched, records group under their model; a search keeps its ranking.
    property string selectedTag: ""
    readonly property bool everyRun: place === "runs" && modelId === ""
    readonly property var shownModels: found(models, modelQuery, m => [m.name, m.summary ?? "", m.source ?? ""])
    readonly property var shownDatasets: found(card?.datasets ?? [], datasetQuery,
                                              d => [d.name, (d.tags ?? []).join(" "), d.id + " " + (d.origin ?? "")])
    readonly property var shownRuns: found(runs, runQuery, r => [r.label || r.kind, r.status, runDetail(r)])
    function runOrigin(run: var): string {
        if (!run.submitted_by) return ""
        return [problem ? "" : run.problem_name ? run.problem_name + (run.problem_revision ? " · r" + run.problem_revision : "") : run.project_name || run.submitted_project, Theme.actorLabel(run.submitted_by)].filter(Boolean).join("  ·  ")
    }
    function runDetail(run: var, includeScore = true) {
        const parts = run.submitted_by ? [runOrigin(run)] : []
        if (includeScore && run.score) parts.push(run.score)
        if (run.elapsed_ms) parts.push(seconds(run.elapsed_ms))
        return parts.join("  ·  ")
    }
    signal networkSettings()
    signal manageMaps()
    signal createModel()
    signal browseModels()
    /// Put a run together from what is open here.
    signal compose(var args)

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
        const field = modelId ? datasetSearch : listing ? recordSearch : modelSearch
        field.grab()
    }

    property int readSequence: 0
    property var latestRead: ({})
    function call(tag: string, op: string, args: var) {
        if (["models", "model", "run", "runs", "explained", "roads", "trends"].includes(tag)) {
            latestRead[tag] = ++readSequence
            tag = tag + "#" + readSequence
        }
        app.workbench(tag, op, JSON.stringify(args))
    }
    function jobsChanged(events: var, cursor: var) {
        if (events.some(e => e.kind === "build" && e.finished && e.id !== registerPopup.build?.id)) refreshCatalog()
        // A short solve can finish between two polls, before it enters the cursor.
        const missed = runId && (run?.status === "queued" || run?.status === "solving" || run?.check_pending) && !cursor["run:" + runId]
        if (missed || events.some(e => e.kind === "run" && (everyRun || e.model === modelId)))
            refresh()
    }
    function refresh() {
        if (everyRun) runTable.jobsChanged()
        if (modelId !== "")
            call("runs", "workbench.runs", {model: modelId, problem: problem?.id})
        if (runId !== "")
            call("run", "workbench.run", {run: runId, max_matches: 3})
    }
    function openModel(id: string) {
        datasetSearch.text = ""
        runSearch.text = ""
        tools.leave()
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
        call("model", "workbench.model", {model: id, include_versions: true})
        call("runs", "workbench.runs", {model: id, problem: problem?.id})
    }
    function openDataset(id: string) {
        latestRead.roads = ++readSequence
        datasetId = id
        roads = null
        if (id !== "")
            call("roads", "workbench.roads", {dataset: id})
    }
    /// Back to the dataset: no run or comparison open.
    /// Open a record another one names. It may belong to a different model.
    function follow(link: var) {
        const away = !!link.model && link.model !== modelId && ["run", "dataset"].includes(link.kind)
        switch (link.kind) {
        case "artifact": openSource(link.id, ["Check", "Formulation"].includes(link.role) ? link.name : ""); return
        case "problem": openProblem(link.id, pane === "" ? "dataset" : "model"); return
        case "experiment": openExperiment(link.id, ""); return
        }
        leaving()
        if (away) openModel(link.model)
        switch (link.kind) {
        case "run": openRun(link.id); break
        case "dataset": showDataset(link.id); break
        case "model": openModel(link.id); break
        case "profile": profileEditor.selected = link.id; pane = "profiles"; break
        }
    }
    function showDataset(id: string) {
        runId = ""
        run = null
        comparison = null
        explained = null
        pane = ""
        openDataset(id)
    }
    function reloadModel() { call("model", "workbench.model", {model: modelId, include_versions: true}) }
    function refreshCatalog() {
        call("models", "workbench.models", listing ? {list: place} : {})
        if (everyRun) runTable.refresh()
        if (modelId) {
            reloadModel()
            call("runs", "workbench.runs", {model: modelId, problem: problem?.id})
        }
    }
    // A destination always opens its index, including a second click from a detail.
    function arrive() {
        tools.leave()
        latestRead = ({})
        answered = ""
        modelId = ""
        card = null
        runs = []
        showDataset("")
        picked = []
        trends = null
        notice = ""
        records = []
        selectedTag = ""
        recordSearch.text = ""
        modelSearch.text = ""
        if (everyRun) runTable.arrive()
        chosen = null
        refreshCatalog()
    }
    readonly property var openPage: tools.current
    WorkDeck { id: tools }
    PlanInspector {
        onManageMaps: view.manageMaps()
        id: inspector
        originProblem: view.origin
        deck: tools
        searchKeys: view.keymap["page.search"] ?? []
        app: view.app
        card: view.card
        record: view.run
        onCreated: (id, cutoff) => {
            view.showDataset(id)
            view.reloadModel()
            // A replan keeps what already happened: the run to solve it says so.
            if (cutoff) view.composeHere({solve: {freeze_before: cutoff.trim().replace(/^(.{10})[tT ]([0-9]{2}):?([0-9]{2})$/, "$1T$2:$3")}})
        }
    }
    function inspect(op: string) {
        if (runId && run?.id === runId)
            inspector.inspect(run.dataset, runId, run.label || run.dataset_name, op)
        else if (!runId && datasetId)
            inspector.inspect(datasetId, "", card.datasets.find(d => d.id === datasetId)?.name ?? card.name, op)
    }
    // Use the page bindings from Settings → Keyboard when no field has focus.
    readonly property var keymap: JSON.parse(app.keymap || "{}")
    Shortcut {
        sequences: view.keymap["page.search"] ?? []
        enabled: view.visible && !tools.current && !view.typing && !view.everyRun
        onActivated: view.focusSearch()
    }
    Shortcut { sequences: view.keymap["page.import"] ?? []; enabled: view.visible && !tools.current && !view.typing && (view.modelId !== "" || view.place === "datasets"); onActivated: uploadDialog.open() }
    Shortcut {
        sequences: view.keymap["page.solve"] ?? []
        enabled: view.visible && !tools.current && !view.typing && view.runId === "" && view.pane === "" && view.datasetId !== ""
        onActivated: view.composeHere(null)
    }
    Shortcut { sequences: view.keymap["page.replan"] ?? []; enabled: view.visible && !tools.current && !view.typing && planButton.enabled && planButton.visible; onActivated: view.inspect("edits") }
    Shortcut { sequences: view.keymap["page.trace"] ?? []; enabled: view.visible && !tools.current && !view.typing && !!view.run && !view.comparison; onActivated: trace.start() }
    Shortcut { sequences: view.keymap["go.dataset"] ?? []; enabled: view.visible && !tools.current && !view.typing && view.modelId !== ""; onActivated: view.showDataset(view.datasetId) }

    /// Put a run together from the record that is open.
    function composeHere(overrides: var) {
        const args = runId ? {from_run: runId} : {model: modelId}
        if (!runId && pane === "" && datasetId) args.dataset = datasetId
        if (!runId && pane === "profiles" && profileEditor.selected) args.profile = profileEditor.selected
        // A repeated run keeps its own Problem unless one is open.
        const filed = problem?.id ?? (runId ? "" : origin.problem)
        if (filed) args.problem = filed
        if (overrides) args.overrides = overrides
        compose(args)
    }
    // The catalog and the run arrive independently. A later selection must
    // never open an earlier experiment's snapshot.
    property var experimentTarget: null
    function inspectExperiment(model: string, id: string, point: var) {
        openModel(model)
        openRun(id)
        experimentTarget = {model, id, point}
    }
    function showExperimentPlan() {
        const target = experimentTarget
        if (!target || card?.id !== target.model || run?.id !== target.id) return
        experimentTarget = null
        if (!run.plan_digest) return
        inspect("view")
        if (target.point) inspector.replay(target.point)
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
    onRunIdChanged: {
        experimentTarget = null
        label.resetName()
    }
    function pick(id: string) {
        picked = picked.includes(id) ? picked.filter(p => p !== id) : picked.concat([id])
        if (comparison && picked.length > 1) compare()
    }
    function compare() {
        call("compared", "workbench.compare", {runs: picked})
    }
    function explain(args: var) {
        call("explained", "workbench.explain", Object.assign({run: runId, limit: 200}, args))
    }
    function fail(reply: var) {
        mishap = true
        notice = reply.error ?? qsTr("The service did not answer")
    }
    function told(words: string) {
        mishap = false
        notice = words
    }
    /// Change a listed record without opening it.
    function change(tag: string, op: string, args: var) {
        notice = ""
        call(tag, op, op === "workbench.dataset_patch" ? Object.assign({}, args, origin) : args)
    }
    function removeRecord(record: var) {
        const uses = record.runs ?? 0
        removal.model = record.model_id
        removal.uses = uses
        removal.ask(record.id, profiles ? qsTr("Delete the profile “%1”?").arg(record.name)
            : uses === 0 ? qsTr("Delete the dataset “%1”?").arg(record.name)
            : uses === 1 ? qsTr("Delete the dataset “%1” and its 1 run?").arg(record.name)
            : qsTr("Delete the dataset “%1” and its %2 runs?").arg(record.name).arg(uses))
    }
    function turnTo(record: var, page: string) {
        if (page === "rebuild") {
            registerPopup.path = record.source
            registerPopup.modelId = record.id
            registerPopup.open()
            return
        }
        leaving()
        openModel(record.id)
        if (page === "profiles") pane = "profiles"
        else if (page === "dataset") uploadDialog.open()
        else if (page === "remove") {
            purge.checked = !record.build
            removing = true
            modelSplit.inspecting = true
        }
    }

    Component.onCompleted: {
        arrive()
        call("status", "workbench.status", {})
    }

    Connections {
        target: view.app
        function onWorkbenchReply(tag: string, text: string) {
            if (tag === label.pending && tag !== "") {
                label.pending = ""
                const result = JSON.parse(text)
                if (result.ok) {
                    label.resetName()
                    view.notice = ""
                } else view.fail(result)
                view.refresh()
                return
            }
            // Panes and popups answer their own tagged replies.
            if (tag.includes(":"))
                return
            const parts = tag.split("#")
            if (parts.length === 2) {
                tag = parts[0]
                if (view.latestRead[tag] !== Number(parts[1])) return
            }
            const reply = JSON.parse(text)
            if (reply.ok !== true) {
                view.fail(reply)
                return
            }
            switch (tag) {
            case "models":
                view.models = reply.models
                if (reply.list === view.place) {
                    view.records = reply.records
                    if (!view.datasetTags.includes(view.selectedTag)) view.selectedTag = ""
                }
                if (!view.everyRun && (!view.listing || reply.list === view.place)) view.answered = view.place
                break
            case "trends": if (reply.model_id === view.modelId) view.trends = reply; break
            case "status": view.status = reply.status; break
            case "model":
                if (reply.model.id !== view.modelId) return
                view.card = reply.model
                view.showExperimentPlan()
                break
            case "roads": if (reply.roads.dataset === view.datasetId) view.roads = reply.roads; break
            case "runs":
                if (view.pane === "trends" && reply.runs.some(r => (r.status === "completed" || r.status === "incomplete") && !view.runs.some(old => old.id === r.id && old.status === r.status)))
                    view.call("trends", "workbench.trends", {model: view.modelId})
                view.runs = reply.runs
                break
            case "run":
                if (reply.run.id === view.runId) {
                    view.run = reply.run
                    if (view.datasetId !== reply.run.dataset) view.openDataset(reply.run.dataset)
                    view.showExperimentPlan()
                }
                break
            case "changed": view.refresh(); break
            case "exported": view.told(qsTr("Exported to %1").arg(reply.path)); break
            case "catalog": view.refreshCatalog(); break
            case "copied": datasetTable.selected = reply.dataset.id; view.refreshCatalog(); break
            case "compared": view.comparison = reply; break
            case "explained": if (reply.run_id === view.runId) view.explained = reply; break
            case "removed": view.arrive(); break
            }
        }
    }

    WorkPage {
        id: uploadDialog
        readonly property var demos: view.card?.demo_info ?? []
        /// With no model open, the file says which models can read it.
        readonly property bool finding: view.modelId === ""
        property var readers: []
        property var refused: []
        readonly property bool answered: !!report || refused.length > 0
        readonly property bool pasting: sourcePicker.currentIndex === 1
        readonly property var demo: demos[sourcePicker.currentIndex - 2] ?? null
        property var report: null
        property string problem: ""
        property string pending: ""
        property int serial: 0
        readonly property bool busy: pending !== ""
        function clearReport() { report = null; readers = []; refused = []; problem = "" }
        function submit(save: bool) {
            if (busy) return
            const args = finding ? {} : {model: view.modelId}
            if (save && finding) args.model = report.model
            if (demo) {
                if (!save) return
                args.demo = demo.id
            } else {
                if (pasting) args.plan_text = pastedPlan.text
                else args.path = filePath.text.trim()
                if (save) args.check_digest = report.check_digest
            }
            if (save) {
                args.name = datasetName.text.trim()
            }
            problem = ""
            pending = "upload:" + (++serial)
            view.app.workbench(pending, save ? "workbench.dataset_create" : "workbench.dataset_check", JSON.stringify(save ? Object.assign({}, args, view.origin) : args))
        }
        Connections {
            target: view.app
            function onWorkbenchReply(tag: string, text: string) {
                if (tag === "browser:dataset") {
                    const file = JSON.parse(text)
                    if (!file.ok) { uploadDialog.problem = file.error; return }
                    sourcePicker.currentIndex = 1
                    pastedPlan.text = file.text
                    uploadDialog.submit(false)
                    return
                }
                if (!uploadDialog.busy || tag !== uploadDialog.pending) return
                uploadDialog.pending = ""
                const reply = JSON.parse(text)
                if (!reply.ok) {
                    uploadDialog.clearReport()
                    uploadDialog.problem = reply.error
                } else if (reply.dataset) {
                    uploadDialog.close()
                    if (view.everyRun) {
                        runTable.change({dataset: reply.dataset.id})
                        return
                    }
                    if (uploadDialog.finding) {
                        datasetTable.selected = reply.dataset.id
                        view.refreshCatalog()
                        return
                    }
                    if (reply.dataset.model_id !== view.modelId) return
                    view.reloadModel()
                    view.showDataset(reply.dataset.id)
                } else if (reply.readers) {
                    uploadDialog.refused = reply.refused
                    uploadDialog.readers = reply.readers
                    // One reader is an answer; several are a choice.
                    uploadDialog.report = reply.readers.length === 1 ? reply.readers[0] : null
                    if (reply.readers.length && !datasetName.text && !uploadDialog.pasting)
                        datasetName.text = filePath.text.trim().split(/[\/\\]/).pop().replace(/\.json$/i, "")
                } else {
                    uploadDialog.report = reply
                }
            }
        }
        deck: tools
        origin: view.card?.name ?? (view.everyRun ? qsTr("Runs") : qsTr("Datasets"))
        destinationName: qsTr("New dataset")
        guarded: busy
        form: true
        facts: finding ? [] : [[qsTr("Profile"), view.card?.default_profile ?? "—"],
                [qsTr("Existing datasets"), view.card?.datasets?.length ?? 0],
                [qsTr("Source"), sourcePicker.currentText]]
        onOpened: {
            sourcePicker.currentIndex = 0
            filePath.clear()
            pastedPlan.clear()
            datasetName.clear()
            clearReport()
            filePath.forceActiveFocus()
        }
        body: ColumnLayout {
            spacing: Theme.space(3)
            ComboBox {
                id: sourcePicker
                Layout.fillWidth: true
                enabled: !uploadDialog.busy
                Accessible.name: qsTr("Dataset source")
                model: [qsTr("JSON file"), qsTr("Paste JSON")].concat(uploadDialog.demos.map(d => qsTr("Demo · %1").arg(d.name)))
                onActivated: {
                    uploadDialog.clearReport()
                    datasetName.clear()
                    if (uploadDialog.demo) datasetName.forceActiveFocus()
                    else if (uploadDialog.pasting) pastedPlan.forceActiveFocus()
                    else filePath.forceActiveFocus()
                }
            }
            Caption {
                visible: !!uploadDialog.demo
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                elide: Text.ElideNone
                text: [uploadDialog.demo?.id, uploadDialog.demo?.summary].filter(Boolean).join(" · ")
            }
            ScrollView {
                visible: uploadDialog.pasting
                Layout.fillWidth: true
                Layout.preferredHeight: Math.min(160, view.height * 0.18)
                clip: true
                TextArea {
                    id: pastedPlan
                    enabled: !uploadDialog.busy
                    placeholderText: qsTr("Paste the planning problem as a JSON object")
                    Accessible.name: placeholderText
                    textFormat: TextEdit.PlainText
                    wrapMode: TextEdit.WrapAnywhere
                    font.family: view.app.monoFamily
                    font.pixelSize: Theme.sizeMeta
                    onTextChanged: uploadDialog.clearReport()
                }
            }
            RowLayout {
                visible: sourcePicker.currentIndex === 0
                TextField {
                    id: filePath
                    Layout.fillWidth: true
                    enabled: !uploadDialog.busy
                    placeholderText: qsTr("Path to a JSON file")
                    Accessible.name: placeholderText
                    onTextChanged: uploadDialog.clearReport()
                    onAccepted: if (text.trim()) uploadDialog.submit(false)
                }
                StudioButton { text: qsTr("Choose…"); enabled: !uploadDialog.busy; onClicked: Qt.platform.os === "wasm" ? view.app.workbench("browser:dataset", "workbench.browser_file", "{}") : jsonChooser.open() }
            }
            Caption {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                elide: Text.ElideNone
                visible: text !== ""
                color: uploadDialog.problem || uploadDialog.report?.valid === false || uploadDialog.finding && uploadDialog.refused.length > 0 && !uploadDialog.readers.length ? Theme.coral : Theme.muted
                text: uploadDialog.busy ? (uploadDialog.demo ? qsTr("Creating dataset…") : qsTr("Checking with SolverForge…")) : uploadDialog.problem ||
                      (uploadDialog.demo ? "" :
                      uploadDialog.finding && uploadDialog.readers.length > 1 && !uploadDialog.report ? qsTr("Choose a model") :
                      uploadDialog.finding && uploadDialog.refused.length > 0 && !uploadDialog.readers.length ? qsTr("No model reads this file.") :
                      !uploadDialog.report ? "" :
                       !uploadDialog.report.valid ? qsTr("Invalid") :
                       uploadDialog.report.score ? [uploadDialog.report.model_name, uploadDialog.report.profile, uploadDialog.report.feasible ? qsTr("Feasible") : qsTr("Infeasible"), uploadDialog.report.score].filter(Boolean).join(" · ") : qsTr("Readable dataset · not scored"))
                Accessible.role: Accessible.AlertMessage
                Accessible.name: text
            }
            // Every model that reads the file, then why the others do not.
            Repeater {
                model: uploadDialog.finding && uploadDialog.readers.length > 1 ? uploadDialog.readers : []
                delegate: RadioButton {
                    required property var modelData
                    Layout.fillWidth: true
                    enabled: !uploadDialog.busy
                    checked: uploadDialog.report?.model === modelData.model
                    text: modelData.model_name
                    onClicked: uploadDialog.report = modelData
                }
            }
            Repeater {
                model: uploadDialog.finding && !uploadDialog.readers.length ? uploadDialog.refused : []
                delegate: Caption {
                    required property var modelData
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    elide: Text.ElideNone
                    text: modelData.model_name + "  ·  " + (modelData.issues?.[0]?.message ?? modelData.issues?.[0]?.code ?? "")
                    Accessible.role: Accessible.StaticText
                    Accessible.name: text
                }
            }
            ListView {
                id: findings
                Layout.fillWidth: true
                Layout.preferredHeight: Math.min(contentHeight, view.height * (uploadDialog.pasting ? 0.22 : 0.4))
                clip: true
                ScrollBar.vertical: ScrollBar {}
                model: uploadDialog.report ? [
                    ...uploadDialog.report.size.map(s => s.count + " " + (s.count === 1 ? s.one : s.label)),
                    ...uploadDialog.report.issues.map(i => i.severity + " · " + (i.message ?? i.code)),
                    ...(uploadDialog.report.costing ?? []).map(c => c.name + " · " + c.score + " (" + c.match_count + ")")
                ] : []
                delegate: Caption {
                    required property string modelData
                    width: findings.width - Theme.space(4)
                    text: modelData
                    Accessible.role: Accessible.StaticText
                    Accessible.name: text
                    wrapMode: Text.Wrap
                    elide: Text.ElideNone
                }
            }
            TextField {
                id: datasetName
                Layout.fillWidth: true
                visible: !!uploadDialog.demo || uploadDialog.report?.valid === true
                enabled: !uploadDialog.busy
                placeholderText: qsTr("Dataset name (optional)")
                Accessible.name: placeholderText
            }
            RowLayout {
                StudioButton { kind: "quiet"; text: qsTr("Cancel"); enabled: !uploadDialog.busy; onClicked: uploadDialog.close() }
                Item { Layout.fillWidth: true }
                StudioButton {
                    text: uploadDialog.pasting ? qsTr("Check JSON") : qsTr("Check file")
                    visible: !uploadDialog.demo
                    enabled: !uploadDialog.busy && (uploadDialog.pasting ? pastedPlan.length > 0 : filePath.text.trim() !== "")
                    onClicked: uploadDialog.submit(false)
                }
                StudioButton { text: qsTr("Save dataset"); enabled: !uploadDialog.busy && (!!uploadDialog.demo || !!uploadDialog.report?.check_digest); onClicked: uploadDialog.submit(true) }
            }
        }
    }
    FileDialog {
        id: jsonChooser
        fileMode: FileDialog.OpenFile
        nameFilters: [qsTr("JSON (*.json)")]
        title: qsTr("Import a dataset")
        onAccepted: {
            filePath.text = view.app.localPath(selectedFile)
            uploadDialog.submit(false)
        }
    }
    VariantEditor {
        id: variantEditor
        deck: tools
        app: view.app
        onCreated: (folder, modelId, candidate) => {
            registerPopup.path = folder
            registerPopup.modelId = modelId
            registerPopup.suggestedName = qsTr("%1 · Variant").arg(variantEditor.original)
            registerPopup.open()
            registerPopup.buildVariant(candidate)
        }
    }
    RegisterPopup {
        id: registerPopup
        originProblem: view.origin
        deck: tools
        app: view.app
        onRegistered: view.refreshCatalog()
    }
    WorkPage {
        id: handoff
        property var saved: null
        property bool customModel: false
        property var review: null
        property bool busy: false
        property string problem: ""
        property string result: ""
        deck: tools
        origin: qsTr("Runs")
        destinationName: handoff.saved?.dataset_name ?? qsTr("Optimizer")
        guarded: busy
        facts: [[qsTr("Run"), handoff.saved?.id ?? "—"], [qsTr("Score"), handoff.saved?.score ?? "—"],
                [qsTr("Include plan"), sharePlan.checked ? qsTr("Yes") : qsTr("No")]]
        onOpened: kitPath.forceActiveFocus()
        Connections {
            target: view.app
            function onWorkbenchReply(tag: string, text: string) {
                if (!handoff.busy || (tag !== "kit:export" && tag !== "kit:preview")) return
                handoff.busy = false
                const reply = JSON.parse(text)
                if (!reply.ok) handoff.problem = reply.error
                else if (tag === "kit:preview") handoff.review = reply.review
                else handoff.result = reply.path
            }
        }
        FolderDialog {
            id: kitParent
            title: qsTr("Choose a parent folder")
            onAccepted: kitPath.text = String(view.app.localPath(selectedFolder)).replace(/[\\/]$/, "") + "/" + handoff.saved.model + "-kit"
        }
        body: ColumnLayout {
            spacing: 14
            Heading { text: qsTr("Export optimizer") }
            Text {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                color: Theme.text
                text: handoff.saved ? handoff.saved.model + " · " + handoff.saved.dataset_name : ""
            }
            ScoreReadout { visible: !!value; value: handoff.saved?.score ?? "" }
            Text {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                color: Theme.muted
                text: handoff.customModel ? qsTr("Host · adapter · lockfile · replay scripts · check the files for private data") : qsTr("Four built-in models · host · lockfile · replay instructions")
            }
            ListView {
                visible: !!handoff.review && !handoff.result
                Layout.fillWidth: true
                Layout.preferredHeight: Math.min(160, view.height * 0.18)
                clip: true
                activeFocusOnTab: true
                model: handoff.review?.files ?? []
                ScrollBar.vertical: ScrollBar {}
                delegate: Text {
                    required property string modelData
                    width: ListView.view.width - 18
                    text: modelData
                    textFormat: Text.PlainText
                    wrapMode: Text.WrapAnywhere
                    color: ListView.isCurrentItem ? Theme.mint : Theme.text
                }
            }
            CheckBox {
                id: shareSource
                visible: !!handoff.review && !handoff.result
                enabled: !handoff.busy
                text: qsTr("Include the listed project files")
            }
            CheckBox {
                id: sharePlan
                enabled: !handoff.busy && !handoff.result
                text: qsTr("Include private dataset, saved plan and effective settings")
            }
            RowLayout {
                visible: !handoff.result && Qt.platform.os !== "wasm"
                enabled: !handoff.busy
                TextField {
                    id: kitPath
                    Layout.fillWidth: true
                    placeholderText: qsTr("Full path to a new folder")
                    Accessible.name: placeholderText
                    onTextChanged: if (!handoff.customModel || handoff.review) handoff.problem = ""
                    onAccepted: if (writeKit.enabled) writeKit.click()
                }
                StudioButton { text: qsTr("Browse…"); onClicked: kitParent.open() }
            }
            Text {
                visible: !!handoff.problem || !!handoff.result
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                color: handoff.problem ? Theme.coral : Theme.mint
                text: handoff.problem || qsTr("Exported to %1. See MODEL.md for build and replay instructions.").arg(handoff.result)
                Accessible.role: Accessible.AlertMessage
                Accessible.name: text
            }
            RowLayout {
                Item { Layout.fillWidth: true }
                StudioButton { text: handoff.result ? qsTr("Done") : qsTr("Cancel"); enabled: !handoff.busy; onClicked: handoff.close() }
                StudioButton {
                    id: writeKit
                    text: sharePlan.checked ? qsTr("Export with data") : qsTr("Export source only")
                    kind: "primary"
                    visible: !handoff.result
                    enabled: !handoff.busy && (Qt.platform.os === "wasm" || !!kitPath.text.trim()) && !handoff.result && (!handoff.customModel || (!!handoff.review && shareSource.checked))
                    onClicked: {
                        handoff.problem = ""
                        handoff.busy = true
                        view.call("kit:export", "workbench.export_optimizer", {run: handoff.saved.id, review: handoff.review, expected_plan: handoff.saved.plan_digest, include_data: sharePlan.checked, path: kitPath.text.trim()})
                    }
                }
            }
        }
    }
    FileDialog {
        id: exportDialog
        fileMode: FileDialog.SaveFile
        nameFilters: [qsTr("JSON (*.json)")]
        title: qsTr("Export solved plan")
        onAccepted: {
            const path = view.app.localPath(selectedFile)
            view.call("exported", "workbench.export", {run: view.runId, path: path})
        }
    }

    FileDialog {
        id: rowExport
        property string op
        property var args
        fileMode: FileDialog.SaveFile
        nameFilters: [qsTr("JSON (*.json)")]
        onAccepted: view.call("exported", op, Object.assign({path: view.app.localPath(selectedFile)}, args))
        function begin(words: string, operation: string, what: var) {
            title = words
            op = operation
            args = what
            if (Qt.platform.os === "wasm") accepted(); else open()
        }
    }

    component Row2: Rectangle {
        id: row2
        property bool selected
        property alias title: titleText.text
        property alias detail: detailText.text
        property string score: ""
        readonly property bool showScore: score !== "" && width >= resultScore.implicitWidth + 250
        property bool pickable
        property bool picked
        /// The owning Problem, a link of its own inside the row.
        property string owner: ""
        readonly property bool ownerShown: ownerLink.visible
        signal ownerClicked
        signal clicked
        signal pickToggled
        /// The row's own actions; see ActionMenu.
        property var offers: () => []
        Keys.forwardTo: [offered]
        ContextArea { id: offered; actions: () => row2.offers.call(row2); onOpening: row2.forceActiveFocus() }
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
        Accessible.name: [title, detail, showScore ? score : ""].filter(Boolean).join(", ")
        HoverHandler { id: hover }
        // One handler: a tap on the tick's strip picks, anywhere else opens.
        TapHandler {
            onTapped: point => {
                row2.forceActiveFocus()
                if (row2.pickable && point.position.x > row2.width - 40) row2.pickToggled()
                else if (ownerLink.visible && point.position.x >= ownerLink.x && point.position.x <= ownerLink.x + ownerLink.width) return
                else row2.clicked()
            }
        }
        /// A run's state, when the row is a run.
        property string phase: ""
        property var feasible: null
        Octagon {
            id: mark
            visible: row2.phase !== ""
            x: Theme.space(2)
            anchors.verticalCenter: parent.verticalCenter
            status: row2.phase
            feasible: row2.feasible
        }
        Column {
            anchors.verticalCenter: parent.verticalCenter
            x: mark.visible ? mark.x + mark.width + Theme.space(2) : Theme.space(3)
            width: parent.width - x - Theme.space(3) - (row2.pickable ? 28 : 0)
                   - (ownerLink.visible ? ownerLink.width + 280 : row2.showScore ? resultScore.implicitWidth + Theme.space(3) : 0)
            spacing: 2
            Text { id: titleText; width: parent.width; color: Theme.text; font.pixelSize: Theme.sizeUi; elide: Text.ElideRight; textFormat: Text.PlainText }
            Text { id: detailText; width: parent.width; color: Theme.faint; font.pixelSize: Theme.sizeMeta; elide: Text.ElideRight; textFormat: Text.PlainText }
        }
        Crumb {
            id: ownerLink
            visible: row2.owner !== "" && row2.width > 760
            current: false
            // One column whatever the score beside it takes.
            x: row2.width - 280 - width
            height: parent.height
            verticalAlignment: Text.AlignVCenter
            width: Math.min(220, row2.width * 0.25)
            elide: Text.ElideRight
            text: row2.owner
            onClicked: row2.ownerClicked()
        }
        ScoreReadout {
            id: resultScore
            anchors.right: parent.right
            anchors.rightMargin: Theme.space(3) + (row2.pickable ? 28 : 0)
            anchors.verticalCenter: parent.verticalCenter
            visible: row2.showScore
            value: row2.score
            pixelSize: Theme.sizeMeta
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

    function count(n: int, one: string, many: string): string { return n + " " + (n === 1 ? one : many) }
    function seconds(ms: var): string { return ms === null || ms === undefined ? "" : (ms / 1000).toFixed(1) + " s" }

    /// A search over a list: "N of M" while searching, Escape clears.
    component ListSearch: RowLayout {
        id: search
        property alias text: searchField.text
        property alias results: searchField.results
        property int shown
        property int total
        property bool filtered: false
        property string noun
        property string nouns
        function grab() { searchField.forceActiveFocus() }
        Layout.fillWidth: true
        spacing: Theme.space(2)
        SearchField {
            id: searchField
            Layout.fillWidth: true
            Accessible.name: qsTr("Search %1").arg(search.nouns)
            placeholderText: Accessible.name
            sequences: view.keymap["page.search"] ?? []
        }
        Meta {
            text: search.filtered || searchField.text.trim() ? qsTr("%1 of %2").arg(search.shown).arg(search.total)
                                         : view.count(search.total, search.noun, search.nouns)
        }
    }
    function begin(args: var) { runTable.begin(args) }
    PageViewport {
        anchors.fill: parent
        visible: !tools.current && view.everyRun
        minimumWidth: 700
        minimumHeight: 480
        RunsPane {
            id: runTable
            anchors.fill: parent
            app: view.app
            active: view.visible && view.everyRun && !tools.current
            models: view.models
            problems: view.problems
            keymap: view.keymap
            onAnswered: if (view.everyRun) view.answered = view.place
            onOpenRun: run => { view.leaving(); view.openModel(run.model); view.openRun(run.id) }
            onOpenProblem: id => view.openProblem(id, "")
            onOpenSource: (digest, name) => view.openSource(digest, name)
            onOpenDataset: (id, model) => view.follow({kind: "dataset", id, model})
            onNewDataset: uploadDialog.open()
            onNetworkSettings: view.networkSettings()
            onExperiment: seed => view.beginExperiment(seed)
            onCompareRuns: (model, ids) => { view.leaving(); view.openModel(model); view.picked = ids; view.compare() }
        }
    }
    PageViewport {
        anchors.fill: parent
        id: catalogViewport
        visible: !tools.current && !view.everyRun
        minimumWidth: Math.max(700, catalogBody.Layout.minimumWidth)
        minimumHeight: Math.max(480, catalogBody.Layout.minimumHeight)
        Connections {
            target: view
            function onPlaceChanged() { catalogViewport.contentX = 0; catalogViewport.contentY = 0 }
        }
    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        id: catalogBody

        // Where the view is: Models › a model › a run.
        PageHeader {
            Crumb {
                visible: !!view.owner
                current: false
                Layout.maximumWidth: view.width * 0.22
                elide: Text.ElideRight
                text: view.owner?.name ?? ""
                onClicked: view.openProblem(view.owner.id, "")
            }
            Meta { visible: !!view.owner; text: "›" }
            Crumb {
                text: view.place === "runs" ? qsTr("Runs") : view.place === "profiles" ? qsTr("Profiles") : view.place === "datasets" ? qsTr("Datasets") : qsTr("Models")
                current: view.modelId === ""
                onClicked: if (view.problem) view.openProblem(view.problem.id, view.place === "runs" ? "run" : view.place === "datasets" ? "dataset" : "model"); else view.arrive()
            }
            Meta { text: "›"; visible: view.modelId !== "" }
            Crumb {
                Layout.minimumWidth: 0
                elide: Text.ElideRight
                text: view.card?.name ?? ""
                visible: view.modelId !== ""
                current: !view.datasetId && !view.pane && !view.runId && !view.comparison
                onClicked: { view.leaving(); view.showDataset("") }
            }
            Meta { text: "›"; visible: !!view.datasetId && !view.runId && !view.comparison }
            Crumb {
                Layout.minimumWidth: 0
                elide: Text.ElideRight
                visible: !!view.datasetId && !view.runId && !view.comparison
                text: view.card?.datasets?.find(d => d.id === view.datasetId)?.name ?? view.datasetId
                current: true
            }
            Meta { text: "›"; visible: view.runId !== "" || !!view.comparison }
            Crumb {
                Layout.minimumWidth: 0
                elide: Text.ElideRight
                text: view.comparison ? qsTr("Comparison")
                      : view.run ? (view.run.label ?? qsTr("Run of %1").arg(Theme.when(view.run.created_at))) : ""
                visible: view.runId !== "" || !!view.comparison
                current: true
            }
            Item { Layout.fillWidth: true }
            StudioButton {
                visible: !!view.modelId && !!view.card && !view.comparison
                text: view.runId ? qsTr("Repeat") : qsTr("New run")
                onClicked: view.composeHere(null)
            }
            StudioButton {
                id: planButton
                visible: !!view.modelId && !!view.card && !view.pane && !view.comparison && (!!view.runId || !!view.datasetId)
                enabled: view.runId ? view.run?.id === view.runId && !!view.run?.plan_digest : !!view.roads && !view.roads.blocked
                text: qsTr("Inspect plan")
                onClicked: view.inspect("view")
            }
            StudioButton {
                visible: view.modelId === "" && view.place === "models"
                text: qsTr("New model…")
                onClicked: view.createModel()
            }
            StudioButton {
                visible: view.modelId === "" && view.place === "models"
                kind: "quiet"
                text: qsTr("Register model from folder…")
                onClicked: { registerPopup.path = ""; registerPopup.modelId = ""; registerPopup.open() }
            }
            StudioButton {
                visible: variantEditor.busy
                text: qsTr("Resume edits")
                onClicked: variantEditor.open()
            }
            Meta {
                // The status bar counts jobs too; an open record needs the room.
                visible: !view.modelId || view.width > 900
                Layout.maximumWidth: Math.max(0, view.width - 550)
                text: view.status ? qsTr("Engine %1  ·  %2 solving  ·  %3 queued  ·  %4")
                                    .arg(view.status.engine.version).arg(view.app.activeJobs)
                                    .arg(view.app.queuedJobs).arg(view.count(view.status.parallel_solves, qsTr("slot"), qsTr("slots"))) : ""
            }
            InspectorToggle { visible: !!view.modelId; subject: qsTr("model inspector"); split: modelSplit }
        }

        // The catalog: every model in one table.
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.leftMargin: Theme.space(6)
            Layout.rightMargin: Theme.space(6)
            visible: view.modelId === ""
            spacing: 0
            RowLayout {
                Layout.topMargin: Theme.space(3)
                visible: view.listing && (!view.profiles || view.records.length > 0)
                IconButton { visible: !view.profiles; glyph: "plus"; text: qsTr("New dataset"); sequence: view.keymap["page.import"]?.[0] ?? ""; onClicked: uploadDialog.open() }
                IconButton {
                    act: view.profiles ? profileTable.act.begin : datasetTable.act.begin
                    ink: Theme.mint
                }
                IconButton {
                    act: view.profiles ? profileTable.act.open : datasetTable.act.open
                    text: view.profiles ? qsTr("Open profile") : qsTr("Open dataset")
                }
                ListSearch {
                    id: recordSearch
                    results: view.profiles ? profileTable : datasetTable
                    noun: view.profiles ? qsTr("profile") : qsTr("dataset")
                    nouns: view.profiles ? qsTr("profiles") : qsTr("datasets")
                    shown: view.shownRecords.length
                    total: view.records.length
                    filtered: view.selectedTag !== ""
                }
                ComboBox {
                    visible: !view.profiles && view.datasetTags.length > 0
                    Layout.preferredWidth: 200
                    Accessible.name: qsTr("Filter by exact dataset tag")
                    model: [qsTr("All tags")].concat(view.datasetTags)
                    currentIndex: view.datasetTags.indexOf(view.selectedTag) + 1
                    onActivated: index => view.selectedTag = index ? view.datasetTags[index - 1] : ""
                }
            }
            RemovalBar {
                id: removal
                property string model: ""
                /// The number of runs the question named.
                property int uses: 0
                Layout.fillWidth: true
                Layout.topMargin: Theme.space(3)
                app: view.app
                kind: view.profiles ? "profile" : "dataset"
                onKindChanged: subject = ""
                onKept: if (view.profiles) profileTable.grab(); else datasetTable.grab()
                onFollow: link => view.follow(link)
                onConfirmed: token => {
                    const args = {confirmed: true, impact_token: token}
                    if (view.profiles) view.change("catalog", "workbench.profile_delete", Object.assign({model, profile: subject}, args))
                    else view.change("catalog", "workbench.dataset_delete", Object.assign({dataset: subject, expected_runs: uses}, args))
                    leave()
                }
            }
            Caption {
                Layout.fillWidth: true
                Layout.topMargin: Theme.space(3)
                visible: view.notice !== ""
                wrapMode: Text.WrapAnywhere
                elide: Text.ElideNone
                color: view.mishap ? Theme.coral : Theme.mint
                text: view.notice
                Accessible.role: Accessible.AlertMessage
                Accessible.name: text
            }
            Vacancy {
                Layout.fillWidth: true
                Layout.fillHeight: true
                visible: view.listing && !view.shownRecords.length && view.indexed
                title: view.records.length ? qsTr("No matches") : view.profiles ? qsTr("Profiles") : qsTr("Datasets")
                actions: [{ text: view.records.length ? qsTr("Clear filters") : view.profiles ? qsTr("Browse models") : qsTr("New dataset…"), kind: "primary" }]
                onTriggered: {
                    if (view.records.length) { recordSearch.text = ""; view.selectedTag = "" }
                    else if (view.profiles) view.browseModels()
                    else uploadDialog.open()
                }
            }
            DatasetsPane {
                id: datasetTable
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.topMargin: Theme.space(3)
                visible: view.listing && !view.profiles && view.shownRecords.length > 0
                active: visible && view.visible
                app: view.app
                records: view.profiles ? [] : view.shownRecords
                onOpenDataset: record => { view.leaving(); view.openModel(record.model_id); view.showDataset(record.id) }
                onCompose: args => view.compose(args)
                onNetworkSettings: view.networkSettings()
                onExperiment: seed => view.beginExperiment(seed)
                onOpenProblem: id => view.openProblem(id, "")
                onChange: (tag, op, args) => view.change(tag, op, args)
                onExportTo: (title, op, args) => rowExport.begin(title, op, args)
                onRemove: record => view.removeRecord(record)
            }
            ProfileTable {
                id: profileTable
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.topMargin: Theme.space(3)
                visible: view.profiles && view.shownRecords.length > 0
                app: view.app
                records: view.profiles ? view.shownRecords : []
                onOpenProfile: record => { view.leaving(); view.openModel(record.model_id); profileEditor.selected = record.id }
                onCompose: args => view.compose(args)
                onChange: (tag, op, args) => view.change(tag, op, args)
                onExportTo: (title, op, args) => rowExport.begin(title, op, args)
                onRemove: record => view.removeRecord(record)
            }
            RowLayout {
                Layout.topMargin: Theme.space(3)
                visible: view.place === "models" && view.models.length > 0
                IconButton { act: modelTable.act.begin; ink: Theme.mint }
                IconButton { act: modelTable.act.open; text: qsTr("Open model") }
                ListSearch {
                    id: modelSearch
                    results: modelTable
                    noun: qsTr("model")
                    nouns: qsTr("models")
                    shown: view.shownModels.length
                    total: view.models.length
                    onTextChanged: view.modelQuery = text
                }
            }
            Vacancy {
                Layout.fillWidth: true
                Layout.fillHeight: true
                visible: view.place === "models" && view.models.length > 0 && !view.shownModels.length
                title: qsTr("No matches")
                actions: [{ text: qsTr("Clear filters"), kind: "primary" }]
                onTriggered: modelSearch.text = ""
            }
            ModelTable {
                id: modelTable
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.topMargin: Theme.space(3)
                visible: view.place === "models" && view.shownModels.length > 0
                active: visible && view.visible
                app: view.app
                records: view.place === "models" ? view.shownModels : []
                onOpenModel: record => { view.leaving(); view.openModel(record.id) }
                onTurnTo: (record, page) => view.turnTo(record, page)
                onCompose: args => view.compose(args)
            }
            Vacancy {
                visible: view.place === "models" && !view.models.length && view.indexed
                Layout.fillHeight: true
                Layout.fillWidth: true
                title: qsTr("Models")
                actions: [{ text: qsTr("Register model from folder…"), kind: "primary" }]
                onTriggered: { registerPopup.path = ""; registerPopup.modelId = ""; registerPopup.open() }
            }
        }

        InspectorSplit {
            id: modelSplit
            visible: view.modelId !== ""
            minimumStackHeight: 560
            // Another record opens on what it is, not on its details.
            readonly property string subject: view.modelId + view.datasetId + view.runId
            onSubjectChanged: inspecting = false
            available: !view.trending
            minimumSide: 380
            minimumCanvas: 620
            inset: 0

            details: ScrollView {
                id: modelTools
                rightPadding: Theme.space(3)
                bottomPadding: 0
                contentWidth: availableWidth
                clip: true
                ColumnLayout {
                    width: modelTools.availableWidth
                    spacing: Theme.space(2)
                    Item { Layout.preferredHeight: Theme.space(2) }
                    Caption {
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.space(4)
                        Layout.rightMargin: Theme.space(4)
                        visible: view.notice !== "" && !!view.runId
                        wrapMode: Text.WordWrap
                        elide: Text.ElideNone
                        color: view.mishap ? Theme.coral : Theme.mint
                        text: view.notice
                        Accessible.role: Accessible.AlertMessage
                        Accessible.name: text
                    }
                    ResultFacts {
                        id: trace
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.space(4)
                        Layout.rightMargin: Theme.space(4)
                        visible: !!view.run && !!view.runId && !view.comparison
                        app: view.app
                        run: view.run
                        card: view.card
                        explained: view.explained
                        problems: view.problems
                        onExplain: args => view.explain(args)
                        onLocate: ids => { modelSplit.inspecting = false; resultPane.locate(ids) }
                        onUnexplain: { view.latestRead.explained = ++view.readSequence; view.explained = null }
                        onFiled: view.refresh()
                        onOpenProblem: id => view.openProblem(id, "")
                        onOpenExperiment: id => view.openExperiment(id, view.runId)
                        onOpenDataset: id => { view.leaving(); view.showDataset(id) }
                        onOpenSource: (digest, name) => view.openSource(digest, name)
                    }
                    Caption {
                        Layout.margins: Theme.space(4)
                        visible: !view.card
                        text: view.modelId === "" ? qsTr("Choose a model.") : qsTr("Describing the model…")
                    }
                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.space(6)
                        Layout.rightMargin: Theme.space(6)
                        visible: !!view.card && (!view.runId || !!view.comparison)
                        spacing: Theme.space(2)
                        ColumnLayout {
                            Layout.fillWidth: true
                            visible: !view.comparison
                            spacing: Theme.space(2)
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
                                        text: qsTr("Edit variant…")
                                        onClicked: variantEditor.begin(view.modelId, view.card.source, view.card.build_identity)
                                    }
                                    StudioButton {
                                        text: qsTr("Build again")
                                        onClicked: { registerPopup.path = view.card.source; registerPopup.modelId = view.modelId; registerPopup.open() }
                                    }
                                    StudioButton { kind: "quiet"; text: qsTr("Remove…"); onClicked: { purge.checked = !view.card?.build; view.removing = true } }
                                }
                                Caption {
                                    visible: view.card?.build === ""
                                    text: qsTr("Engine unavailable. Build again to run this model.")
                                    Layout.fillWidth: true
                                    wrapMode: Text.WordWrap
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: Theme.space(2)
                                    visible: view.removing
                                    CheckBox {
                                        id: purge
                                        enabled: !!view.card?.build
                                        text: qsTr("Also delete the model and its data")
                                    }
                                    Caption {
                                        Layout.fillWidth: true
                                        wrapMode: Text.WordWrap
                                        elide: Text.ElideNone
                                        color: purge.checked ? Theme.coral : Theme.text
                                        text: purge.checked ? qsTr("Delete the definition, datasets, runs and profiles? Project files stay.") : qsTr("Remove only the engine? Keep the definition, datasets, runs and profiles.")
                                    }
                                    RemovalImpact { id: modelImpact; app: view.app; kind: "model"; subject: view.removing ? view.modelId : ""; onFollow: link => view.follow(link) }
                                    RowLayout {
                                        StudioButton { text: purge.checked ? qsTr("Delete model and data") : qsTr("Remove engine"); enabled: modelImpact.allowed; onClicked: view.call("removed", "workbench.model_remove", {model: view.modelId, keep_data: !purge.checked, confirmed: true, impact_token: modelImpact.token}) }
                                        StudioButton { kind: "quiet"; text: qsTr("Cancel"); onClicked: view.removing = false }
                                    }
                                }
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Theme.space(2)
                                Item { Layout.fillWidth: true }
                                StudioButton { kind: "quiet"; text: qsTr("Profiles"); onClicked: { view.runId = ""; view.run = null; view.comparison = null; view.pane = "profiles" } }
                                StudioButton { kind: "quiet"; text: qsTr("New dataset…"); onClicked: uploadDialog.open() }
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
                                    onClicked: { view.leaving(); view.showDataset(modelData.id) }
                                    offers: () => [{text: qsTr("Open"), icon: "maximize-2", sequence: "Return", run: () => clicked()},
                                                   {text: qsTr("New run"), icon: "play", run: () => view.compose({model: view.modelId, dataset: modelData.id, problem: view.origin.problem})}, "-",
                                                   {text: qsTr("Copy ID"), icon: "copy", run: () => view.app.copyText(modelData.id)}]
                                }
                            }
                            RoadNotice { Layout.fillWidth: true; roads: view.roads; onNetworkSettings: view.networkSettings() }
                            StudioButton {
                                visible: !!view.datasetId
                                kind: "quiet"
                                text: qsTr("Clear input")
                                onClicked: view.showDataset("")
                            }
                            ProblemPicker {
                                Layout.fillWidth: true
                                visible: !!view.datasetId && !view.problem
                                app: view.app
                                problems: view.problems
                                value: view.chosen
                                onChosen: problem => view.chosen = problem
                            }
                        }
                        Caption { Layout.fillWidth: true; wrapMode: Text.WordWrap; elide: Text.ElideNone; color: view.mishap ? Theme.coral : Theme.mint; text: view.notice; visible: view.notice !== "" }
                        Rule { visible: !view.comparison }
                        RowLayout {
                            Layout.fillWidth: true
                            Item { Layout.fillWidth: true }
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
                                visible: view.picked.length >= 2 && !view.comparison
                                text: qsTr("Compare %1").arg(view.picked.length)
                                onClicked: view.compare()
                            }
                            StudioButton {
                                visible: view.picked.length > 0 && !view.comparison
                                text: qsTr("Clear")
                                onClicked: view.picked = []
                            }
                        }
                        ListSearch {
                            id: runSearch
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
                                phase: modelData.status
                                feasible: modelData.feasible ?? null
                                title: [modelData.dataset_name ?? qsTr("Deleted dataset"), modelData.label].filter(Boolean).join("  ·  ")
                                score: modelData.score ?? ""
                                detail: view.runDetail(modelData, !showScore)
                                onClicked: view.openRun(modelData.id)
                                offers: () => [{text: qsTr("Open"), icon: "maximize-2", sequence: "Return", run: () => clicked()},
                                               {text: qsTr("Repeat"), icon: "copy", run: () => view.compose({from_run: modelData.id, problem: view.problem?.id})},
                                               {text: qsTr("Mark to compare"), checked: picked, applies: pickable, run: () => pickToggled()}, "-",
                                               {text: qsTr("Copy ID"), icon: "copy", run: () => view.app.copyText(modelData.id)}]
                            }
                        }
                        Item { Layout.preferredHeight: Theme.space(4) }
                    }
                }
            }
            primary: Item {
                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: Theme.space(3)
                    visible: !!view.runId && !view.comparison
                    spacing: Theme.space(2)
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Theme.space(3)
                        Octagon { visible: !!view.run; status: view.run?.status ?? ""; feasible: view.run?.feasible ?? null }
                        ScoreReadout { visible: !!value; value: view.run?.score ?? "" }
                        Meta { visible: text !== "" && parent.width > 700; font.family: view.app.monoFamily; text: view.seconds(view.run?.elapsed_ms) }
                        TextField {
                            id: label
                            property string pending: ""
                            property string original: ""
                            property bool editing: false
                            readonly property string saved: view.run?.label ?? ""
                            readonly property bool conflict: editing && original !== saved
                            function resetName() {
                                pending = ""
                                editing = false
                                text = saved
                            }
                            enabled: !pending
                            onSavedChanged: if (!editing) text = saved
                            onTextEdited: {
                                if (!editing) original = saved
                                editing = true
                            }
                            Layout.fillWidth: true
                            Layout.minimumWidth: 120
                            Layout.maximumWidth: 280
                            placeholderText: qsTr("Name this run")
                            Accessible.name: qsTr("Run name")
                            onAccepted: if (renameRun.enabled) renameRun.clicked()
                        }
                        StudioButton {
                            id: renameRun
                            visible: label.editing
                            text: qsTr("Rename")
                            enabled: label.editing && !label.pending && !label.conflict
                            onClicked: {
                                label.pending = "rename:" + (++view.readSequence)
                                view.call(label.pending, "workbench.run_update", {run: view.runId, label: label.text, expected_label: label.original})
                            }
                        }
                        Item { Layout.fillWidth: true }
                        StudioButton {
                            visible: view.run?.status === "queued" || view.run?.status === "solving"
                            text: qsTr("Cancel")
                            onClicked: view.call("changed", "workbench.cancel", {run: view.runId})
                        }
                        StudioButton {
                            visible: !!view.run?.plan_digest && view.run?.status !== "solving"
                            enabled: view.run?.id === view.runId
                            text: qsTr("Export…")
                            onClicked: exports.popup(this, 0, height)
                            Menu {
                                id: exports
                                MenuItem { text: qsTr("Plan…"); onTriggered: Qt.platform.os === "wasm" ? exportDialog.accepted() : exportDialog.open() }
                                MenuItem {
                                    text: qsTr("Optimizer…")
                                    enabled: view.run?.status === "completed"
                                    onTriggered: {
                                        handoff.saved = view.run
                                        handoff.customModel = view.card?.kind === "custom"
                                        handoff.review = null
                                        shareSource.checked = false
                                        handoff.result = ""
                                        handoff.problem = ""
                                        sharePlan.checked = false
                                        kitPath.clear()
                                        handoff.open()
                                        if (handoff.customModel) {
                                            handoff.busy = true
                                            view.call("kit:preview", "workbench.optimizer_preview", {run: handoff.saved.id})
                                        }
                                    }
                                }
                            }
                        }
                    }
                    RowLayout {
                        visible: label.conflict && !label.pending
                        Layout.fillWidth: true
                        Caption {
                            Layout.fillWidth: true
                            textFormat: Text.PlainText
                            wrapMode: Text.Wrap
                            elide: Text.ElideNone
                            text: qsTr("Saved name: %1").arg(label.saved || qsTr("unnamed"))
                        }
                        StudioButton { text: qsTr("Use saved name"); onClicked: { label.resetName(); view.notice = "" } }
                        StudioButton { text: qsTr("Keep my draft"); onClicked: { label.original = label.saved; view.notice = "" } }
                    }
                    ResultPane {
                        id: resultPane
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        app: view.app
                        run: view.run
                        active: view.visible && !!view.runId && !view.comparison && !tools.current
                        searchKeys: view.keymap["page.search"] ?? []
                        onNetworkSettings: view.networkSettings()
                        onManageMaps: view.manageMaps()
                    }
                }
                ComparePane {
                    anchors.fill: parent
                    visible: !!view.comparison
                    report: view.comparison
                    onOpenRun: id => view.openRun(id)
                }
                TrendsPane {
                    anchors.fill: parent
                    visible: view.trending
                    report: view.trends
                    onInspect: id => view.openRun(id)
                }
                ScrollView {
                    id: runScroll
                    anchors.fill: parent
                    visible: !view.runId && !view.comparison && !view.trending
                    rightPadding: Theme.space(3)
                    bottomPadding: Theme.space(3)
                    contentWidth: availableWidth
                    clip: true
                    ColumnLayout {
                        width: runScroll.contentWidth
                        spacing: Theme.space(3)
                        Item { Layout.preferredHeight: Theme.space(1) }
                        ColumnLayout {
                            Layout.fillWidth: true
                            Layout.margins: Theme.space(5)
                            visible: !!view.card && !view.runId && !view.comparison && !view.pane && !view.datasetId
                            spacing: Theme.space(3)
                            Caption {
                                Layout.fillWidth: true
                                wrapMode: Text.WrapAnywhere
                                elide: Text.ElideNone
                                text: [view.card?.id, view.card?.version, view.card?.build, view.card?.source].filter(Boolean).join("  ·  ")
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 0
                                Repeater {
                                    model: view.card?.constraints ?? []
                                    delegate: RuleRow { Layout.fillWidth: true }
                                }
                            }
                        }
                        DatasetPane {
                            id: datasetPage
                            Layout.minimumWidth: 0
                            originProblem: view.origin
                            Layout.fillWidth: true
                            Layout.leftMargin: Theme.space(6)
                            Layout.rightMargin: Theme.space(6)
                            visible: view.runId === "" && !view.comparison && view.pane === "" && view.datasetId !== ""
                            app: view.app
                            datasetId: visible ? view.datasetId : ""
                            onFollow: link => view.follow(link)
                            onOpened: id => {
                                if (!id) {
                                    const deleted = new Set((dataset?.runs ?? []).map(r => r.id))
                                    view.picked = view.picked.filter(r => !deleted.has(r))
                                    view.refreshCatalog()
                                } else {
                                    view.reloadModel()
                                }
                                view.showDataset(id)
                            }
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
                            onFollow: link => view.follow(link)
                        }
                    }
                }
            }
        }
    }
    }
}
