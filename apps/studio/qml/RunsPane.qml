pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import ai.solverforge.studio

// Every run in one table, the selected one drawn below it. A run being put
// together is a row like the others whose cells can still change. The service
// holds it, so selecting another row never touches it.
FocusScope {
    id: pane
    required property AppController app
    property var problems: []
    property var models: []
    property var keymap: ({})
    property bool active: false

    property var runs: []
    property var drafts: []
    property bool loaded: false
    property bool moreExecutions: false
    /// Which listing `runs` holds; the service resends only a different one.
    property string known: ""
    property int executionOffset: 0
    readonly property bool vacant: loaded && !runs.length && !drafts.length

    signal openRun(var run)
    signal openProblem(string id)
    signal openSource(string digest, string name)
    signal openDataset(string id, string model)
    /// The run being put together waits for data that is not in the library.
    signal newDataset()
    signal compareRuns(string model, var ids)
    signal experiment(var seed)
    signal answered()
    signal networkSettings()

    /// What the selected row offers, shared by the toolbar, its menu and keys.
    readonly property var act: {
        const r = row, run = r?.run ?? null, draft = r?.draft ?? null
        const pairable = comparable.length > 1 && comparable.every(c => c.model === comparable[0].model)
        return {
            begin: {text: qsTr("New run"), icon: "plus", sequence: keymap["run.new"]?.[0] ?? "", enabled: !saving, run: () => begin({})},
            start: {text: draft?.evaluate ? qsTr("Evaluate") : qsTr("Solve"), icon: "play", sequence: keymap["run.start"]?.[0] ?? "",
                    applies: !!draft, enabled: startable, run: () => start()},
            open: {text: qsTr("Open"), icon: "maximize-2", sequence: "Return", applies: !!run, run: () => open()},
            repeat: {text: qsTr("Repeat"), icon: "copy", sequence: keymap["run.repeat"]?.[0] ?? "", applies: !!run, enabled: !saving, run: () => repeat()},
            stop: {text: qsTr("Stop"), icon: "square", applies: !!r?.running, run: () => stop()},
            rename: {text: qsTr("Rename"), icon: "pencil", sequence: "F2", applies: !!run, run: () => rename()},
            mark: {text: qsTr("Mark to compare"), checked: picked.includes(selected), sequence: "Space", applies: !!run, run: () => pick(r.id)},
            compare: {text: comparable.length > 1 ? qsTr("Compare %1 runs").arg(comparable.length) : qsTr("Compare"), icon: "columns-2",
                      applies: pairable, run: () => compareRuns(comparable[0].model, comparable.map(c => c.id))},
            trial: {text: experimentLabel, icon: "flask-conical", applies: repeatable.length > 0, run: () => beginExperiment()},
            dataset: {text: qsTr("Open dataset"), icon: "database", applies: !!run?.dataset && !!run.dataset_name, run: () => openDataset(run.dataset, run.model)},
            owner: {text: qsTr("Open Problem"), icon: "folder", applies: !!r?.problem, run: () => openProblem(r.problem)},
            save: {text: qsTr("Export plan…"), icon: "download", applies: !!run?.score && !r.running, run: () => planExport.begin(r.id)},
            copy: {text: qsTr("Copy ID"), icon: "copy", sequence: "Ctrl+C", applies: !!r && !draft, run: () => app.copyText(r.id)},
            discard: {text: qsTr("Discard"), icon: "trash-2", sequence: "Del", danger: true, applies: !!draft, enabled: !saving, run: () => discard()}
        }
    }
    readonly property var actions: [act.start, act.open, act.repeat, act.stop, "-", act.mark, act.compare, act.trial, "-",
                                    act.rename, act.save, act.dataset, act.owner, act.copy, "-", act.discard]
    /// A printable character. Escape and Backspace arrive as text too.
    function typed(text: string): bool { return /^[^\s\/\x00-\x1f\x7f]$/.test(text) }
    function perform(sequence: string): bool {
        const action = actions.find(a => a.sequence === sequence)
        if (!action || action.applies === false || action.enabled === false) return false
        action.run()
        return true
    }
    function openMenu(x: real, y: real, keyboard: bool) { menu.show(actions, table, x, y - table.contentY, keyboard) }
    function rename() {
        if (!row?.run) return
        table.positionViewAtIndex(table.currentIndex, ListView.Contain)
        naming.x = columns.input.x + 2
        naming.y = heads.height + (table.currentItem?.y ?? 0) - table.contentY
        naming.width = Math.min(480, columns.input.w - 4)
        naming.height = table.line
        naming.begin(row, row.label ?? "")
    }
    FileDialog {
        id: planExport
        property string run
        fileMode: FileDialog.SaveFile
        nameFilters: [qsTr("JSON (*.json)")]
        title: qsTr("Export solved plan")
        function begin(id: string) { run = id; if (Qt.platform.os === "wasm") accepted(); else open() }
        onAccepted: pane.call("export", "workbench.export", {run: run, path: pane.app.localPath(selectedFile)})
    }

    // ---- records -------------------------------------------------------
    property int serial: 0
    property var latest: ({})
    function call(kind: string, op: string, args: var) {
        latest[kind] = ++serial
        app.workbench("table:" + kind + ":" + serial, op, JSON.stringify(args))
    }
    function refresh() {
        call("runs", "workbench.runs", {execution_offset: executionOffset, known: known})
        call("drafts", "workbench.drafts", {})
    }
    function arrive() {
        loaded = false
        executionOffset = 0
        search.clear()
        owner.value = ""
        picked = []
        notice = ""
        refresh()
    }
    function executionPage(offset: int) {
        executionOffset = offset
        refresh()
    }
    function snapshot(): var {
        return {query: search.text, owner: owner.value, selected, picked, order, descending, y: table.contentY}
    }
    function restore(was: var) {
        search.text = was.query ?? ""
        owner.value = was.owner ?? ""
        order = was.order ?? "started"
        descending = was.descending ?? true
        selected = was.selected ?? ""
        picked = was.picked ?? []
        table.forceLayout()
        table.contentY = was.y ?? 0
    }
    /// A run finished, started or moved on somewhere.
    function jobsChanged() {
        refresh()
        if (shown && ["queued", "solving"].includes(shown.status) || shown?.check_pending) load()
    }
    function modelName(id: var): string { return models.find(m => m.id === id)?.name ?? id ?? "" }

    readonly property var draftRows: drafts.map(d => {
        const model = d.preview?.model ?? d.model
        return {
            id: d.id, draft: d, status: "draft", input: d.input?.name ?? "", model: model, optimizer: modelName(model),
            build: d.preview?.build ?? d.build ?? "", profile: d.preview?.profile_name ?? d.profile_name ?? "",
            version: d.preview?.profile_revision ?? d.profile_revision ?? null, seconds: d.preview?.settings?.solve?.seconds ?? d.overrides?.solve?.seconds ?? null,
            problem: d.problem, problemName: problems.find(p => p.id === d.problem)?.name ?? "", changes: changesOf(d), fault: faults[d.blocked?.code] ?? ""
        }
    })
    readonly property var modes: ({original: qsTr("Original"), relaxation: qsTr("Relaxed"), completion: qsTr("Completion"), check: qsTr("Check"), solution: qsTr("Saved solution")})
    readonly property var runRows: runs.map(r => r.file
        ? {id: r.id, execution: r, status: "completed", feasible: r.status === "infeasible" ? false : null, input: r.file, inputVersion: r.version ?? null, optimizer: "HiGHS",
           profile: modes[r.kind] ?? r.kind ?? "", score: r.score ?? "", created: r.created_at, problem: r.problem, problemName: r.problem_name ?? ""}
        : {id: r.id, run: r, status: r.status, feasible: r.feasible, input: r.dataset_name ?? qsTr("Deleted dataset"), label: r.label ?? "", model: r.model, optimizer: modelName(r.model),
           build: r.build_digest ?? "", profile: r.profile_name ?? qsTr("Deleted profile"), version: r.profile_revision ?? null, seconds: r.kind === "solve" ? r.seconds : null,
           score: r.score ?? "", created: r.created_at, problem: r.problem, problemName: r.problem_name ?? "", running: r.status === "queued" || r.status === "solving"})
    /// What the rows answer to. A long history waits for a pause in typing.
    property string query: ""
    function settle() { typed.stop(); query = search.text }
    Timer { id: typed; interval: 150; onTriggered: pane.settle() }
    readonly property var filteredRuns: {
        const kept = runRows.filter(r => owner.accepts(r))
        if (!query.trim()) return kept
        const keyed = kept.map((r, i) => ({title: [r.input, r.label].filter(Boolean).join(" "), group: [r.optimizer, r.profile, r.problemName].join(" "), detail: [r.status, r.score, r.id].join(" "), i: i}))
        return JSON.parse(app.search(query, JSON.stringify(keyed))).map(hit => kept[hit.item.i])
    }
    property string order: "started"
    property bool descending: true
    function sortBy(key: string) {
        if (order === key) descending = !descending
        else { order = key; descending = key === "started" }
    }
    function levels(score: string): var { return (score || "").split("/").map(part => parseFloat(part)) }
    function byScore(a: var, b: var): int {
        const x = levels(a.score), y = levels(b.score)
        for (let i = 0; i < Math.max(x.length, y.length); ++i)
            if (x[i] !== y[i]) return (isNaN(x[i]) ? -Infinity : x[i]) < (isNaN(y[i]) ? -Infinity : y[i]) ? -1 : 1
        return 0
    }
    readonly property var rows: {
        const kept = filteredRuns
        const text = {input: "input", optimizer: "optimizer", profile: "profile", problem: "problemName"}[order]
        const compare = text ? (a, b) => String(a[text]).localeCompare(String(b[text]))
            : order === "score" ? byScore : order === "limit" ? (a, b) => (a.seconds ?? 0) - (b.seconds ?? 0) : null
        // The service answers newest first; a search keeps its ranking.
        const sorted = compare ? kept.map((r, i) => ({r, i})).sort((a, b) => (descending ? compare(b.r, a.r) : compare(a.r, b.r)) || a.i - b.i).map(x => x.r)
            : descending ? kept : kept.slice().reverse()
        return draftRows.concat(sorted)
    }
    onRowsChanged: {
        const y = table.contentY
        table.model = rows
        table.forceLayout()
        table.contentY = Math.max(0, Math.min(y, table.contentHeight - table.height))
        const lost = loaded && !rows.some(r => r.id === selected)
        if (lost) selected = rows[0]?.id ?? ""
        table.currentIndex = rows.findIndex(r => r.id === selected)
        if (lost) table.positionViewAtBeginning()
    }

    // ---- selection -----------------------------------------------------
    property string selected: ""
    readonly property var row: rows.find(r => r.id === selected) ?? null
    property var picked: []
    function pick(id: string) { picked = picked.includes(id) ? picked.filter(p => p !== id) : picked.concat([id]) }
    readonly property var comparable: rows.filter(r => picked.includes(r.id) && r.run && ["completed", "incomplete"].includes(r.status))
    /// The marked runs, or the selected one, as an experiment's starting point.
    readonly property var repeatable: (picked.length ? rows.filter(r => picked.includes(r.id)) : row ? [row] : [])
        .filter(r => r.run?.dataset && r.run.profile && r.build)
    readonly property string experimentLabel: picked.length > 1 ? qsTr("Experiment with %1 runs").arg(repeatable.length) : qsTr("Experiment with this run")
    function beginExperiment() {
        const revisions = {}
        const versions = repeatable.map(r => ({model: r.model, build: r.build, profile: r.run.profile}))
        // Name the oldest profile version a run used; an experiment uses today's.
        repeatable.forEach((r, i) => {
            const key = JSON.stringify(versions[i])
            if (r.version) revisions[key] = Math.min(r.version, revisions[key] ?? r.version)
        })
        const limits = repeatable.map(r => r.seconds ?? 0).filter(n => n > 0)
        const seed = {datasets: repeatable.map(r => r.run.dataset).filter((id, i, all) => all.indexOf(id) === i), versions, revisions}
        if (limits.length) seed.seconds = Math.max(...limits)
        if (repeatable.every(r => r.problem === repeatable[0].problem)) seed.problem = repeatable[0].problem
        experiment(seed)
    }
    function select(index: int) {
        if (index < 0 || index >= rows.length) return
        selected = rows[index].id
        table.currentIndex = index
        table.positionViewAtIndex(index, ListView.Contain)
    }
    onSelectedChanged: { cell = 0; loadLater.restart() }
    // Network settings may have changed while another page was open.
    onActiveChanged: if (active) { askRoads(wantsRoads); loadLater.restart() }
    Timer { id: loadLater; interval: 70; onTriggered: pane.load() }

    /// The selected run's full record, and the plan drawn under the table.
    property var shown: null
    property var execution: null
    property var drawing: null
    /// Where the selected input would get roads; a draft waits for this answer.
    property var roads: null
    property string roadsFor: ""
    readonly property string wantsRoads: row?.draft?.dataset ?? ""
    onWantsRoadsChanged: askRoads(wantsRoads)
    /// Solve was asked for before the answer. It goes ahead only when there is
    /// nothing to disclose; otherwise the notice is read first.
    property bool eager: false
    function askRoads(dataset: string) {
        eager = false
        roads = null
        roadsFor = dataset
        if (dataset) call("roads", "workbench.roads", {dataset})
    }
    readonly property bool startable: !!row?.draft?.preview && !saving && roads?.dataset === wantsRoads && !(roads.due && roads.blocked)
    property string drawn: ""
    /// What the drawing is of. Only two plans of one run show what moved.
    property string subject: ""
    property int replayed: -1
    property string loadedFor: ""
    /// Nothing of the row before stays under this one, however late it answers.
    function clear() {
        loadedFor = ""
        shown = null
        drawing = null
        drawn = ""
        execution = null
        latest.view = ++serial
    }
    function load() {
        if (!active || !row || loadedFor !== row.id) clear()
        if (!active || !row) return
        loadedFor = row.id
        execution = null
        if (row.execution) {
            shown = null
            drawing = null
            drawn = ""
            call("run", "workbench.run", {run: row.id})
        } else if (row.draft) {
            shown = null
            draw(row.draft.dataset && !row.draft.input?.held_out ? {dataset: row.draft.dataset} : null, row.draft.input?.revision ?? 0)
        } else call("run", "workbench.run", {run: row.id, max_matches: 0})
    }
    function draw(source: var, version: var) {
        const key = source ? JSON.stringify([source, version]) : ""
        if (key === drawn) return
        drawn = key
        if (!row?.draft) roads = null
        replayed = source?.snapshot_ms ?? -1
        if (source) call("view", "workbench.view", Object.assign({local_only: true}, source))
        else drawing = null
    }
    readonly property var costs: (shown?.analysis ?? []).filter(c => levels(c.score).some(v => v !== 0))
        .sort((a, b) => byScore(a, b))

    // ---- the run being put together ------------------------------------
    property string notice: ""
    /// The notice says what was done, not what went wrong.
    property bool done: false
    onNoticeChanged: if (!notice) done = false
    property bool saving: false
    property string submitted: ""
    /// Choices are named by the column that shows them.
    readonly property var cells: ["input", "optimizer", "profile", "limit", "problem"]
    property int cell: 0
    readonly property var shownColumn: ({input: "input", input_revision: "input", model: "optimizer", build: "optimizer",
        profile: "profile", profile_revision: "profile", seconds: "limit", problem: "problem"})
    /// The cell that keeps a run from starting.
    readonly property var faults: ({input_required: "input", unknown_dataset: "input", incompatible_versions: "optimizer", unknown_profile: "profile"})
    /// A changed value as its cell shows it: a digest by its first characters.
    function brief(field: string, value: var): string {
        if (value === null || value === undefined) return "—"
        if (field === "build") return String(value).slice(0, 8)
        if (field === "model") return modelName(value)
        if (field === "problem") return problems.find(p => p.id === value)?.name ?? String(value)
        if (field === "seconds") return value + " s"
        return field.endsWith("revision") ? "v" + value : String(value)
    }
    function changesOf(draft: var): var {
        const found = {}
        for (const change of draft.changes ?? []) {
            const key = shownColumn[change.field] ?? "other"
            found[key] = (found[key] ?? []).concat([change])
        }
        return found
    }
    function begin(args: var) {
        if (saving) return
        saving = true
        notice = ""
        call("save", "workbench.draft_save", args)
    }
    function repeat() {
        if (row?.run) begin({from_run: row.id})
    }
    function change(args: var) {
        if (!row?.draft) return
        begin(Object.assign({draft: row.draft.id, expected_edit: row.draft.edit_token}, args))
    }
    function start() {
        if (!startable) {
            eager = !saving && !!row?.draft?.preview && roads === null
            return
        }
        eager = false
        saving = true
        notice = ""
        submitted = row.draft.id
        call("submit", "workbench.draft_submit", {draft: row.draft.id, preview_token: row.draft.preview.preview_token})
    }
    function discard() {
        if (row?.draft && !saving) call("discard", "workbench.draft_delete", {draft: row.draft.id})
    }
    function stop() { if (row?.running) call("stop", "workbench.cancel", {run: row.id}) }
    function open() {
        if (row?.run) openRun(row.run)
        else if (row?.draft) edit("")
    }
    function edit(typed: string) {
        if (!row?.draft || saving) return
        table.positionViewAtIndex(table.currentIndex, ListView.Contain)
        editor.column = cells[cell]
        editor.typed = typed
        editor.open()
    }

    Connections {
        target: pane.app
        function onWorkbenchReply(tag: string, text: string) {
            const [family, kind, number] = tag.split(":")
            if (family !== "table" || pane.latest[kind] !== Number(number)) return
            const reply = JSON.parse(text)
            if (kind === "save" || kind === "submit") pane.saving = false
            if (reply.ok !== true) {
                if (kind === "view") {
                    pane.drawing = null
                    if (reply.code === "roads_required" && !pane.row?.draft && pane.shown) pane.askRoads(pane.shown.dataset)
                    return
                }
                pane.done = false
                pane.notice = reply.error ?? qsTr("The service did not answer")
                if (["save", "submit", "discard"].includes(kind)) pane.refresh()
                return
            }
            switch (kind) {
            case "runs": {
                pane.known = reply.token ?? ""
                if (!reply.unchanged) {
                    pane.moreExecutions = reply.more_executions ?? false
                    // Runs of one second keep the service's order: this sort is not stable.
                    if (!reply.executions?.length) pane.runs = reply.runs
                    else pane.runs = reply.runs.concat(reply.executions).map((r, i) => ({r, i}))
                        .sort((a, b) => Number(b.r.created_at) - Number(a.r.created_at) || a.i - b.i).map(x => x.r)
                }
                if (!pane.loaded) {
                    pane.loaded = true
                    if (!pane.row) pane.select(0)
                    pane.answered()
                }
                break
            }
            case "drafts":
                if (JSON.stringify(reply.drafts) !== JSON.stringify(pane.drafts)) pane.drafts = reply.drafts
                break
            case "save": {
                const known = pane.drafts.some(d => d.id === reply.draft.id)
                // Selected first: rows rebuild around the row that stays.
                pane.selected = reply.draft.id
                pane.drafts = known ? pane.drafts.map(d => d.id === reply.draft.id ? reply.draft : d) : [reply.draft].concat(pane.drafts)
                if (!known) table.positionViewAtBeginning()
                loadLater.restart()
                table.forceActiveFocus()
                // Replaces a listing asked for before this change.
                pane.call("drafts", "workbench.drafts", {})
                break
            }
            case "submit":
                pane.selected = reply.run.id
                pane.known = ""
                pane.runs = [reply.run].concat(pane.runs.filter(r => r.id !== reply.run.id))
                pane.drafts = pane.drafts.filter(d => d.id !== pane.submitted)
                pane.refresh()
                break
            case "discard":
                // The next row takes its place, as in any list.
                if (pane.selected === reply.deleted) {
                    const at = pane.rows.findIndex(r => r.id === reply.deleted)
                    pane.select(at + 1 < pane.rows.length ? at + 1 : at - 1)
                }
                pane.drafts = pane.drafts.filter(d => d.id !== reply.deleted)
                pane.call("drafts", "workbench.drafts", {})
                break
            case "stop": pane.refresh(); break
            case "rename": pane.notice = ""; pane.known = ""; pane.refresh(); break
            case "export": pane.done = true; pane.notice = qsTr("Exported to %1").arg(reply.path); break
            case "run":
                if (reply.execution) { if (reply.execution.id === pane.selected) pane.execution = reply.execution; break }
                if (reply.run?.id !== pane.selected) break
                pane.shown = reply.run
                pane.draw(reply.run.plan_digest ? {run: reply.run.id} : {dataset: reply.run.dataset}, reply.run.plan_digest)
                break
            case "roads": {
                if (reply.roads.dataset !== pane.roadsFor) break
                const go = pane.eager
                pane.eager = false
                pane.roads = reply.roads
                if (go && !roadNotice.needed) pane.start()
                break
            }
            case "view":
                if (!pane.row?.draft) pane.roads = null
                else if (pane.roads?.source) pane.call("roads", "workbench.roads", {dataset: pane.roadsFor})
                // An identical plan keeps its day, zoom and selection.
                if (reply.revision !== pane.drawing?.revision || pane.drawing?.view?.kind !== reply.view?.kind) {
                    pane.subject = pane.selected
                    pane.drawing = reply
                }
                break
            }
        }
    }

    Timer {
        // Renames and short external jobs can start and end between polls.
        interval: 5000
        repeat: true
        running: pane.active
        onTriggered: pane.refresh()
    }
    readonly property bool typing: {
        const focused = Window.activeFocusItem
        return !!focused && (focused instanceof TextInput || focused instanceof TextEdit)
    }
    component Key: Shortcut {
        property string action
        sequences: pane.keymap[action] ?? []
        enabled: pane.active && !editor.visible
    }
    Key { action: "page.search"; enabled: pane.active && !pane.typing && !editor.visible; onActivated: search.forceActiveFocus() }
    Key { action: "run.new"; onActivated: pane.begin({}) }
    Key { action: "run.repeat"; onActivated: pane.repeat() }
    Key { action: "run.start"; onActivated: pane.start() }

    // ---- columns -------------------------------------------------------
    readonly property var columns: {
        const wide = width
        const tight = wide < 900
        const list = [["mark", 40], ["input", 0], ["optimizer", wide > 1180 ? 300 : tight ? 130 : 180], ["profile", wide > 1180 ? 170 : tight ? 110 : 130], ["limit", tight ? 52 : 70],
                      ["score", tight ? 216 : 290], ["problem", wide > 1380 ? 160 : 0], ["started", wide > 1040 ? 120 : 0]]
        const rest = wide - Theme.space(3) - list.reduce((sum, c) => sum + c[1], 0)
        const at = {}
        let x = 0
        for (const [key, size] of list) {
            const w = key === "input" ? Math.max(140, rest) : size
            at[key] = {x: x, w: w}
            x += w
        }
        return at
    }
    readonly property bool hasOwner: columns.problem.w > 0

    /// One value of a row. On a run being put together it is a field; an amber
    /// edge marks what differs from the run it came from.
    component RunCell: Item {
        id: value
        required property var entry
        required property bool current
        required property string key
        property string text: ""
        property bool mono: false
        property bool alignEnd: false
        property string tail: ""
        /// Room kept at the end for something drawn beside the words.
        property real inset: 0
        property color ink: Theme.text
        readonly property var changes: entry.changes?.[key] ?? null
        readonly property bool fault: !!entry.fault && entry.fault === key
        readonly property bool cursor: !!entry.draft && current && table.activeFocus && pane.cells[pane.cell] === key
        x: pane.columns[key].x
        width: pane.columns[key].w
        height: table.line - 1
        visible: width > 0
        HoverHandler { id: over; cursorShape: value.entry.draft && pane.cells.includes(value.key) ? Qt.PointingHandCursor : Qt.ArrowCursor }
        ToolTip.visible: over.hovered && (!!value.changes || words.truncated)
        ToolTip.delay: 400
        ToolTip.text: value.changes ? value.changes.map(c => pane.brief(c.field, c.from) + " → " + pane.brief(c.field, c.to)).join("\n") : value.text
        Rectangle {
            anchors.fill: parent
            anchors.margins: 2
            visible: !!value.entry.draft && pane.cells.includes(value.key)
            radius: 3
            color: over.hovered ? Theme.hover : Theme.rail
            border.color: value.cursor ? Theme.mint : value.fault ? Theme.coral : value.changes ? Theme.amber : Theme.separator
            Rectangle { visible: !!value.changes || value.fault; width: 3; height: parent.height; radius: 1.5; color: value.fault ? Theme.coral : Theme.amber }
        }
        Text {
            id: words
            anchors.fill: parent
            leftPadding: Theme.space(2)
            rightPadding: Theme.space(2) + value.inset + (rest.visible ? rest.width : 0)
            verticalAlignment: Text.AlignVCenter
            horizontalAlignment: value.alignEnd ? Text.AlignRight : Text.AlignLeft
            color: value.ink
            font.family: value.mono ? "JetBrains Mono" : pane.app.bodyFamily
            font.pixelSize: Theme.sizeUi
            elide: Text.ElideRight
            textFormat: Text.PlainText
            text: value.text
        }
        Meta {
            id: rest
            visible: value.tail !== ""
            x: Math.min(words.contentWidth + Theme.space(3), value.width - width)
            anchors.verticalCenter: parent.verticalCenter
            font.family: "JetBrains Mono"
            rightPadding: Theme.space(2)
            text: value.tail
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        PageHeader {
            IconButton { act: pane.act.begin }
            IconButton { act: pane.act.repeat; text: qsTr("Repeat run") }
            Rectangle { Layout.preferredWidth: 1; Layout.preferredHeight: 18; color: Theme.separator }
            IconButton {
                objectName: "startRun"
                act: pane.act.start
                ink: Theme.mint
            }
            IconButton { act: pane.act.stop }
            IconButton { act: pane.act.discard }
            Rectangle { Layout.preferredWidth: 1; Layout.preferredHeight: 18; color: Theme.separator }
            IconButton { act: pane.act.open; text: qsTr("Open run") }
            IconButton { act: pane.act.compare }
            IconButton { act: pane.act.trial }
            Text {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                Layout.leftMargin: Theme.space(2)
                color: pane.done ? Theme.mint : Theme.coral
                font.pixelSize: Theme.sizeUi
                textFormat: Text.PlainText
                elide: Text.ElideRight
                text: pane.notice
                Accessible.role: Accessible.AlertMessage
                Accessible.name: text
                HoverHandler { id: noticeHover }
                ToolTip.visible: noticeHover.hovered && truncated
                ToolTip.text: text
            }
            IconButton { visible: pane.executionOffset > 0; glyph: "chevron-up"; text: qsTr("Newer formulation results"); onClicked: pane.executionPage(pane.executionOffset - 100) }
            IconButton { visible: pane.moreExecutions; glyph: "chevron-down"; text: qsTr("Older formulation results"); onClicked: pane.executionPage(pane.executionOffset + 100) }
            Meta { visible: search.text.trim() !== "" || owner.value !== ""; font.family: "JetBrains Mono"; text: pane.filteredRuns.length + "/" + pane.runs.length }
            // In a small window a message needs the room more than the filter does.
            ProblemFilter { id: owner; visible: pane.width >= 900 || pane.notice === ""; problems: pane.problems; Layout.preferredWidth: pane.width < 900 ? 130 : 160 }
            SearchField {
                id: search
                objectName: "runSearch"
                Layout.preferredWidth: pane.width > 1100 ? 240 : pane.width < 900 ? 140 : 160
                Accessible.name: qsTr("Search runs")
                sequences: pane.keymap["page.search"] ?? []
                onTextChanged: if (pane.runs.length > 1000) typed.restart(); else pane.settle()
                Keys.onDownPressed: { pane.settle(); pane.select(0); table.forceActiveFocus() }
                Keys.onReturnPressed: { pane.settle(); pane.select(pane.draftRows.length); table.forceActiveFocus() }
            }
        }

        Vacancy {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: pane.vacant
            title: qsTr("Runs")
            actions: [{text: qsTr("New run"), kind: "primary"}]
            onTriggered: pane.begin({})
        }

        SplitView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: !pane.vacant
            orientation: Qt.Vertical

            Rectangle {
                SplitView.preferredHeight: Math.min(parent?.height * 0.42, 28 + Math.max(4, pane.rows.length) * table.line)
                SplitView.minimumHeight: 28 + 3 * table.line
                color: Theme.surface
                clip: true

                component Head: ColumnHead {
                    required property string key
                    x: pane.columns[key].x
                    width: pane.columns[key].w
                    sorted: pane.order === key
                    descending: pane.descending
                    onClicked: pane.sortBy(key)
                }
                Item {
                    id: heads
                    width: parent.width
                    height: 28
                    Head { key: "input"; text: qsTr("Input") }
                    Head { key: "optimizer"; text: qsTr("Optimizer") }
                    Head { key: "profile"; text: qsTr("Profile") }
                    Head { key: "limit"; text: qsTr("Limit"); alignEnd: true }
                    Head { key: "score"; text: qsTr("Score") }
                    Head { key: "problem"; text: qsTr("Problem") }
                    Head { key: "started"; text: qsTr("Started"); alignEnd: true }
                    Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Theme.separator }
                }
                ListView {
                    id: table
                    readonly property int line: Theme.control + 2
                    objectName: "runTable"
                    anchors.fill: parent
                    anchors.topMargin: heads.height
                    clip: true
                    focus: true
                    activeFocusOnTab: true
                    keyNavigationEnabled: false
                    boundsBehavior: Flickable.StopAtBounds
                    highlightMoveDuration: 0
                    reuseItems: true
                    ScrollBar.vertical: ScrollBar {}
                    Accessible.role: Accessible.Table
                    Accessible.name: qsTr("Runs")
                    Accessible.description: pane.row ? [pane.row.input || qsTr("No input"), pane.row.optimizer, pane.row.profile, pane.row.score, pane.row.draft ? qsTr("Editing %1").arg(pane.cells[pane.cell]) : pane.row.status].filter(Boolean).join(", ") : ""

                    // Typing on a run being put together goes to its cell, ahead of single-key shortcuts.
                    Keys.onShortcutOverride: event => {
                        event.accepted = !!pane.row?.draft && !(event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier)) && pane.typed(event.text)
                    }
                    Keys.onPressed: event => {
                        const page = Math.max(1, Math.floor(height / line) - 1)
                        const at = currentIndex
                        const plain = !(event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier))
                        switch (event.key) {
                        case Qt.Key_Down: pane.select(Math.min(count - 1, at + 1)); break
                        case Qt.Key_Up: pane.select(Math.max(0, at - 1)); break
                        case Qt.Key_PageDown: pane.select(Math.min(count - 1, at + page)); break
                        case Qt.Key_PageUp: pane.select(Math.max(0, at - page)); break
                        case Qt.Key_Home: pane.select(0); break
                        case Qt.Key_End: pane.select(count - 1); break
                        case Qt.Key_Left:
                        case Qt.Key_Right:
                            if (!plain || !pane.row?.draft) { event.accepted = false; return }
                            pane.cell = Math.max(0, Math.min((pane.hasOwner ? 5 : 4) - 1, pane.cell + (event.key === Qt.Key_Left ? -1 : 1)))
                            break
                        case Qt.Key_Return:
                        case Qt.Key_Enter:
                            if (!plain) { event.accepted = false; return }
                            pane.open()
                            break
                        case Qt.Key_Space: if (pane.row?.run) pane.pick(pane.row.id); break
                        case Qt.Key_Delete: pane.discard(); break
                        case Qt.Key_F2: pane.perform("F2"); break
                        default:
                            if (Theme.asksForMenu(event) && pane.row) {
                                positionViewAtIndex(currentIndex, ListView.Contain)
                                pane.openMenu(Theme.space(3), (currentItem?.y ?? 0) + line, true)
                            } else if (event.matches(StandardKey.Copy)) pane.perform("Ctrl+C")
                            else if (plain && pane.row?.draft && pane.typed(event.text)) pane.edit(event.text)
                            else { event.accepted = false; return }
                        }
                        event.accepted = true
                    }

                    delegate: Rectangle {
                        id: line
                        required property var modelData
                        required property int index
                        readonly property bool current: pane.selected === modelData.id
                        readonly property bool ticked: pane.picked.includes(modelData.id)
                        readonly property var draft: modelData.draft ?? null
                        width: ListView.view?.width ?? 0
                        height: table.line
                        color: current ? Theme.raised : hover.hovered ? Theme.hover : Theme.surface
                        Accessible.role: Accessible.Row
                        Accessible.selected: current
                        Accessible.name: [modelData.input || qsTr("No input"), modelData.optimizer, modelData.profile, modelData.score, state.label, ticked ? qsTr("Marked") : ""].filter(Boolean).join(", ")
                        HoverHandler { id: hover }
                        TapHandler {
                            id: tap
                            acceptedButtons: Qt.LeftButton | Qt.RightButton
                            onTapped: (point, button) => {
                                table.forceActiveFocus()
                                pane.select(line.index)
                                if (button === Qt.RightButton) { pane.openMenu(point.position.x, line.y + point.position.y, false); return }
                                if (tap.point.modifiers & (Qt.ControlModifier | Qt.ShiftModifier)) { if (line.modelData.run) pane.pick(line.modelData.id); return }
                                if (!line.draft) return
                                const found = pane.cells.findIndex(key => point.position.x >= pane.columns[key].x && point.position.x < pane.columns[key].x + pane.columns[key].w)
                                if (found >= 0) { pane.cell = found; pane.edit("") }
                            }
                            onDoubleTapped: if (line.modelData.run) pane.open()
                        }
                        Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Theme.separator }
                        Rectangle { width: 2; height: parent.height; color: Theme.mint; visible: line.current }
                        Octagon {
                            id: state
                            x: 11
                            // Qt's software renderer draws a shape wholly outside a clip.
                            visible: line.y + y + height > table.contentY && line.y + y < table.contentY + table.height
                            anchors.verticalCenter: parent.verticalCenter
                            status: line.modelData.status
                            feasible: line.modelData.feasible ?? null
                        }

                        RunCell { entry: line.modelData; current: line.current; key: "input"; text: [line.modelData.input, line.modelData.label].filter(Boolean).join("  ·  "); tail: line.modelData.inputVersion ? "v" + line.modelData.inputVersion : "" }
                        Text {
                            visible: line.ticked
                            x: pane.columns.input.x + pane.columns.input.w - width - Theme.space(3)
                            anchors.verticalCenter: parent.verticalCenter
                            color: Theme.mint
                            font.pixelSize: Theme.sizeUi
                            font.weight: Font.DemiBold
                            text: "✓"
                        }
                        RunCell { entry: line.modelData; current: line.current; key: "optimizer"; text: line.modelData.optimizer ?? ""; inset: build.visible ? build.width + Theme.space(2) : 0 }
                        Digest {
                            id: build
                            visible: pane.columns.optimizer.w > 250 && !!line.modelData.build
                            x: pane.columns.optimizer.x + pane.columns.optimizer.w - width - Theme.space(2)
                            anchors.verticalCenter: parent.verticalCenter
                            digest: line.modelData.build ?? ""
                        }
                        RunCell { entry: line.modelData; current: line.current; key: "profile"; text: line.modelData.profile ?? ""; tail: line.modelData.version ? "v" + line.modelData.version : "" }
                        RunCell { entry: line.modelData; current: line.current; key: "limit"; mono: true; alignEnd: true; text: line.modelData.seconds ? line.modelData.seconds + " s" : "" }
                        ScoreReadout {
                            visible: !!line.modelData.score
                            x: pane.columns.score.x + Theme.space(2)
                            width: Math.min(implicitWidth, pane.columns.score.w - Theme.space(3))
                            anchors.verticalCenter: parent.verticalCenter
                            value: line.modelData.score ?? ""
                        }
                        // What stands between this row and a run, or what else it changes.
                        RunCell {
                            entry: line.modelData
                            current: line.current
                            key: "score"
                            visible: !!line.draft
                            readonly property var other: line.modelData.changes?.other ?? []
                            readonly property string blocked: line.draft?.blocked && line.draft.blocked.code !== "input_required" ? line.draft.blocked.error : ""
                            ink: blocked ? Theme.coral : Theme.amber
                            text: blocked || other.map(c => c.field.replace(/_/g, " ") + " " + (c.to ?? "—")).join("  ·  ")
                        }
                        RunCell { entry: line.modelData; current: line.current; key: "problem"; text: line.modelData.problemName ?? ""; ink: Theme.muted }
                        RunCell { entry: line.modelData; current: line.current; key: "started"; alignEnd: true; ink: Theme.muted; text: Theme.when(line.modelData.created) }
                    }
                }
                ActionMenu { id: menu }
                NameEditor {
                    id: naming
                    onRenamed: (record, name) => pane.call("rename", "workbench.run_update", {run: record.id, label: name, expected_label: record.label ?? ""})
                }
                CellEditor {
                    id: editor
                    app: pane.app
                    draft: pane.row?.draft ?? null
                    models: pane.models
                    problems: pane.problems
                    readonly property real rowY: heads.height + Math.max(0, table.currentIndex) * table.line - table.contentY + table.originY
                    x: pane.columns[column].x + 2
                    y: rowY
                    cellWidth: pane.columns[column].w - 4
                    rowHeight: table.line
                    adds: true
                    onAdd: pane.newDataset()
                    onChose: args => pane.change(args)
                    onClosed: table.forceActiveFocus()
                }
            }

            Item {
                SplitView.fillHeight: true
                SplitView.minimumHeight: 160
                Rectangle { anchors.fill: parent; color: Theme.canvas }

                RowLayout {
                    anchors.fill: parent
                    spacing: 0
                    visible: !pane.execution
                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        Layout.margins: Theme.space(3)
                        spacing: Theme.space(2)
                        RoadNotice {
                            id: roadNotice
                            Layout.fillWidth: true
                            Layout.maximumWidth: 640
                            roads: pane.roads
                            drawable: !pane.drawing && !pane.row?.draft?.input?.held_out
                            onDraw: pane.call("view", "workbench.view", JSON.parse(pane.drawn)[0])
                            onNetworkSettings: pane.networkSettings()
                        }
                        SearchTrace {
                            Layout.fillWidth: true
                            visible: points.length > 0
                            points: pane.shown?.points ?? []
                            monoFamily: pane.app.monoFamily
                            firstFeasibleMs: pane.shown?.telemetry?.first_feasible_ms ?? -1
                            elapsedMs: pane.shown?.telemetry?.elapsed_ms ?? 0
                            selectedMs: pane.replayed
                            interactive: !!pane.shown?.plan_digest
                            onInspect: point => {
                                const last = saved[saved.length - 1]
                                if (point.elapsed_ms === last?.elapsed_ms) pane.draw({run: pane.shown.id}, pane.shown.plan_digest)
                                else pane.draw({run: pane.shown.id, snapshot_ms: point.elapsed_ms}, "")
                            }
                        }
                        PlanDrawing {
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            visible: !!pane.drawing?.view
                            subject: pane.subject
                            planData: pane.drawing?.view ?? ({})
                            searchKeys: []
                            app: pane.app
                            canRank: false
                        }
                        Item { Layout.fillHeight: true; visible: !pane.drawing?.view }
                    }
                    DraftSettings {
                        visible: !!pane.row?.draft
                        Layout.fillHeight: true
                        Layout.preferredWidth: 340
                        app: pane.app
                        draft: pane.row?.draft ?? null
                        saving: pane.saving
                        dated: ["timeline", "routes"].includes(pane.models.find(m => m.id === pane.row?.model)?.view)
                        problemName: pane.row?.problemName ?? ""
                        onChose: args => pane.change(args)
                        Rectangle { width: 1; height: parent.height; color: Theme.separator }
                    }
                    Rectangle {
                        visible: pane.costs.length > 0
                        Layout.fillHeight: true
                        Layout.preferredWidth: pane.width > 1250 ? 400 : pane.width < 900 ? 240 : 290
                        color: Theme.surface
                        Rectangle { width: 1; height: parent.height; color: Theme.separator }
                        ListView {
                            anchors.fill: parent
                            anchors.leftMargin: 1
                            clip: true
                            model: pane.costs
                            activeFocusOnTab: true
                            boundsBehavior: Flickable.StopAtBounds
                            ScrollBar.vertical: ScrollBar {}
                            Accessible.role: Accessible.List
                            Accessible.name: qsTr("Constraint costs")
                            delegate: Item {
                                id: cost
                                required property var modelData
                                width: ListView.view?.width ?? 0
                                height: table.line
                                HoverHandler { id: costHover }
                                ToolTip.visible: costHover.hovered
                                ToolTip.delay: 400
                                ToolTip.text: modelData.name + (modelData.match_count !== undefined ? "   " + modelData.match_count + " ×" : "")
                                Rectangle { anchors.fill: parent; color: costHover.hovered ? Theme.hover : "transparent" }
                                Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Theme.separator }
                                RowLayout {
                                    anchors.fill: parent
                                    anchors.leftMargin: Theme.space(3)
                                    anchors.rightMargin: Theme.space(4)
                                    Caption { Layout.fillWidth: true; Layout.minimumWidth: 0; text: cost.modelData.name }
                                    ScoreReadout { value: cost.modelData.score.split("/").filter(part => parseFloat(part) !== 0).join("/") }
                                }
                            }
                        }
                    }
                }

                // A stored formulation result has no plan of a model to draw.
                GridLayout {
                    id: stored
                    readonly property var result: pane.execution?.result ?? null
                    readonly property var checked: pane.execution?.checked ?? null
                    visible: !!pane.execution
                    x: Theme.space(5)
                    y: Theme.space(4)
                    width: parent.width - 2 * x
                    columns: 2
                    columnSpacing: Theme.space(6)
                    rowSpacing: Theme.space(2)
                    component Fact: Caption { Layout.fillWidth: true; color: Theme.text; font.family: "JetBrains Mono"; wrapMode: Text.WrapAnywhere; elide: Text.ElideNone }
                    Meta { text: qsTr("Formulation") }
                    Fact { text: [stored.result?.file, pane.row?.inputVersion ? "v" + pane.row.inputVersion : ""].filter(Boolean).join("  ·  ") || "—" }
                    Meta { visible: !!stored.result?.candidate; text: qsTr("Checked") }
                    Fact { visible: !!stored.result?.candidate; text: [stored.checked?.name ?? qsTr("Deleted dataset"), stored.checked?.revision ? "r" + stored.checked.revision : ""].filter(Boolean).join("  ·  ") }
                    Meta { visible: !!stored.result?.candidate?.evaluation; text: qsTr("Model score") }
                    ScoreReadout { visible: !!stored.result?.candidate?.evaluation; value: stored.result?.candidate?.evaluation?.score ?? "" }
                    Meta { text: qsTr("Status") }
                    Fact { text: [stored.result?.report?.mode, stored.result?.report?.status].filter(Boolean).join("  ·  ") || "—" }
                    Meta { text: qsTr("Objective") }
                    Fact { text: stored.result?.report?.objective ?? "—" }
                    Meta { text: qsTr("Bound") }
                    Fact { text: stored.result?.report?.bound ?? "—" }
                    Meta { text: qsTr("Business rules") }
                    Fact { text: stored.result?.report?.domain_verdict ?? qsTr("unknown") }
                    RowLayout {
                        Layout.columnSpan: 2
                        Layout.topMargin: Theme.space(2)
                        StudioButton { visible: !!stored.checked; text: qsTr("Open dataset"); onClicked: pane.openDataset(stored.checked.dataset, stored.result.candidate.model) }
                        StudioButton { text: qsTr("Open stored version"); onClicked: pane.openSource(stored.result.digest, stored.result.file) }
                        StudioButton { text: qsTr("Verified report"); onClicked: pane.openSource(pane.execution.artifact, qsTr("Report · %1").arg(stored.result.file)) }
                    }
                }
            }
        }
    }
}
