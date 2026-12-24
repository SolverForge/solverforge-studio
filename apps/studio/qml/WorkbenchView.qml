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
    /// The profile version the Problem uses for this model, if it chose one.
    property var preference: null
    signal openProblem(string id, string tab)
    signal openExperiment(string id, string run)
    signal openSource(string digest, string name)
    /// The page is about to show another record: Back returns here.
    signal leaving()
    onOriginChanged: loadPreference()
    onCardChanged: if (card) {
        loadPreference()
        if (draft) { preview = null; latestRead.preview = ++readSequence; previewDelay.restart() }
    }
    function loadPreference() {
        preference = null
        if (origin.problem && modelId) call("preference", "problem.targets", {problem: origin.problem, kind: "model"})
    }
    function snapshot(): var {
        return {problem, chosen, modelId, runId, datasetId, pane, optimizerKey, profile: profileEditor.selected, models: modelSearch.text, records: recordSearch.text, tag: selectedTag, inputs: datasetSearch.text, runs: runSearch.text, query: allRunSearch.text, owner: runOwner.value, y: allRunList.contentY}
    }
    function restore(was: var) {
        arrive()
        problem = was.problem
        chosen = was.chosen
        modelSearch.text = was.models ?? ""
        recordSearch.text = was.records ?? ""
        selectedTag = was.tag ?? ""
        allRunSearch.text = was.query
        runOwner.value = was.owner
        allRunList.forceLayout()
        allRunList.contentY = was.y
        if (!was.modelId) return
        openModel(was.modelId)
        datasetSearch.text = was.inputs ?? ""
        runSearch.text = was.runs ?? ""
        if (was.profile) profileEditor.selected = was.profile
        if (was.runId) openRun(was.runId)
        else if (was.datasetId) showDataset(was.datasetId)
        optimizerKey = was.optimizerKey ?? ""
        if (was.pane) pane = was.pane
    }
    function registerModel() {
        registerPopup.path = ""
        registerPopup.modelId = ""
        registerPopup.open()
    }
    required property AppController app
    property var models: []
    readonly property bool narrowCatalog: width < 960
    /// The place whose index the service has answered since the last arrival.
    /// Until then an empty list is unloaded, not empty: the page keeps its
    /// surface instead of flashing the wallpaper and an empty state.
    property string answered: ""
    readonly property bool indexed: answered === place && !!status
    readonly property bool vacant: modelId === "" && indexed && (listing ? !shownRecords.length
                                         : everyRun ? !allRuns.length : !models.length)
    property string modelId: ""
    property var card: null
    property string datasetId: ""
    property var roads: null
    property var preview: null
    readonly property bool canMeasure: !!preview && !!roads && (!roads.due || !roads.blocked)
    property string optimizerKey: ""
    readonly property var alternatives: (card?.version_choices ?? []).filter(c => !c.current)
    readonly property var optimizer: alternatives.find(c => JSON.stringify(c.version) === optimizerKey)?.version ?? null
    readonly property string draft: !datasetId || !card || (optimizerKey && !optimizer) ? "" : JSON.stringify(runArguments())
    onDraftChanged: {
        preview = null
        latestRead.preview = ++readSequence
        if (draft) previewDelay.restart()
    }
    Timer {
        id: previewDelay
        interval: 180
        onTriggered: if (view.draft) view.call("preview", "workbench.settings", JSON.parse(view.draft))
    }
    onVisibleChanged: {
        if (!visible) experimentTarget = null
        else if (datasetId) openDataset(datasetId)
    }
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
    readonly property bool groupedRecords: recordSearch.text.trim() === ""
    readonly property var listedRecords: groupedRecords
        ? shownRecords.slice().sort((a, b) => (a.model_name ?? "").localeCompare(b.model_name ?? "")) : shownRecords
    function modelTone(id: string): color {
        return Theme.seriesColor(Math.max(0, models.findIndex(m => m.id === id)))
    }
    property string selectedTag: ""
    property var allRuns: []
    property var execution: null
    property int executionOffset: 0
    property bool moreExecutions: false
    function executionPage(offset: int) {
        executionOffset = offset
        execution = null
        call("allRuns", "workbench.runs", {})
    }
    property string allRunQuery: ""
    readonly property bool everyRun: place === "runs" && modelId === ""
    readonly property var shownAllRuns: found(allRuns.filter(r => runOwner.accepts(r)), allRunQuery, r => [
        (r.file ?? r.dataset_name ?? "") + " " + (r.label || r.kind) + " " + (r.problem_name ?? ""),
        (r.project_name ?? models.find(m => m.id === r.model)?.name ?? r.model) + " " + r.status, runDetail(r)])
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

    property int readSequence: 0
    property var latestRead: ({})
    function call(tag: string, op: string, args: var) {
        if (tag === "allRuns") args.execution_offset = executionOffset
        if (["models", "model", "run", "runs", "allRuns", "execution", "preview", "explained", "preference", "roads", "trends"].includes(tag)) {
            latestRead[tag] = ++readSequence
            tag = tag + "#" + readSequence
        }
        if (["workbench.solve", "workbench.evaluate"].includes(op)) args = Object.assign({}, args, origin)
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
        if (everyRun)
            call("allRuns", "workbench.runs", {})
        if (modelId !== "")
            call("runs", "workbench.runs", {model: modelId, problem: problem?.id})
        if (runId !== "")
            call("run", "workbench.run", {run: runId, max_matches: 3})
    }
    function openModel(id: string) {
        datasetSearch.text = ""
        runSearch.text = ""
        resetLimits()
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
        if (datasetId !== id) resetLimits()
        latestRead.roads = ++readSequence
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
    function reloadModel() { call("model", "workbench.model", {model: modelId, include_versions: true}) }
    function refreshCatalog() {
        call("models", "workbench.models", listing ? {list: place} : {})
        if (everyRun) call("allRuns", "workbench.runs", {})
        if (modelId) {
            reloadModel()
            call("runs", "workbench.runs", {model: modelId, problem: problem?.id})
        }
    }
    // A destination always opens its index, including a second click from a detail.
    function arrive() {
        tools.leave()
        latestRead = ({})
        execution = null
        executionOffset = 0
        answered = ""
        if (modelId) resetLimits()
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
        allRunSearch.text = ""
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
            freeze.text = cutoff
            view.reloadModel()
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
        enabled: view.visible && !tools.current && !view.typing
        onActivated: view.focusSearch()
    }
    Shortcut { sequences: view.keymap["page.import"] ?? []; enabled: view.visible && !tools.current && !view.typing && view.modelId !== ""; onActivated: uploadDialog.open() }
    Shortcut {
        sequences: view.keymap["page.solve"] ?? []
        enabled: view.visible && !tools.current && !view.typing && view.runId === "" && view.datasetId !== "" && view.canMeasure
        onActivated: view.start(true)
    }
    Shortcut { sequences: view.keymap["page.replan"] ?? []; enabled: view.visible && !tools.current && !view.typing && planButton.enabled && planButton.visible; onActivated: view.inspect("edits") }
    Shortcut { sequences: view.keymap["page.trace"] ?? []; enabled: view.visible && !tools.current && !view.typing && !!view.run && !view.comparison; onActivated: trace.start() }
    Shortcut { sequences: view.keymap["go.dataset"] ?? []; enabled: view.visible && !tools.current && !view.typing && view.modelId !== ""; onActivated: view.showDataset(view.datasetId) }

    function profileChoice0() { profileChoice.currentIndex = 0 }
    function resetLimits() {
        optimizerKey = ""
        freeze.clear()
        limit.clear()
        idleLimit.clear()
        priority.value = 5
        profileChoice.currentIndex = 0
    }
    function runArguments(): var {
        const args = Object.assign({dataset: datasetId}, origin)
        if (freeze.visible && freeze.text.trim()) {
            const until = freeze.text.trim().replace(/^[0-9]{4}-[0-9]{2}-[0-9]{2}[tT ]([0-9]{2}):?([0-9]{2})$/, (all, hour, minute) => all.slice(0, 10) + "T" + hour + ":" + minute)
            args.overrides = {solve: {freeze_before: until}}
        }
        const solve = args.overrides?.solve ?? {}
        if (limit.text && limit.acceptableInput) solve.seconds = Number(limit.text)
        if (idleLimit.text && idleLimit.acceptableInput) solve.unimproved_seconds = Number(idleLimit.text)
        args.overrides = {solve: solve}
        if (optimizer) Object.assign(args, optimizer)
        else if (profileChoice.currentIndex > 0) args.profile = card.profiles[profileChoice.currentIndex - 1]?.id
        return args
    }
    function start(solving: bool) {
        if (!canMeasure) return
        notice = ""
        if ((limit.text && !limit.acceptableInput) || (idleLimit.text && !idleLimit.acceptableInput)) {
            notice = qsTr("Enter positive whole seconds or leave the limit blank.")
            return
        }
        const args = JSON.parse(draft)
        args.preview_token = preview.preview_token
        if (solving) args.priority = priority.value
        call("started", solving ? "workbench.solve" : "workbench.evaluate", args)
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
        identity.expanded = false
    }
    function pick(id: string) {
        picked = picked.includes(id) ? picked.filter(p => p !== id) : picked.concat([id])
    }
    function compare() {
        call("compared", "workbench.compare", {runs: picked})
    }
    function explain(args: var) {
        call("explained", "workbench.explain", Object.assign({run: runId, limit: 200}, args))
    }
    function fail(reply: var) { notice = reply.error ?? qsTr("The service did not answer") }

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
                if (reply.code === "stale_preview") { view.preview = null; view.reloadModel() }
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
            case "preference": {
                const own = reply.items.find(m => m.id === view.modelId)
                view.preference = own?.profile ? own : null
                break
            }
            case "preferred": view.loadPreference(); view.profileChoice0(); break
            case "trends": if (reply.model_id === view.modelId) view.trends = reply; break
            case "status": view.status = reply.status; break
            case "model":
                if (reply.model.id !== view.modelId) return
                view.card = reply.model
                view.showExperimentPlan()
                break
            case "preview":
                if (reply.input.dataset === view.datasetId && reply.model === (view.optimizer?.model ?? view.modelId)) view.preview = reply
                break
            case "roads": if (reply.roads.dataset === view.datasetId) view.roads = reply.roads; break
            case "execution":
                view.execution = reply.execution
                break
            case "allRuns": {
                view.moreExecutions = reply.more_executions ?? false
                const rows = reply.runs.concat(reply.executions ?? []).sort((a,b) => Number(b.created_at) - Number(a.created_at))
                // The list is polled; the reader's place in it is theirs.
                if (JSON.stringify(view.allRuns) !== JSON.stringify(rows)) {
                    const y = allRunList.contentY
                    view.allRuns = rows
                    allRunList.forceLayout()
                    allRunList.contentY = Math.max(0, Math.min(y, allRunList.contentHeight - allRunList.height))
                }
                if (view.everyRun) view.answered = view.place
                break
            }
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
            case "started":
                if (reply.run.dataset !== view.datasetId) return
                if (reply.run.kind === "solve") view.resetLimits()
                view.openRun(reply.run.id)
                view.refresh()
                break
            case "changed": view.refresh(); break
            case "exported": view.notice = qsTr("Exported to %1").arg(reply.path); break
            case "compared": view.comparison = reply; break
            case "explained": if (reply.run_id === view.runId) view.explained = reply; break
            case "removed": view.arrive(); break
            }
        }
    }

    Timer {
        // Catch renames and short external jobs that started and ended between polls.
        interval: 5000
        repeat: true
        running: view.visible && view.everyRun
        onTriggered: view.call("allRuns", "workbench.runs", {})
    }

    WorkPage {
        id: uploadDialog
        readonly property var demos: view.card?.demo_info ?? []
        readonly property bool pasting: sourcePicker.currentIndex === 1
        readonly property var demo: demos[sourcePicker.currentIndex - 2] ?? null
        property var report: null
        property string problem: ""
        property string pending: ""
        property int serial: 0
        readonly property bool busy: pending !== ""
        function submit(save: bool) {
            if (busy) return
            const args = {model: view.modelId}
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
                if (!uploadDialog.busy || tag !== uploadDialog.pending) return
                uploadDialog.pending = ""
                const reply = JSON.parse(text)
                if (!reply.ok) {
                    uploadDialog.report = null
                    uploadDialog.problem = reply.error
                } else if (reply.dataset) {
                    uploadDialog.close()
                    if (reply.dataset.model_id !== view.modelId) return
                    view.reloadModel()
                    view.showDataset(reply.dataset.id)
                } else {
                    uploadDialog.report = reply
                }
            }
        }
        deck: tools
        origin: view.card?.name ?? qsTr("Datasets")
        destinationName: qsTr("New dataset")
        guarded: busy
        facts: [[qsTr("Profile"), view.card?.default_profile ?? "—"],
                [qsTr("Existing datasets"), view.card?.datasets?.length ?? 0],
                [qsTr("Source"), sourcePicker.currentText]]
        onOpened: {
            sourcePicker.currentIndex = 0
            filePath.clear()
            pastedPlan.clear()
            datasetName.clear()
            report = null
            problem = ""
            filePath.forceActiveFocus()
        }
        body: ColumnLayout {
            spacing: Theme.space(3)
            Heading { text: qsTr("Source") }
            ComboBox {
                id: sourcePicker
                Layout.fillWidth: true
                enabled: !uploadDialog.busy
                Accessible.name: qsTr("Dataset source")
                model: [qsTr("JSON file"), qsTr("Paste JSON")].concat(uploadDialog.demos.map(d => qsTr("Demo · %1").arg(d.name)))
                onActivated: {
                    uploadDialog.report = null
                    uploadDialog.problem = ""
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
                    onTextChanged: { uploadDialog.report = null; uploadDialog.problem = "" }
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
                    onTextChanged: { uploadDialog.report = null; uploadDialog.problem = "" }
                    onAccepted: if (text.trim()) uploadDialog.submit(false)
                }
                StudioButton { text: qsTr("Choose…"); enabled: !uploadDialog.busy; onClicked: jsonChooser.open() }
            }
            Caption {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                elide: Text.ElideNone
                color: uploadDialog.problem || uploadDialog.report?.valid === false ? Theme.coral : Theme.muted
                text: uploadDialog.busy ? (uploadDialog.demo ? qsTr("Creating dataset…") : qsTr("Checking with SolverForge…")) : uploadDialog.problem ||
                      (uploadDialog.demo ? qsTr("A new dataset from the model’s demo.") :
                      !uploadDialog.report ? qsTr("Check the dataset before saving. Nothing has been imported.") :
                       !uploadDialog.report.valid ? qsTr("Fix the errors below and check again.") :
                       uploadDialog.report.score ? qsTr("%1 · %2 · %3").arg(uploadDialog.report.profile).arg(uploadDialog.report.feasible ? qsTr("Feasible") : qsTr("Infeasible")).arg(uploadDialog.report.score) : qsTr("Readable dataset · not scored"))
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
            onAccepted: kitPath.text = view.app.localPath(selectedFolder).replace(/[\\/]$/, "") + "/" + handoff.saved.model + "-kit"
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
                visible: !handoff.result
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
            }
            RowLayout {
                Item { Layout.fillWidth: true }
                StudioButton { text: handoff.result ? qsTr("Done") : qsTr("Cancel"); enabled: !handoff.busy; onClicked: handoff.close() }
                StudioButton {
                    id: writeKit
                    text: sharePlan.checked ? qsTr("Export with data") : qsTr("Export source only")
                    kind: "primary"
                    visible: !handoff.result
                    enabled: !handoff.busy && !!kitPath.text.trim() && !handoff.result && (!handoff.customModel || (!!handoff.review && shareSource.checked))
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

    component Row2: Rectangle {
        id: row2
        property bool selected
        property alias title: titleText.text
        property alias detail: detailText.text
        property string score: ""
        readonly property bool showScore: score !== "" && width >= resultScore.implicitWidth + 250
        property color tone: Theme.text
        property bool pickable
        property bool picked
        /// The owning Problem, a link of its own inside the row.
        property string owner: ""
        readonly property bool ownerShown: ownerLink.visible
        signal ownerClicked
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
        /// A run's state as a shape, the witnesses' vocabulary: a ring once
        /// settled, a filled dot while moving, a square when it failed.
        property string phase: ""
        Rectangle {
            id: mark
            visible: row2.phase !== ""
            x: Theme.space(3)
            y: titleText.y + titleText.parent.y + (titleText.height - height) / 2
            width: 8
            height: 8
            radius: row2.phase === "failed" ? 0 : 4
            color: row2.phase === "ring" ? "transparent" : row2.tone
            border.width: 1.5
            border.color: row2.tone
        }
        Column {
            anchors.verticalCenter: parent.verticalCenter
            x: Theme.space(3) + (mark.visible ? 8 + Theme.space(2) : 0)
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

    function tone(status: string): color {
        return status === "completed" ? Theme.mint
             : status === "solving" || status === "queued" ? Theme.amber
             : status === "incomplete" ? Theme.blue : Theme.coral
    }
    function shape(status: string): string {
        return status === "completed" || status === "incomplete" ? "ring"
             : status === "solving" || status === "queued" ? "moving" : "failed"
    }
    function count(n: int, one: string, many: string): string { return n + " " + (n === 1 ? one : many) }
    function seconds(ms: var): string { return ms === null || ms === undefined ? "" : (ms / 1000).toFixed(1) + " s" }

    /// A search over a list: "N of M" while searching, Escape clears.
    component ListSearch: RowLayout {
        id: search
        property alias text: searchField.text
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
    component Cell: Text {
        Layout.preferredWidth: 140
        color: Theme.muted
        font.pixelSize: Theme.sizeUi
        textFormat: Text.PlainText
        elide: Text.ElideRight
    }

    PageViewport {
        anchors.fill: parent
        id: catalogViewport
        visible: !tools.current
        minimumWidth: Math.max(720, catalogBody.Layout.minimumWidth)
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
                Layout.maximumWidth: Math.max(0, view.width - 550)
                text: view.status ? qsTr("Engine %1  ·  %2 solving  ·  %3 queued  ·  %4")
                                    .arg(view.status.engine.version).arg(view.app.activeJobs)
                                    .arg(view.app.queuedJobs).arg(view.count(view.status.parallel_solves, qsTr("slot"), qsTr("slots"))) : ""
            }
            InspectorToggle { visible: !!view.modelId; subject: qsTr("model inspector") }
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
                visible: view.listing && view.records.length > 0
                ListSearch {
                    id: recordSearch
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
            Vacancy {
                Layout.fillWidth: true
                Layout.fillHeight: true
                visible: view.listing && !view.shownRecords.length && view.indexed
                title: view.records.length ? qsTr("No matches") : view.profiles ? qsTr("Profiles") : qsTr("Datasets")
                actions: [{ text: view.records.length ? qsTr("Clear filters") : qsTr("Browse models"), kind: "primary" }]
                onTriggered: {
                    if (view.records.length) { recordSearch.text = ""; view.selectedTag = "" }
                    else view.browseModels()
                }
            }
            ListView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                visible: view.listing && view.shownRecords.length > 0
                clip: true
                model: view.listedRecords
                ScrollBar.vertical: ScrollBar {}
                section.property: view.groupedRecords ? "model_name" : ""
                section.delegate: Item {
                    id: group
                    required property string section
                    readonly property var first: view.listedRecords.find(r => r.model_name === section)
                    width: ListView.view.width
                    height: 44
                    Rectangle {
                        anchors.left: parent.left
                        anchors.leftMargin: Theme.space(3)
                        anchors.bottom: parent.bottom
                        anchors.bottomMargin: 10
                        width: 8
                        height: 8
                        color: view.modelTone(group.first?.model_id ?? "")
                    }
                    Text {
                        anchors.left: parent.left
                        anchors.leftMargin: Theme.space(3) + 8 + Theme.space(2)
                        anchors.bottom: parent.bottom
                        anchors.bottomMargin: 6
                        text: group.section
                        color: Theme.muted
                        font.pixelSize: Theme.sizeMeta
                        font.weight: Font.Medium
                        textFormat: Text.PlainText
                    }
                    Meta {
                        anchors.right: parent.right
                        anchors.rightMargin: Theme.space(3)
                        anchors.bottom: parent.bottom
                        anchors.bottomMargin: 6
                        text: view.listedRecords.filter(r => r.model_name === group.section).length
                        font.family: "JetBrains Mono"
                    }
                }
                delegate: Row2 {
                    required property var modelData
                    width: ListView.view.width
                    title: modelData.name + (modelData.is_default ? qsTr("  ·  Default") : "")
                    detail: [view.groupedRecords ? "" : modelData.model_name, Theme.when(modelData.time), modelData.detail, ...(modelData.tags ?? [])].filter(Boolean).join("  ·  ")
                    onClicked: {
                        view.openModel(modelData.model_id)
                        if (view.profiles) profileEditor.selected = modelData.id
                        else view.showDataset(modelData.id)
                    }
                }
            }
            RowLayout {
                visible: view.everyRun && (view.executionOffset > 0 || view.moreExecutions)
                StudioButton { text: qsTr("Newer formulation results"); enabled: view.executionOffset > 0; onClicked: view.executionPage(view.executionOffset - 100) }
                StudioButton { text: qsTr("Older formulation results"); enabled: view.moreExecutions; onClicked: view.executionPage(view.executionOffset + 100) }
            }
            ColumnLayout {
                Layout.fillWidth: true
                visible: view.everyRun && !!view.execution
                readonly property var result: view.execution?.result
                id: storedCheck
                Heading { text: storedCheck.result?.file ?? "" }
                Caption {
                    Layout.fillWidth: true
                    wrapMode: Text.WrapAnywhere
                    elide: Text.ElideNone
                    text: [storedCheck.result?.revision, storedCheck.result?.report?.mode, storedCheck.result?.report?.status,
                        qsTr("Objective: %1").arg(storedCheck.result?.report?.objective ?? "—"),
                        qsTr("Bound: %1").arg(storedCheck.result?.report?.bound ?? "—"),
                        qsTr("Domain: %1").arg(storedCheck.result?.report?.domain_verdict ?? qsTr("unknown"))].join("  ·  ")
                }
                RowLayout {
                    StudioButton { text: qsTr("Open stored version"); onClicked: view.openSource(storedCheck.result.digest, storedCheck.result.file) }
                    StudioButton { text: qsTr("Verified report"); onClicked: view.openSource(view.execution.artifact, qsTr("Report · %1").arg(storedCheck.result.file)) }
                    StudioButton { text: qsTr("Close"); onClicked: view.execution = null }
                }
            }
            // Runs with no model open: every run of the project.
            RowLayout {
                Layout.topMargin: Theme.space(3)
                visible: view.everyRun && view.allRuns.length > 0
                ListSearch {
                    id: allRunSearch
                    noun: qsTr("run")
                    nouns: qsTr("runs")
                    shown: view.shownAllRuns.length
                    total: view.allRuns.length
                    filtered: runOwner.value !== ""
                    onTextChanged: view.allRunQuery = text
                }
                ProblemFilter { id: runOwner; problems: view.problems }
            }
            Vacancy {
                Layout.fillWidth: true
                Layout.fillHeight: true
                visible: view.everyRun && view.allRuns.length === 0 && view.indexed
                title: qsTr("Runs")
                actions: [{ text: qsTr("Browse models"), kind: "primary" }]
                onTriggered: view.browseModels()
            }
            Caption {
                Layout.topMargin: Theme.space(3)
                visible: view.everyRun && view.allRuns.length > 0 && view.shownAllRuns.length === 0
                text: view.allRunQuery.trim() ? qsTr("No run matches “%1”.").arg(view.allRunQuery.trim()) : qsTr("No matches")
            }
            ListView {
                id: allRunList
                Layout.topMargin: Theme.space(2)
                Layout.fillWidth: true
                Layout.fillHeight: true
                visible: view.everyRun && view.allRuns.length > 0
                clip: true
                model: view.everyRun ? view.shownAllRuns : []
                ScrollBar.vertical: ScrollBar {}
                delegate: Row2 {
                    required property var modelData
                    width: ListView.view.width
                    tone: modelData.file ? Theme.blue : view.tone(modelData.status)
                    phase: modelData.file ? "ring" : view.shape(modelData.status)
                    title: modelData.file ? [modelData.file, modelData.kind ?? qsTr("Formulation"), modelData.status].filter(Boolean).join("  ·  ") : (modelData.dataset_name ?? qsTr("Dataset")) + "  ·  " + (modelData.label || modelData.kind) + "  ·  " + modelData.status
                    score: modelData.score ?? ""
                    detail: modelData.file ? [modelData.project_name, modelData.revision, Theme.when(modelData.created_at)].join("  ·  ") : [view.models.find(m => m.id === modelData.model)?.name ?? modelData.model, !ownerShown && modelData.problem_name, Theme.when(modelData.created_at),
                             !showScore && modelData.score, view.seconds(modelData.elapsed_ms)].filter(Boolean).join("  ·  ")
                    owner: modelData.problem_name ?? ""
                    onOwnerClicked: view.openProblem(modelData.problem, "")
                    onClicked: {
                        if (modelData.file) {
                            view.execution = null
                            view.call("execution", "workbench.run", {run:modelData.id})
                            return
                        }
                        view.leaving()
                        view.openModel(modelData.model)
                        view.openRun(modelData.id)
                    }
                }
            }
            ListSearch {
                id: modelSearch
                visible: view.place === "models" && view.models.length > 0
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
                visible: view.place === "models" && !view.narrowCatalog
                spacing: Theme.space(4)
                Meta { Layout.fillWidth: true; leftPadding: Theme.space(3); text: qsTr("Model") }
                Meta { Layout.preferredWidth: 260; text: qsTr("Constraints") }
                Meta { Layout.preferredWidth: 80; text: qsTr("Datasets") }
                Meta { Layout.preferredWidth: 240; text: qsTr("Latest solve") }
            }
            Rule { visible: view.place === "models" }
            Caption {
                Layout.topMargin: Theme.space(3)
                visible: view.place === "models" && view.models.length > 0 && view.shownModels.length === 0
                text: qsTr("No model matches “%1”.").arg(view.modelQuery.trim())
            }
            ListView {
                id: catalog
                Layout.fillWidth: true
                Layout.fillHeight: true
                visible: view.place === "models" && view.models.length > 0
                clip: true
                ScrollBar.vertical: ScrollBar {}
                model: view.place === "models" ? view.shownModels : []
                delegate: Rectangle {
                    id: modelRow
                    required property var modelData
                    width: catalog.width
                    implicitHeight: view.narrowCatalog ? 86 : 52
                    color: rowHover.hovered ? Theme.hover : Theme.surface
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
                    GridLayout {
                        anchors.fill: parent
                        columns: view.narrowCatalog ? 3 : 4
                        columnSpacing: Theme.space(4)
                        rowSpacing: 0
                        Column {
                            id: nameColumn
                            Layout.columnSpan: view.narrowCatalog ? 3 : 1
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            Layout.preferredWidth: 0
                            leftPadding: Theme.space(3)
                            spacing: 2
                            Row {
                                spacing: Theme.space(2)
                                Rectangle {
                                    anchors.verticalCenter: parent.verticalCenter
                                    width: 8
                                    height: 8
                                    color: view.modelTone(modelRow.modelData.id)
                                }
                                Text { width: nameColumn.width - Theme.space(3) - 8 - Theme.space(2); color: Theme.text; font.pixelSize: Theme.sizeUi; font.weight: Font.Medium; elide: Text.ElideRight; textFormat: Text.PlainText; text: modelRow.modelData.name }
                            }
                            Text { leftPadding: 8 + Theme.space(2); width: parent.width - Theme.space(3); color: Theme.faint; font.pixelSize: Theme.sizeMeta; elide: Text.ElideRight; textFormat: Text.PlainText; text: modelRow.modelData.summary ?? "" }
                        }
                        ConstraintMix {
                            compact: view.narrowCatalog
                            Layout.preferredWidth: compact ? 166 : 260
                            hard: modelRow.modelData.levels.hard
                            medium: modelRow.modelData.levels.medium
                            soft: modelRow.modelData.levels.soft
                        }
                        Cell { Layout.preferredWidth: view.narrowCatalog ? 108 : 80; text: view.narrowCatalog ? view.count(modelRow.modelData.datasets, qsTr("dataset"), qsTr("datasets")) : modelRow.modelData.datasets }
                        ScoreReadout {
                            Layout.fillWidth: false
                            Layout.preferredWidth: Math.max(240, implicitWidth)
                            Layout.maximumWidth: Layout.preferredWidth
                            value: modelRow.modelData.latest_run?.score ?? "—"
                        }
                    }
                }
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
            visible: view.modelId !== ""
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
                        Layout.margins: Theme.space(4)
                        visible: !view.card
                        text: view.modelId === "" ? qsTr("Choose a model.") : qsTr("Describing the model…")
                    }
                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.space(6)
                        Layout.rightMargin: Theme.space(6)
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
                                RemovalImpact { id: modelImpact; app: view.app; kind: "model"; subject: view.removing ? view.modelId : "" }
                                RowLayout {
                                    StudioButton { text: purge.checked ? qsTr("Delete model and data") : qsTr("Remove engine"); enabled: modelImpact.allowed; onClicked: view.call("removed", "workbench.model_remove", {model: view.modelId, keep_data: !purge.checked, confirmed: true, impact_token: modelImpact.token}) }
                                    StudioButton { kind: "quiet"; text: qsTr("Cancel"); onClicked: view.removing = false }
                                }
                            }
                        }
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: Theme.space(2)
                            Meta { Layout.fillWidth: true; text: qsTr("Inputs") }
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
                            }
                        }
                        // Road access is disclosed before anything is fetched.
                        Rectangle {
                            Layout.fillWidth: true
                            implicitHeight: disclosure.implicitHeight + Theme.space(6)
                            visible: !!view.roads?.travels && (!view.roads.cached || !!view.roads.source?.modes)
                            color: Theme.surface
                            border.color: view.roads?.blocked ? Theme.amber : Theme.separator
                            ColumnLayout {
                                id: disclosure
                                anchors.fill: parent
                                anchors.margins: Theme.space(3)
                                spacing: Theme.space(1)
                                Caption {
                                    Layout.fillWidth: true
                                    wrapMode: Text.WordWrap
                                    elide: Text.ElideNone
                                    color: view.roads?.blocked ? Theme.amber : Theme.text
                                    text: view.roads?.blocked ? (view.roads?.due ? qsTr("Road downloads are off in Settings → Network")
                                        : qsTr("Solving uses the stored matrix. Drawing routes needs downloads in Settings → Network."))
                                        : view.roads?.due ? qsTr("Travel times need local road data. Missing roads download automatically.") : qsTr("Drawing routes may download roads. Solving uses the stored matrix.")
                                }
                                Meta {
                                    Layout.fillWidth: true
                                    wrapMode: Text.WrapAnywhere
                                    elide: Text.ElideNone
                                    text: [view.roads?.cached ? ""
                                           : view.roads?.source?.kind === "solverforge"
                                           ? qsTr("Demo roads · %1 MiB from %2\nsha256 %3")
                                             .arg(((view.roads.source.bytes ?? 0) / 1048576).toFixed(1)).arg(view.roads.source.url)
                                             .arg(view.roads.source.sha256)
                                           : qsTr("OpenStreetMap · %1").arg(view.roads?.source?.url ?? ""),
                                           view.roads?.source?.modes
                                           ? qsTr("Fetch %1 roads around the dataset's places from %2")
                                             .arg(view.roads.source.modes.travel.join(", ")).arg(view.roads.source.modes.url)
                                           : ""].filter(line => line !== "").join("\n")
                                }
                                Meta { text: view.roads?.attribution ?? "" }
                                StudioButton {
                                    visible: !!view.roads?.blocked
                                    text: qsTr("Open network settings")
                                    onClicked: view.networkSettings()
                                }
                            }
                        }
                        StudioButton {
                            visible: !!view.datasetId
                            kind: "quiet"
                            text: qsTr("Clear input")
                            onClicked: view.showDataset("")
                        }
                        Caption {
                            Layout.fillWidth: true
                            visible: !!view.preview && !!view.datasetId
                            wrapMode: Text.WrapAnywhere
                            elide: Text.ElideNone
                            text: qsTr("%1 v%2 · %3 s · input %4").arg(view.preview?.profile_name ?? "").arg(view.preview?.profile_revision ?? "").arg(view.preview?.settings?.solve?.seconds ?? "").arg(view.preview?.input?.source?.slice(0,12) ?? "")
                                + (view.preview?.input?.checks?.length ? qsTr("\nModel score only. Choose a linked formulation check in Experiments.") : "")
                        }
                        Meta { visible: !!view.datasetId && (view.alternatives.length > 0 || !!view.optimizerKey); text: qsTr("Optimizer · build · profile") }
                        ComboBox {
                            Layout.fillWidth: true
                            visible: !!view.datasetId && (view.alternatives.length > 0 || !!view.optimizerKey)
                            Accessible.name: qsTr("Optimizer build and profile")
                            model: [qsTr("%1 · current build").arg(view.modelId)].concat(view.alternatives.map(c => c.version.model + " · " + c.version.build.slice(0, 10) + " · " + c.name))
                            currentIndex: !view.optimizerKey ? 0 : view.optimizer ? 1 + view.alternatives.findIndex(c => JSON.stringify(c.version) === view.optimizerKey) : -1
                            displayText: currentIndex < 0 ? qsTr("Build unavailable · choose again") : currentText
                            onActivated: index => view.optimizerKey = index ? JSON.stringify(view.alternatives[index - 1].version) : ""
                        }
                        Meta { visible: !!view.datasetId; text: qsTr("Next solve only · blank limits use the profile") }
                        ComboBox {
                            id: profileChoice
                            Layout.fillWidth: true
                            visible: !!view.datasetId && !view.optimizerKey
                            Accessible.name: qsTr("Run profile")
                            model: [view.preference ? qsTr("%1 · %2 v%3").arg((view.problem ?? view.chosen)?.name ?? "").arg(view.preference.profile_name).arg(view.preference.profile_revision)
                                    : qsTr("Model default · %1").arg(view.card?.profiles?.find(p => p.id === view.card.default_profile)?.name ?? "Standard")].concat((view.card?.profiles ?? []).map(p => p.name))
                        }
                        StudioButton {
                            visible: !!view.datasetId && !view.optimizerKey && !!view.origin.problem && (profileChoice.currentIndex > 0 || !!view.preference)
                            Layout.maximumWidth: parent.width
                            kind: "quiet"
                            text: profileChoice.currentIndex > 0 ? qsTr("Prefer for %1").arg((view.problem ?? view.chosen)?.name ?? "") : qsTr("Use the model default instead")
                            onClicked: view.call("preferred", "problem.prefer", {problem: view.origin.problem, model: view.modelId,
                                profile: profileChoice.currentIndex > 0 ? view.card.profiles[profileChoice.currentIndex - 1].id : ""})
                        }
                        ProblemPicker {
                            Layout.fillWidth: true
                            visible: !!view.datasetId && !view.problem
                            app: view.app
                            problems: view.problems
                            value: view.chosen
                            onChosen: problem => view.chosen = problem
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
                                enabled: view.canMeasure
                                onClicked: view.start(false)
                            }
                            StudioButton {
                                kind: "primary"
                                text: qsTr("Solve")
                                enabled: view.canMeasure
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
                                tone: view.tone(modelData.status)
                    phase: view.shape(modelData.status)
                                title: (modelData.label || modelData.kind) + "  ·  " + modelData.status
                                score: modelData.score ?? ""
                                detail: view.runDetail(modelData, !showScore)
                                onClicked: view.openRun(modelData.id)
                            }
                        }
                        Item { Layout.preferredHeight: Theme.space(4) }
                    }
                }
            }
            primary: ScrollView {
                id: runScroll
                rightPadding: Theme.space(3)
                bottomPadding: Theme.space(3)
                contentWidth: view.comparison ? Math.max(availableWidth, 300 + comparing.column * comparing.runs.length + Theme.space(12)) : availableWidth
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
                        Heading { text: qsTr("Model definition") }
                        Caption {
                            Layout.fillWidth: true
                            wrapMode: Text.WrapAnywhere
                            elide: Text.ElideNone
                            text: [view.card?.id, view.card?.version, view.card?.build, view.card?.source].filter(Boolean).join("  ·  ")
                        }
                        Caption {
                            Layout.fillWidth: true
                            wrapMode: Text.WordWrap
                            elide: Text.ElideNone
                            text: qsTr("No input selected. Choose a dataset or create one to evaluate a plan or start a solve.")
                        }
                        StudioButton { text: qsTr("Choose dataset (%1)").arg(view.card?.datasets?.length ?? 0); visible: !!view.card?.datasets?.length; onClicked: datasetSearch.grab() }
                        Heading { text: qsTr("Rules (%1)").arg(view.card?.constraints?.length ?? 0) }
                        Repeater {
                            model: view.card?.constraints ?? []
                            delegate: ColumnLayout {
                                id: ruleRow
                                required property var modelData
                                Layout.fillWidth: true
                                Rule {}
                                Caption { Layout.fillWidth: true; wrapMode: Text.Wrap; elide: Text.ElideNone; color: Theme.text; text: ruleRow.modelData.name + "  ·  " + ruleRow.modelData.level }
                                Caption { Layout.fillWidth: true; wrapMode: Text.Wrap; elide: Text.ElideNone; visible: !!ruleRow.modelData.description; text: ruleRow.modelData.description ?? "" }
                            }
                        }
                    }
                    DatasetPane {
                        Layout.minimumWidth: 0
                        originProblem: view.origin
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.space(6)
                        Layout.rightMargin: Theme.space(6)
                        visible: view.runId === "" && !view.comparison && view.pane === "" && view.datasetId !== ""
                        app: view.app
                        datasetId: visible ? view.datasetId : ""
                        onFollow: link => {
                            switch (link.kind) {
                            case "artifact": view.openSource(link.id, ""); break
                            case "problem": view.openProblem(link.id, "dataset"); break
                            case "experiment": view.openExperiment(link.id, ""); break
                            case "run": view.leaving(); view.openRun(link.id); break
                            case "model": view.leaving(); view.openModel(link.id); break
                            case "profile": view.leaving(); profileEditor.selected = link.id; view.pane = "profiles"; break
                            }
                        }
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
                                visible: !!view.run?.plan_digest && view.run?.status === "completed"
                                enabled: view.run?.id === view.runId
                                text: qsTr("Export optimizer…")
                                onClicked: {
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
                                Layout.preferredWidth: 280
                                placeholderText: qsTr("Name this run")
                                Accessible.name: qsTr("Run name")
                                onAccepted: if (renameRun.enabled) renameRun.clicked()
                            }
                            StudioButton {
                                id: renameRun
                                text: qsTr("Rename")
                                enabled: label.editing && !label.pending && !label.conflict
                                onClicked: {
                                    label.pending = "rename:" + (++view.readSequence)
                                    view.call(label.pending, "workbench.run_update", {run: view.runId, label: label.text, expected_label: label.original})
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
                        GridLayout {
                            columns: 2
                            columnSpacing: Theme.space(6)
                            rowSpacing: Theme.space(1)
                            Meta { text: qsTr("Score") }
                            ScoreReadout { value: view.run?.score ?? "—" }
                            Meta { text: qsTr("Starting score") }
                            ScoreReadout { value: view.run?.initial_score ?? "—" }
                            Meta { text: qsTr("Feasible") }
                            Caption { text: view.run?.feasible === true ? qsTr("yes") : view.run?.feasible === false ? qsTr("no") : "—" }
                            Meta { visible: checkResult.visible; text: view.run?.formulation_file ? qsTr("Formulation objective") : qsTr("Scored by the original model") }
                            Caption {
                                id: checkResult
                                visible: !!view.run?.check_pending || !!view.run?.judged_score || !!view.run?.judge_error
                                readonly property bool mismatch: !!view.run?.judged_score && !view.run.experiment_id
                                    && (view.run.score !== view.run.judged_score || view.run.feasible !== view.run.judged_feasible)
                                color: mismatch || view.run?.judge_error ? Theme.coral : Theme.muted
                                text: {
                                    const result = view.run
                                    if (result?.check_pending) return qsTr("Checking…")
                                    if (result?.judge_error) return qsTr("Unknown · %1").arg(result.judge_error.error)
                                    if (!result?.judged_score) return ""
                                    const check = result.config?.formulation_check
                                    if (check) return qsTr("%1 · %2 %3 · Original: %4 · Domain: %5").arg(check.file).arg(check.sense).arg(result.judged_score).arg(check.original_feasibility).arg(check.domain_feasibility)
                                    const verdict = result.judged_feasible ? qsTr("Feasible") : qsTr("Infeasible")
                                    return (mismatch ? qsTr("Score mismatch · ") : "") + verdict
                                }
                                // The judged score itself reads as levels beside the verdict.
                                ScoreReadout {
                                    x: checkResult.contentWidth + Theme.space(3)
                                    anchors.verticalCenter: parent.verticalCenter
                                    visible: !!view.run?.judged_score && !view.run?.config?.formulation_check && !view.run?.check_pending && !view.run?.judge_error
                                    value: view.run?.judged_score ?? ""
                                }
                                Layout.maximumWidth: 420
                                wrapMode: Text.Wrap
                                elide: Text.ElideNone
                            }
                            Meta { text: qsTr("Elapsed") }
                            Caption { text: view.seconds(view.run?.elapsed_ms) || "—" }
                            Meta { text: qsTr("Previous solve") }
                            ScoreReadout { value: view.run?.previous?.score ?? "—" }
                            Meta { text: qsTr("Reason"); visible: !!view.run?.error }
                            Caption { visible: !!view.run?.error; color: Theme.coral; Layout.maximumWidth: 520; wrapMode: Text.WordWrap; elide: Text.ElideNone; text: view.run?.error ? view.run.error.code + ": " + view.run.error.message : "" }
                        }
                        Heading { text: qsTr("Trace") }
                        // Exactly what produced this result; every recorded input opens.
                        GridLayout {
                            id: trace
                            columns: 2
                            columnSpacing: Theme.space(6)
                            rowSpacing: Theme.space(2)
                            Layout.fillWidth: true
                            readonly property var changes: {
                                const found = []
                                for (const [part, fields] of Object.entries(view.run?.overrides ?? {}))
                                    for (const [key, value] of Object.entries(fields ?? {})) found.push(key.replace(/_/g, " ") + " " + JSON.stringify(value))
                                return found
                            }
                            component Input: Crumb {
                                property bool opens: true
                                current: false
                                enabled: opens
                                color: !opens ? Theme.muted : activeFocus || inputHover.hovered ? Theme.mint : Theme.text
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                elide: Text.ElideRight
                                HoverHandler { id: inputHover }
                            }
                            function start() { (ownerInput.visible ? ownerInput : experimentInput.visible ? experimentInput : datasetInput).forceActiveFocus() }
                            Meta { text: qsTr("Problem") }
                            RowLayout {
                                Layout.fillWidth: true
                                Input {
                                    id: ownerInput
                                    visible: !!view.run?.problem
                                    text: (view.run?.problem_name ?? "") + "  ·  " + (view.run?.problem_revision ? "r" + view.run.problem_revision : qsTr("filed later"))
                                    onClicked: view.openProblem(view.run.problem, "")
                                }
                                ProblemPicker {
                                    visible: !!view.run && !view.run.problem && !view.run.experiment_id
                                    Layout.fillWidth: false
                                    Layout.preferredWidth: 240
                                    app: view.app
                                    problems: view.problems
                                    filing: ({op: "problem.file", args: {kind: "run", target: view.runId}})
                                    onChosen: view.refresh()
                                }
                                Caption { visible: !!view.run?.experiment_id && !view.run?.problem; text: qsTr("Unfiled") }
                            }
                            Meta { visible: experimentInput.visible; text: qsTr("Experiment") }
                            Input {
                                id: experimentInput
                                visible: !!view.run?.experiment_id
                                text: view.run?.experiment_name ?? qsTr("Open experiment")
                                onClicked: view.openExperiment(view.run.experiment_id, view.runId)
                            }
                            Meta { text: qsTr("Dataset") }
                            Input { id: datasetInput; text: (view.run?.dataset_name || view.run?.dataset || "—") + (view.run?.revision_number ? " · r" + view.run.revision_number : qsTr(" · revision unknown")); onClicked: { view.leaving(); view.showDataset(view.run.dataset) } }
                            Meta { text: qsTr("Source input") }
                            Input { text: view.run?.source_digest ?? qsTr("Not recorded"); opens: !!view.run?.source_digest; onClicked: view.openSource(view.run.source_digest, "") }
                            Meta { text: qsTr("Prepared input") }
                            Input { text: view.run?.prepared_digest ?? qsTr("Not recorded"); opens: !!view.run?.prepared_digest; onClicked: view.openSource(view.run.prepared_digest, "") }
                            Meta { text: qsTr("Model") }
                            RowLayout {
                                Layout.fillWidth: true
                                Caption { color: Theme.text; text: view.run?.model === view.modelId ? view.card?.name ?? view.modelId : view.run?.model ?? "" }
                                Digest { prefix: qsTr("build"); digest: view.run?.build_digest ?? "" }
                                Caption { visible: !!view.run && !view.run.build_digest; text: qsTr("build not recorded") }
                                Item { Layout.fillWidth: true }
                            }
                            Meta { text: qsTr("Profile") }
                            Caption {
                                Layout.fillWidth: true
                                color: Theme.text
                                wrapMode: Text.Wrap
                                elide: Text.ElideNone
                                text: [(view.run?.profile_name ?? qsTr("Deleted profile")) + (view.run?.config?.profile_revision ? "  v" + view.run.config.profile_revision : ""),
                                       ...trace.changes].join("  ·  ")
                            }
                            Meta { visible: sourceInput.visible; text: qsTr("Formulation") }
                            Input {
                                id: sourceInput
                                visible: !!view.run?.formulation_file
                                opens: !!view.run?.formulation_digest
                                text: (view.run?.formulation_file ?? "") + "  ·  " + (view.run?.formulation_digest ? view.run.formulation_digest.slice(0, 8) : qsTr("version not recorded"))
                                onClicked: view.openSource(view.run.formulation_digest, view.run.formulation_file)
                            }
                        }
                        Flow {
                            Layout.fillWidth: true
                            spacing: Theme.space(3)
                            StudioButton {
                                id: identity
                                property bool expanded: false
                                text: expanded ? qsTr("Hide identifiers") : qsTr("Run identifiers")
                                onClicked: expanded = !expanded
                            }
                            Digest { prefix: qsTr("Run"); digest: view.run?.id ?? "" }
                            Digest { prefix: qsTr("Input"); digest: view.run?.input_digest ?? "" }
                            Digest { prefix: qsTr("Build"); digest: view.run?.build_digest ?? "" }
                            Digest { prefix: qsTr("Plan"); digest: view.run?.plan_digest ?? "" }
                        }
                        TextEdit {
                            Layout.fillWidth: true
                            visible: identity.expanded
                            readOnly: true
                            selectByMouse: true
                            activeFocusOnTab: true
                            Accessible.name: qsTr("Run identifiers and SHA-256 digests")
                            color: Theme.text
                            font.family: view.app.monoFamily
                            font.pixelSize: Theme.sizeMeta
                            textFormat: TextEdit.PlainText
                            wrapMode: TextEdit.WrapAnywhere
                            text: [qsTr("Run: %1").arg(view.run?.id ?? "—"),
                                   qsTr("Input: %1").arg(view.run?.input_digest ?? "—"),
                                   qsTr("Build: %1").arg(view.run?.build_digest ?? "—"),
                                   qsTr("Plan: %1").arg(view.run?.plan_digest ?? "—")].join("\n")
                        }
                        SearchTrace {
                            Layout.fillWidth: true
                            visible: points.length > 0
                            points: view.run?.points ?? []
                            monoFamily: view.app.monoFamily
                            interactive: planButton.enabled && planButton.visible
                            onInspect: point => {
                                view.inspect("view")
                                inspector.replay(point)
                            }
                        }

                        ColumnLayout {
                            id: searchStats
                            Layout.fillWidth: true
                            visible: !!view.run
                            readonly property var dataRecord: view.run?.telemetry ?? null
                            function count(n: var): string {
                                return typeof n === "number" ? n.toLocaleString(Qt.locale(), "f", 0) : "—"
                            }
                            Heading { text: qsTr("Search") }
                            Caption { visible: !searchStats.dataRecord; text: qsTr("Search statistics not measured") }
                            component MoveRow: RowLayout {
                                id: moveRow
                                required property string label
                                required property var counts
                                property bool header: false
                                Layout.fillWidth: true
                                Caption {
                                    Layout.fillWidth: true
                                    Layout.preferredWidth: 180
                                    color: moveRow.header ? Theme.muted : Theme.text
                                    text: moveRow.label
                                    wrapMode: Text.WrapAnywhere
                                    elide: Text.ElideNone
                                }
                                Repeater {
                                    model: [qsTr("Tried"), qsTr("Accepted"), qsTr("Not doable"), qsTr("Rejected"), qsTr("Ignored")]
                                    delegate: Caption {
                                        required property int index
                                        required property string modelData
                                        readonly property string field: ["moves_evaluated", "moves_accepted", "moves_not_doable", "moves_acceptor_rejected", "moves_forager_ignored"][index]
                                        Layout.preferredWidth: 96
                                        Layout.fillWidth: true
                                        horizontalAlignment: Text.AlignRight
                                        elide: Text.ElideNone
                                        wrapMode: Text.Wrap
                                        readonly property var value: moveRow.counts?.[field]
                                        font.family: moveRow.header ? view.app.bodyFamily : view.app.monoFamily
                                        color: moveRow.header ? Theme.muted : typeof value === "number" ? Theme.text : Theme.faint
                                        text: moveRow.header ? modelData : searchStats.count(value)
                                    }
                                }
                            }
                            MoveRow { visible: !!searchStats.dataRecord; label: qsTr("Move selector"); counts: null; header: true }
                            Repeater {
                                model: searchStats.dataRecord?.selectors ?? []
                                delegate: MoveRow {
                                    required property var modelData
                                    label: modelData.label
                                    counts: modelData
                                }
                            }
                            Caption { visible: !!searchStats.dataRecord && !(searchStats.dataRecord.selectors?.length); text: qsTr("Move selectors not measured") }
                            Rule { visible: !!searchStats.dataRecord }
                            MoveRow { visible: !!searchStats.dataRecord; label: qsTr("Total"); counts: searchStats.dataRecord }
                            Caption {
                                Layout.fillWidth: true
                                visible: !!searchStats.dataRecord
                                wrapMode: Text.Wrap
                                elide: Text.ElideNone
                                text: qsTr("Generated: %1    Applied: %2    Moves/s: %3")
                                    .arg(searchStats.count(searchStats.dataRecord?.moves_generated))
                                    .arg(searchStats.count(searchStats.dataRecord?.moves_applied))
                                    .arg(searchStats.count(searchStats.dataRecord?.moves_per_second))
                            }
                            Meta { visible: !!searchStats.dataRecord; text: qsTr("Search phases") }
                            Caption { visible: !!searchStats.dataRecord && !searchStats.dataRecord.phases?.length; text: qsTr("Phase times not measured") }
                            Repeater {
                                model: searchStats.dataRecord?.phases ?? []
                                delegate: Caption {
                                    required property var modelData
                                    Layout.fillWidth: true
                                    elide: Text.ElideNone
                                    wrapMode: Text.Wrap
                                    text: qsTr("%1 · %2 steps · %3 ms").arg(modelData.phase_type)
                                        .arg(searchStats.count(modelData.steps)).arg(searchStats.count(modelData.elapsed_ms))
                                }
                            }
                        }
                        Rule {}
                        RowLayout {
                            Layout.fillWidth: true
                            Meta { Layout.fillWidth: true; text: qsTr("Plan costs") }
                            TextField {
                                id: entity
                                Layout.preferredWidth: 240
                                placeholderText: qsTr("Explain a shift, person, visit…")
                                Accessible.name: qsTr("Explain an entity")
                                onAccepted: if (text.trim() !== "") view.explain({entity: text.trim()})
                            }
                        }
                        Repeater {
                            model: view.explained ? [] : (view.run?.analysis ?? []).filter(c => c.score && !/^(-?0(\.0)?[a-z]*\/?)+$/.test(c.score))
                            delegate: Rectangle {
                                id: cost
                                required property var modelData

                                Layout.fillWidth: true
                                implicitHeight: 30
                                color: costHover.hovered ? Theme.hover : "transparent"
                                Accessible.role: Accessible.Button
                                Accessible.name: qsTr("Explain %1").arg(modelData.name)
                                HoverHandler { id: costHover; cursorShape: Qt.PointingHandCursor }
                                TapHandler { onTapped: view.explain({constraint: cost.modelData.name}) }

                                RowLayout {
                                    anchors.fill: parent
                                    anchors.leftMargin: Theme.space(2)
                                    anchors.rightMargin: Theme.space(2)
                                    Caption { Layout.fillWidth: true; text: cost.modelData.name }
                                    Meta { text: cost.modelData.match_count !== undefined ? view.count(cost.modelData.match_count, qsTr("match"), qsTr("matches")) : "" }
                                    ScoreReadout { value: cost.modelData.score; pixelSize: Theme.sizeMeta }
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
                                    text: view.explained?.entity ? qsTr("Recorded matches for “%1”").arg(view.explained.entity)
                                                                 : qsTr("Why it costs")
                                }
                                StudioButton {
                                    text: qsTr("All costs")
                                    onClicked: {
                                        view.latestRead.explained = ++view.readSequence
                                        view.explained = null
                                        entity.clear()
                                    }
                                }
                            }
                            Caption { visible: !!view.explained?.partial; text: qsTr("Some rules saved only a sample. Other matches may exist.") }
                            Caption { visible: (view.explained?.constraints?.length ?? 0) === 0; text: qsTr("No recorded match found.") }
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
                                        Meta { text: qsTr("Rule total") }
                                        ScoreReadout { value: why.modelData.score ?? ""; pixelSize: Theme.sizeMeta }
                                    }
                                    Meta {
                                        readonly property int shown: why.modelData.matches?.length ?? 0
                                        text: view.explained?.entity
                                            ? qsTr("Showing %1 of %2 recorded matches for this search").arg(shown).arg(why.modelData.matching_count)
                                            : qsTr("Showing %1 · %2 recorded · %3 total").arg(shown).arg(why.modelData.recorded_count).arg(why.modelData.match_count ?? qsTr("unknown"))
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
                                                text: (hit.modelData.entities ?? []).map(e => e.label && e.id != null && e.label !== String(e.id) ? e.label + " (" + e.id + ")" : e.label ?? e.id).join("  ·  ")
                                            }
                                            ScoreReadout { value: hit.modelData.score ?? ""; pixelSize: Theme.sizeMeta }
                                        }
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
                        readonly property int column: 240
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
                            visible: !!view.comparison?.judged_by || !!view.comparison?.side_by_side
                            text: view.comparison?.side_by_side ? qsTr("Side by side only. A common input, build and scoring basis could not be verified.") : qsTr("Scored with the first run’s weights")
                        }
                        component CompareRow: RowLayout {
                            id: line
                            property string name
                            property var values: []
                            property var deltas: []
                            property bool strong
                            Layout.fillWidth: true
                            Layout.preferredHeight: deltas.length ? 48 : 28
                            spacing: 0
                            Text { Layout.preferredWidth: 300; color: line.strong ? Theme.text : Theme.muted; font.pixelSize: Theme.sizeUi; elide: Text.ElideRight; textFormat: Text.PlainText; text: line.name }
                            Repeater {
                                model: line.values
                                delegate: Text {
                                    required property var modelData
                                    required property int index
                                    Layout.preferredWidth: comparing.column
                                    rightPadding: Theme.space(3)
                                    color: line.strong ? Theme.text : index > 0 && modelData !== line.values[0] ? Theme.amber : Theme.muted
                                    font.family: view.app.monoFamily
                                    font.pixelSize: Theme.sizeMeta
                                    elide: Text.ElideRight
                                    textFormat: Text.PlainText
                                    HoverHandler { id: cellHover }
                                    ToolTip.visible: truncated && cellHover.hovered
                                    ToolTip.text: text
                                    readonly property var change: line.deltas[index]
                                    text: {
                                        const value = modelData ?? "—"
                                        if (!line.deltas.length) return String(value)
                                        if (index === 0) return value + "\n" + qsTr("Baseline")
                                        const sign = typeof change === "number" && change > 0 ? "+" : ""
                                        return value + "\nΔ " + sign + (change ?? "—")
                                    }
                                }
                            }
                        }
                        CompareRow {
                            strong: true
                            name: qsTr("Run")
                            values: comparing.runs.map(r => r.label ?? ((r.kind === "solve" ? qsTr("Solve") : qsTr("Evaluate")) + " " + Theme.when(r.created_at)))
                        }
                        CompareRow { name: qsTr("Run ID"); values: comparing.runs.map(r => r.id) }
                        CompareRow { name: qsTr("Dataset"); values: comparing.runs.map(r => r.dataset_name ?? r.dataset) }
                        CompareRow { name: qsTr("Submitted from"); values: comparing.runs.map(r => view.runOrigin(r) || qsTr("Unknown")) }
                        CompareRow { name: qsTr("Profile"); values: comparing.runs.map(r => r.profile_name ?? r.profile) }
                        CompareRow { name: qsTr("Status"); values: comparing.runs.map(r => r.status) }
                        CompareRow { strong: true; name: qsTr("Feasibility"); values: comparing.runs.map(r => r.feasible === true ? qsTr("Feasible") : r.feasible === false ? qsTr("Infeasible") : qsTr("Unknown")) }
                        CompareRow { name: qsTr("Solve time"); values: comparing.runs.map(r => view.seconds(r.elapsed_ms) || null) }
                        CompareRow { strong: true; name: qsTr("Score"); values: comparing.runs.map(r => r.score); deltas: view.comparison?.score_deltas ?? [] }
                        Rule {}
                        Meta { text: qsTr("Indicators") }
                        Repeater {
                            model: view.comparison?.kpis ?? []
                            delegate: CompareRow {
                                required property var modelData
                                name: modelData.label + (modelData.unit ? "  (" + modelData.unit + ")" : "")
                                values: modelData.values
                                deltas: modelData.deltas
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
                                deltas: modelData.deltas
                            }
                        }
                        Item { Layout.preferredHeight: Theme.space(4) }
                    }
                }
            }
        }
    }
    }
}
