pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import ai.solverforge.studio

ColumnLayout {
    id: pane
    required property AppController app
    property string pending: ""
    property int serial: 0
    property var models: []
    property var card: null
    property var report: null
    property string markdown: ""
    property string reportDigest: ""
    property string savedPath: ""
    readonly property bool reviewing: reportDigest !== ""
    function leaveReport() {
        reportDigest = ""
        markdown = ""
        savedPath = ""
        destination.clear()
        sourceMode.checked = false
        error = ""
    }
    property var datasets: []
    property var versions: []
    readonly property var choicesList: (card?.version_choices ?? []).map(entry => ({
        id: JSON.stringify(entry.version), name: versionLabel(entry.version, entry.name)
    }))
    function versionLabel(version: var, profile: string): string {
        return version ? version.model + " · " + profile + " · " + (version.build?.slice(0, 12) ?? qsTr("unknown build")) : profile
    }
    property string error: ""
    property bool removing: false
    property bool frontierOnly: false
    property string searchRun: ""
    property string traceTag: ""
    property var traceRun: null
    property string traceError: ""
    function loadTrace() {
        if (!searchRun || traceTag) return
        traceTag = "experiment-trace:" + (++serial)
        app.workbench(traceTag, "workbench.run", JSON.stringify({run: searchRun, max_matches: 0}))
    }
    onSearchRunChanged: {
        traceTag = ""
        traceRun = null
        traceError = ""
        loadTrace()
    }
    function measure(value: var, unit: string): string {
        return typeof value === "number" ? value.toLocaleString(Qt.locale(), "f", Number.isInteger(value) ? 0 : 2) + unit : qsTr("not measured")
    }
    readonly property var visibleCells: {
        const cells = (report?.cells ?? []).concat(report?.final?.cells ?? [])
        return frontierOnly ? cells.filter(cell => (cell.samples ?? []).some(sample => sample.frontier === true)) : cells
    }
    onFrontierOnlyChanged: results.positionViewAtBeginning()
    readonly property int total: (card?.datasets ?? []).filter(d => datasets.includes(d.id) && !d.held_out).length * versions.length * repeats.value
    property var preview: null
    property string previewTag: ""
    readonly property var budget: report?.budget ?? null
    readonly property string proposal: !card || report || !datasets.length || !versions.length || total > 200 || judge.currentIndex < 0 || !card.profiles[judge.currentIndex] ? "" : JSON.stringify({
        datasets, versions: versions.map(key => JSON.parse(key)), judge: card.profiles[judge.currentIndex].id, repeats: repeats.value,
        priority: priority.value, overrides: {solve: {seconds: seconds.value}},
        budget_wall_s: wall.value, budget_cpu_s: cpu.value, memory_mb_per_run: memory.value, disk_mb: disk.value
    })
    onProposalChanged: {
        preview = null
        previewTag = ""
        planTimer.restart()
    }
    Timer {
        id: planTimer
        interval: 180
        onTriggered: {
            if (!pane.proposal || pane.pending) return
            pane.previewTag = "matrix:" + (++pane.serial)
            pane.app.workbench(pane.previewTag, "workbench.experiment_plan", pane.proposal)
        }
    }
    readonly property bool active: !!report && !!(report.statuses.queued || report.statuses.solving || report.awaiting_judge)
    signal closed()
    signal inspect(string modelId, string runId, var point)
    spacing: Theme.space(3)

    function request(op: string, args: var) {
        error = ""
        pending = "trial:" + (++serial)
        app.workbench(pending, "workbench." + op, JSON.stringify(args))
    }
    function begin(id: string) {
        leaveReport()
        searchRun = ""
        frontierOnly = false
        report = null
        card = null
        removing = false
        models = []
        name.clear()
        if (id) request("experiment", {experiment:id})
        else request("models", {})
    }
    function choose(id: string) {
        card = null
        datasets = []
        versions = []
        request("model", {model:id, include_versions:true})
    }
    function toggle(ids: var, key: string): var {
        return ids.includes(key) ? ids.filter(k => k !== key) : ids.concat(key)
    }
    Connections {
        target: pane.app
        function onWorkbenchReply(tag: string, text: string) {
            if (pane.traceTag && tag === pane.traceTag) {
                pane.traceTag = ""
                const detail = JSON.parse(text)
                if (!detail.ok) pane.traceError = detail.error
                else if (detail.run.id === pane.searchRun) {
                    pane.traceRun = detail.run
                    pane.traceError = ""
                }
                return
            }
            if (pane.previewTag && tag === pane.previewTag) {
                pane.previewTag = ""
                const estimate = JSON.parse(text)
                pane.error = estimate.ok ? "" : estimate.error
                pane.preview = estimate.plan ?? null
                return
            }
            if (tag !== pane.pending) return
            pane.pending = ""
            const reply = JSON.parse(text)
            if (!reply.ok) { pane.error = reply.error; return }
            if (reply.path && reply.report_digest === pane.reportDigest) {
                pane.savedPath = reply.path
                return
            }
            if (reply.deleted) { pane.closed(); return }
            if (reply.models) {
                pane.models = reply.models
                if (pane.models.length) { modelChoice.currentIndex = 0; pane.choose(pane.models[0].id) }
            } else if (reply.model) {
                pane.card = reply.model
                pane.datasets = reply.model.datasets.filter(d => !d.held_out).slice(0,1).map(d => d.id)
                pane.versions = reply.model.version_choices.filter(v => v.selected).map(v => JSON.stringify(v.version))
                judge.currentIndex = Math.max(0, reply.model.profiles.findIndex(p => p.read_only))
            } else if (reply.experiment) {
                pane.report = reply.experiment
                if (reply.markdown && !pane.active) {
                    pane.markdown = reply.markdown
                    pane.reportDigest = reply.report_digest
                    pane.savedPath = ""
                    reportText.cursorPosition = 0
                } else if (pane.reviewing) pane.leaveReport()
                if (["queued", "solving"].includes(pane.traceRun?.status)) pane.loadTrace()
            }
        }
    }
    Timer {
        interval: 1000
        repeat: true
        running: pane.visible && pane.active && !pane.pending && !pane.error && !pane.removing
        onTriggered: pane.request("experiment", {experiment:pane.report.id})
    }
    RowLayout {
        visible: !!pane.report && !pane.reviewing
        StudioButton {
            visible: !!pane.report?.held_out_datasets?.length && !pane.report?.final_run_at && !pane.removing
            enabled: !pane.pending && pane.report?.status === "completed" && pane.report?.budget?.left_cpu_s > 0
            text: qsTr("Run held-out datasets (%1)").arg(pane.report?.held_out_datasets?.length ?? 0)
            onClicked: pane.request("experiment_final", {experiment:pane.report.id})
        }
        Item { Layout.fillWidth: true }
        StudioButton {
            visible: !pane.active && !pane.removing
            enabled: !pane.pending
            text: qsTr("What did you learn?")
            onClicked: pane.request("experiment", {experiment:pane.report.id, include_report:true})
        }
        StudioButton { visible: !!pane.report; enabled: !pane.pending; text: qsTr("Refresh"); onClicked: pane.request("experiment", {experiment:pane.report.id}) }
        StudioButton { visible: pane.active; enabled: !pane.pending; text: qsTr("Stop"); onClicked: pane.request("experiment_cancel", {experiment:pane.report.id}) }
        StudioButton { visible: !!pane.report && !pane.active; enabled: !pane.pending; text: pane.removing ? qsTr("Keep") : qsTr("Delete…"); onClicked: pane.removing = !pane.removing }
        StudioButton { visible: pane.removing; enabled: !pane.pending; text: qsTr("Delete experiment and runs"); onClicked: pane.request("experiment_delete", {experiment:pane.report.id,confirmed:true}) }
    }
    Caption { visible: !!pane.error; text: pane.error; color: Theme.coral; Layout.fillWidth: true; wrapMode: Text.Wrap }
    FolderDialog {
        id: chooseReport
        title: qsTr("Choose report folder")
        onAccepted: destination.text = pane.app.localPath(selectedFolder) + "/experiment-" + pane.report.id + ".md"
    }
    RowLayout {
        visible: pane.reviewing
        enabled: !pane.pending
        StudioButton { text: qsTr("Back to results"); onClicked: pane.leaveReport() }
        CheckBox { id: sourceMode; text: qsTr("Markdown source") }
        StudioButton {
            text: qsTr("Refresh report")
            onClicked: pane.request("experiment", {experiment:pane.report.id, include_report:true})
        }
        TextField {
            id: destination
            Layout.fillWidth: true
            placeholderText: qsTr("New report file (.md)")
            Accessible.name: placeholderText
            onTextChanged: { pane.savedPath = ""; pane.error = "" }
        }
        StudioButton { text: qsTr("Folder…"); onClicked: chooseReport.open() }
        StudioButton {
            text: qsTr("Export Markdown")
            kind: "primary"
            enabled: !!destination.text.trim() && !pane.savedPath
            onClicked: pane.request("experiment_export", {experiment:pane.report.id, report_digest:pane.reportDigest, path:destination.text.trim()})
        }
    }
    Caption {
        visible: !!pane.savedPath
        Layout.fillWidth: true
        elide: Text.ElideMiddle
        color: Theme.mint
        text: qsTr("Saved to %1").arg(pane.savedPath)
    }
    ScrollView {
        visible: pane.reviewing
        Layout.fillWidth: true
        Layout.fillHeight: true
        clip: true
        TextArea {
            id: reportText
            Accessible.name: qsTr("Experiment report")
            readOnly: true
            selectByMouse: true
            textFormat: sourceMode.checked ? TextEdit.PlainText : TextEdit.MarkdownText
            wrapMode: TextEdit.Wrap
            font.family: sourceMode.checked ? pane.app.monoFamily : pane.app.bodyFamily
            font.pixelSize: Theme.sizeUi
            padding: Theme.space(3)
            color: Theme.text
            background: Rectangle { color: Theme.surface }
            text: pane.markdown
            onTextFormatChanged: {
                text = Qt.binding(() => pane.markdown)
                cursorPosition = 0
            }
        }
    }
    RowLayout {
        visible: !pane.report
        ComboBox {
            id: modelChoice
            Layout.preferredWidth: 260
            model: pane.models
            textRole: "name"
            Accessible.name: qsTr("Model")
            onActivated: index => pane.choose(pane.models[index].id)
        }
        TextField { id: name; Layout.fillWidth: true; placeholderText: qsTr("Experiment name"); Accessible.name: placeholderText }
    }
    RowLayout {
        visible: !pane.report
        component Choices: ColumnLayout {
            id: choices
            required property string title
            required property var entries
            required property var selected
            signal picked(string key)
            Layout.fillWidth: true
            Layout.fillHeight: true
            Heading { text: choices.title }
            ListView {
                id: options
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                model: choices.entries
                ScrollBar.vertical: ScrollBar {}
                delegate: CheckBox {
                    required property var modelData
                    width: options.width
                    text: modelData.held_out ? qsTr("%1 · held out").arg(modelData.name) : modelData.name
                    checked: choices.selected.includes(modelData.id)
                    onClicked: choices.picked(modelData.id)
                }
            }
        }
        Choices { title: qsTr("Datasets"); entries: pane.card?.datasets ?? []; selected: pane.datasets; onPicked: key => pane.datasets = pane.toggle(pane.datasets,key) }
        Choices { title: qsTr("Optimizer versions"); entries: pane.choicesList; selected: pane.versions; onPicked: key => pane.versions = pane.toggle(pane.versions,key) }
    }
    GridLayout {
        visible: !pane.report
        columns: 4
        Meta { text: qsTr("Compare under") }
        ComboBox { id: judge; model: pane.card?.profiles ?? []; textRole: "name"; Accessible.name: qsTr("Comparison profile"); Layout.fillWidth: true }
        Meta { text: qsTr("Repeats") }
        SpinBox { id: repeats; from: 1; to: 20; value: 1; editable: true; Accessible.name: qsTr("Repeats") }
        Meta { text: qsTr("Seconds per solve") }
        SpinBox { id: seconds; from: 1; to: 86400; value: 5; editable: true; Accessible.name: qsTr("Seconds per solve") }
        Meta { text: qsTr("Priority") }
        SpinBox { id: priority; from: 0; to: 10; value: 3; Accessible.name: qsTr("Priority") }
        Meta { text: qsTr("Wall seconds") }
        SpinBox { id: wall; from: 1; to: 2147483647; value: 3600; editable: true; Accessible.name: qsTr("Wall seconds") }
        Meta { text: qsTr("CPU seconds") }
        SpinBox { id: cpu; from: 1; to: 2147483647; value: 3600; editable: true; Accessible.name: qsTr("CPU seconds") }
        Meta { text: qsTr("MiB per run") }
        SpinBox { id: memory; from: 32; to: 1048576; value: 4096; editable: true; Accessible.name: qsTr("Memory per run in MiB") }
        Meta { text: qsTr("Disk MiB") }
        SpinBox { id: disk; from: 1; to: 1048576; value: 1024; editable: true; Accessible.name: qsTr("Disk in MiB") }
    }
    RowLayout {
        visible: !pane.report
        Layout.fillWidth: true
        spacing: Theme.space(6)
        Meter {
            Layout.fillWidth: true
            label: qsTr("Datasets %1  ×  Versions %2  ×  Repeats %3").arg(pane.datasets.length - (pane.preview?.held_out_count ?? 0)).arg(pane.versions.length).arg(repeats.value)
                   + (pane.preview?.held_out_count ? qsTr(" · %1 held out").arg(pane.preview.held_out_count) : "")
            detail: !pane.preview ? "" : qsTr("%1 CPU s · about %2 s elapsed · %3").arg(pane.preview.cpu_s).arg(pane.preview.estimated_wall_s).arg(pane.preview.fits ? qsTr("fits") : qsTr("partial results only"))
            used: pane.preview?.runs ?? pane.total
            limit: 200
            unit: qsTr("solves")
        }
        StudioButton {
            kind: "primary"
            text: pane.total > 200 ? qsTr("Limit: 200 solves") : !pane.preview ? qsTr("Start") : qsTr("Start %1 runs, at most %2 CPU-minutes").arg(pane.preview.runs).arg(Math.ceil(Math.min(cpu.value, pane.preview.cpu_s) / 60))
            enabled: !pane.pending && !!pane.preview && !!pane.proposal
            onClicked: pane.request("experiment_create", Object.assign(JSON.parse(pane.proposal), {name: name.text}))
        }
    }
    Meter {
        Layout.fillWidth: true
        visible: !!pane.budget && !pane.reviewing
        label: pane.report?.status === "budget_spent" ? qsTr("Budget spent") : qsTr("CPU budget")
        used: (pane.budget?.spent_cpu_s ?? 0) + (pane.budget?.reserved_cpu_s ?? 0)
        limit: pane.budget?.budget_cpu_s ?? 0
        unit: qsTr("s")
        detail: !pane.budget ? "" : qsTr("%1 s spent · %2 s reserved · %3 s left").arg(pane.budget.spent_cpu_s).arg(pane.budget.reserved_cpu_s).arg(pane.budget.left_cpu_s)
    }
    Caption {
        visible: !!pane.report && !pane.reviewing
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        text: !pane.report ? "" : qsTr("%1 · %2 awaiting evaluation").arg(Object.entries(pane.report.statuses).map(pair => pair[1] + " " + pair[0]).join("  ·  ")).arg(pane.report.awaiting_judge)
    }
    Caption {
        visible: !!pane.report?.judge_errors?.length && !pane.reviewing
        Layout.fillWidth: true
        color: Theme.coral
        text: pane.report?.judge_errors?.[0]?.error?.error ?? ""
    }
    RowLayout {
        visible: !!pane.report && !pane.reviewing
        Layout.fillWidth: true
        CheckBox {
            text: qsTr("Observed frontier only")
            checked: pane.frontierOnly
            onToggled: pane.frontierOnly = checked
        }
        Caption {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: qsTr("Frontier: no run is better on both score and time.")
        }
    }
    ListView {
        id: results
        visible: !!pane.report && !pane.reviewing
        Layout.fillWidth: true
        Layout.fillHeight: true
        model: pane.visibleCells
        clip: true
        spacing: Theme.space(3)
        ScrollBar.vertical: ScrollBar {}
        header: Column {
            width: results.width
            Caption {
                width: parent.width
                visible: !!pane.report?.final_run_at
                text: qsTr("Held-out run started %1 · Results shown separately from the working ranking.").arg(new Date(Number(pane.report?.final_run_at ?? 0) * 1000).toLocaleString())
                wrapMode: Text.Wrap
                elide: Text.ElideNone
            }
            Caption {
                width: parent.width
                visible: pane.frontierOnly && !pane.visibleCells.length
                wrapMode: Text.Wrap
                elide: Text.ElideNone
                text: pane.active ? qsTr("No timed feasible run yet. Results update as each run finishes.")
                                  : qsTr("No timed feasible runs.")
            }
            Repeater {
                model: pane.frontierOnly ? [] : pane.report?.ranking ?? []
                delegate: Heading {
                    required property var modelData
                    width: results.width
                    wrapMode: Text.Wrap
                    text: qsTr("%1.  %2   ·   %3/%4 feasible   ·   mean place %5").arg(modelData.place).arg(pane.versionLabel(modelData.version,modelData.profile)).arg(modelData.feasible).arg(modelData.runs).arg(modelData.average_place ?? "—")
                }
            }
        }
        delegate: ColumnLayout {
            id: cell
            required property var modelData
            width: results.width - Theme.space(5)
            Rule {}
            RowLayout {
                Caption { Layout.fillWidth: true; wrapMode: Text.Wrap; text: (pane.report?.held_out_datasets?.includes(cell.modelData.dataset_id) ? qsTr("Held out · ") : "") + (pane.report?.dataset_names[ cell.modelData.dataset_id ] ?? cell.modelData.dataset_id) + "  ·  " + pane.versionLabel(cell.modelData.version,pane.report?.profile_names[cell.modelData.profile_id] ?? cell.modelData.profile_id) }
                Meta { visible: !pane.frontierOnly; text: qsTr("%1/%2 evaluated").arg(cell.modelData.finished).arg(cell.modelData.runs) }
                StudioButton { visible: !pane.frontierOnly; text: qsTr("Open best"); enabled: !!cell.modelData.best; onClicked: pane.inspect(cell.modelData.version.model,cell.modelData.best.run_id, null) }
            }
            Caption {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: cell.modelData.formulation_file
                    ? qsTr("Formulation: %1").arg(cell.modelData.formulation_file) + (cell.modelData.best?.sense ? " · " + cell.modelData.best.sense : "")
                    : qsTr("Scored by the original model · %1").arg(pane.report?.judge_name ?? pane.report?.judge ?? "")
            }
            Caption {
                readonly property var pairs: cell.modelData.paired
                visible: !pane.frontierOnly && !!pairs
                Layout.fillWidth: true
                wrapMode: Text.WrapAnywhere
                elide: Text.ElideNone
                text: {
                    if (!pairs) return ""
                    const count = qsTr("Δ against first version · %1/%2 matched").arg(pairs.matched).arg(pairs.planned)
                    if (!pairs.matched) return count + qsTr(" · spread not measured")
                    const middle = pairs.lower_middle === pairs.upper_middle ? pairs.lower_middle
                        : qsTr("%1 to %2").arg(pairs.lower_middle).arg(pairs.upper_middle)
                    return count + qsTr(" · middle %1 · range %2 to %3").arg(middle).arg(pairs.minimum).arg(pairs.maximum)
                }
            }
            Meta { visible: !pane.frontierOnly && !!cell.modelData.best; text: qsTr("Best %1   ·   Median %2   ·   Worst %3   ·   %4 ms").arg(cell.modelData.best?.score ?? "—").arg(cell.modelData.median ?? "—").arg(cell.modelData.worst ?? "—").arg(cell.modelData.mean_elapsed_ms ?? "—") }
            Caption { visible: !pane.frontierOnly; Layout.fillWidth: true; wrapMode: Text.Wrap; text: (pane.report?.kpis ?? []).filter(k => cell.modelData.kpis[k.id] !== undefined).map(k => k.label + "  " + cell.modelData.kpis[k.id] + " " + k.unit).join("   ·   ") }
            Repeater {
                model: cell.modelData.samples ?? []
                delegate: ColumnLayout {
                    id: sample
                    required property var modelData
                    readonly property var record: modelData
                    visible: !pane.frontierOnly || record.frontier === true
                    Layout.fillWidth: true
                    readonly property var stats: record.search
                    readonly property bool expanded: pane.searchRun === record.run_id
                    RowLayout {
                        Layout.fillWidth: true
                        StudioButton {
                            text: sample.record.repeat ? qsTr("Run %1").arg(sample.record.repeat) : qsTr("Open run")
                            Accessible.name: text + " · " + sample.record.run_id
                            onClicked: pane.inspect(cell.modelData.version.model, sample.record.run_id, null)
                        }
                        Caption {
                            Layout.fillWidth: true
                            wrapMode: Text.WrapAnywhere
                            color: sample.record.feasible === false ? Theme.coral : Theme.text
                            text: [sample.record.score ?? qsTr("No comparison score"), sample.record.status,
                                sample.record.formulation_check ? qsTr("Original: %1 · Domain: %2").arg(sample.record.formulation_check.original_feasibility).arg(sample.record.formulation_check.domain_feasibility) : "",
                                sample.record.elapsed_ms != null ? sample.record.elapsed_ms + " ms" : qsTr("Time unavailable"),
                                sample.record.feasible === false ? qsTr("Infeasible") : ""].filter(Boolean).join("  ·  ")
                        }
                        Meta { visible: sample.record.frontier === true; color: Theme.mint; text: qsTr("Observed frontier") }
                        StudioButton {
                            visible: !!sample.record.baseline_run
                            kind: "quiet"
                            text: sample.record.matched_budget === false ? qsTr("Different budgets")
                                : qsTr("Δ %1 vs first").arg(sample.record.delta ?? qsTr("not measured"))
                            Accessible.name: qsTr("Open paired baseline: %1").arg(text)
                            onClicked: pane.inspect(pane.report.versions[0].model, sample.record.baseline_run, null)
                        }
                        StudioButton {
                            kind: "quiet"
                            text: sample.expanded ? qsTr("Hide search") : qsTr("Search details")
                            Accessible.name: text + " · " + sample.record.run_id
                            onClicked: pane.searchRun = sample.expanded ? "" : sample.record.run_id
                        }
                    }
                    Caption {
                        Layout.fillWidth: true
                        wrapMode: Text.Wrap
                        elide: Text.ElideNone
                        text: qsTr("First feasible: %1   ·   Moves/s: %2   ·   Improving moves/s: %3")
                            .arg(pane.measure(sample.stats?.first_feasible_ms, " ms"))
                            .arg(pane.measure(sample.stats?.moves_per_second, ""))
                            .arg(pane.measure(sample.stats?.improvements_per_second, ""))
                    }
                    Caption {
                        visible: sample.expanded
                        Layout.fillWidth: true
                        wrapMode: Text.Wrap
                        text: pane.traceError || (pane.traceRun?.points?.length ? qsTr("Best search score over time · Select a saved point to inspect the plan")
                            : pane.traceTag ? qsTr("Loading search history…") : qsTr("Score history not measured"))
                    }
                    SearchTrace {
                        Layout.fillWidth: true
                        visible: points.length > 0
                        points: sample.expanded ? (pane.traceRun?.points ?? []) : []
                        monoFamily: pane.app.monoFamily
                        interactive: sample.expanded
                        onInspect: point => pane.inspect(cell.modelData.version.model, sample.record.run_id, point)
                    }
                    Caption {
                        visible: sample.expanded
                        Layout.fillWidth: true
                        wrapMode: Text.WrapAnywhere
                        elide: Text.ElideNone
                        text: {
                            if (!sample.expanded) return ""
                            const phases = (sample.stats?.phases ?? []).map(p => p.phase + ": " + pane.measure(p.elapsed_ms, " ms"))
                            const selectors = (sample.stats?.selectors ?? []).map(s =>
                                qsTr("%1 · accepted %2 · rejected %3 · not doable %4 · ignored %5")
                                    .arg(s.label).arg(pane.measure(s.accepted, "")).arg(pane.measure(s.rejected, ""))
                                    .arg(pane.measure(s.not_doable, "")).arg(pane.measure(s.ignored, "")))
                            return (phases.join("   ·   ") || qsTr("Phase times not measured")) + "\n"
                                + (selectors.join("\n") || qsTr("Move selectors not measured"))
                        }
                    }
                }
            }
        }
    }
}
