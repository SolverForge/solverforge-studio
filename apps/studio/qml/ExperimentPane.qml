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
        claim.clear()
        conditions.clear()
        sourceMode.checked = false
        error = ""
    }
    property var datasets: []
    property var versions: []
    // What can be compared, whatever model it belongs to. The first input
    // decides the model; everything else is checked against it.
    property var inputs: []
    property var profiles: []
    property var revisions: ({})
    property string wantedJudge: ""
    property string cardTag: ""
    property var building: ({})
    readonly property string domain: inputs.find(d => d.id === datasets[0])?.model_id ?? ""
    readonly property bool mixed: datasets.some(id => inputs.some(d => d.id === id && d.model_id !== domain))
    readonly property var pairs: versions.map(key => JSON.parse(key))
    onDomainChanged: {
        card = null
        cardTag = ""
        if (!domain) return
        cardTag = "experiment-card:" + (++serial)
        app.workbench(cardTag, "workbench.model", JSON.stringify({model: domain}))
    }
    function pairKey(v: var): string { return JSON.stringify({model: v.model, build: v.build, profile: v.profile}) }
    /// A choice from the list: one already in the grid leaves it.
    function pickVersion(v: var) {
        if (v.build) { versions = toggle(versions, pairKey(v)); return }
        const held = versions.find(key => JSON.parse(key).profile === v.profile)
        if (held) { versions = toggle(versions, held); return }
        const tag = "experiment-build:" + (++serial)
        building[tag] = v
        app.workbench(tag, "workbench.compatible", JSON.stringify({model: v.model}))
    }
    /// The unfinished setup, to start from again.
    function setup(): var {
        return {datasets, versions: pairs, revisions, seconds: solveSeconds.value, repeats: repeatCount.value,
                judge: card?.profiles[judge.currentIndex]?.id ?? "", name: name.text}
    }
    function pick(column: string, at: Item) {
        picker.opener = at
        picker.column = column
        placePicker()
        picker.open()
    }
    /// The button moves on as its choices join the grid.
    function placePicker() {
        if (!picker.opener) return
        const spot = picker.opener.mapToItem(pane, 0, picker.opener.height)
        picker.x = spot.x
        picker.y = spot.y
    }
    onVersionsChanged: Qt.callLater(placePicker)
    onDatasetsChanged: Qt.callLater(placePicker)
    CellEditor {
        id: picker
        property Item opener: null
        app: pane.app
        many: true
        models: pane.models
        domain: pane.domain
        draft: ({dataset: pane.datasets[0], model: pane.pairs[0]?.model})
        marked: column === "input" ? pane.datasets : pane.pairs.map(v => pane.datasets.length ? [v.model, v.build, v.profile].join(" ") : v.profile)
        onChose: args => { if (args.dataset) pane.datasets = pane.toggle(pane.datasets, args.dataset); else pane.pickVersion(args) }
        onClosed: opener?.forceActiveFocus()
    }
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
    readonly property var allCells: (report?.cells ?? []).concat(report?.final?.cells ?? [])
    readonly property var focusCell: allCells.find(c => c.samples.some(s => s.run_id === searchRun)) ?? null
    function selectResult() {
        const valid = s => !frontierOnly || s.frontier === true
        if (focusCell?.samples.some(s => s.run_id === searchRun && valid(s))) return
        const first = allCells.find(c => c.samples.some(valid))
        searchRun = first?.samples.find(s => s.run_id === first.best?.run_id && valid(s))?.run_id ?? first?.samples.find(valid)?.run_id ?? ""
    }
    onFrontierOnlyChanged: selectResult()
    readonly property int total: inputs.filter(d => datasets.includes(d.id) && !d.held_out).length * versions.length * repeatCount.value
    property var preview: null
    property string previewTag: ""
    property var reviewChoices: ({})
    readonly property var checks: (preview?.inputs ?? []).filter(i => i.checks?.length)
    readonly property bool checksReady: checks.every(i => !!i.association)
    onPreviewChanged: acceptChecks.checked = false
    readonly property var budget: report?.budget ?? null
    function checkWarning(status: string): string {
        return status === "mismatch" ? qsTr("Correctness check failed") : qsTr("Correctness not checked")
    }
    readonly property string proposal: !card || report || !datasets.length || !versions.length || total > 200 || judge.currentIndex < 0 || !card.profiles[judge.currentIndex] ? "" : JSON.stringify({
        problem: originProblem.problem, problem_revision: originProblem.problem_revision, datasets, versions: versions.map(key => JSON.parse(key)), judge: card.profiles[judge.currentIndex].id, repeats: repeatCount.value,
        checks: reviewChoices, priority: priority.value, overrides: {solve: {seconds: solveSeconds.value}},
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
    signal follow(var link)
    signal inspect(string modelId, string runId, var point)
    spacing: Theme.space(3)

    property var originProblem: ({})
    function request(op: string, args: var) {
        if (op === "experiment_create") args = Object.assign({}, args, originProblem)
        error = ""
        pending = "trial:" + (++serial)
        app.workbench(pending, "workbench." + op, JSON.stringify(args))
    }
    function begin(id: string, seed: var) {
        reviewChoices = ({})
        leaveReport()
        searchRun = ""
        frontierOnly = false
        report = null
        card = null
        removing = false
        building = {}
        inputs = []
        datasets = seed?.datasets ?? []
        versions = (seed?.versions ?? []).map(pairKey).filter((key, i, all) => all.indexOf(key) === i)
        revisions = seed?.revisions ?? {}
        wantedJudge = seed?.judge ?? ""
        solveSeconds.value = seed?.seconds ?? 5
        repeatCount.value = seed?.repeats ?? 1
        name.text = seed?.name ?? ""
        if (id) { request("experiment", {experiment: id}); return }
        for (const list of ["datasets", "profiles"])
            app.workbench("experiment-list:" + list, "workbench.models", JSON.stringify({list}))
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
            if (tag.startsWith("experiment-list:")) {
                const listing = JSON.parse(text)
                if (!listing.ok) { pane.error = listing.error; return }
                pane.models = listing.models
                if (listing.list === "profiles") { pane.profiles = listing.records; return }
                pane.inputs = listing.records
                const known = pane.datasets.filter(id => listing.records.some(d => d.id === id))
                if (known.length < pane.datasets.length) {
                    pane.error = qsTr("%1 deleted inputs left out").arg(pane.datasets.length - known.length)
                    pane.datasets = known
                }
                return
            }
            if (pane.building[tag]) {
                const wanted = pane.building[tag]
                delete pane.building[tag]
                const built = JSON.parse(text)
                if (built.ok) pane.pickVersion({model: wanted.model, build: built.build, profile: wanted.profile})
                else pane.error = built.error
                return
            }
            if (pane.cardTag && tag === pane.cardTag) {
                pane.cardTag = ""
                const opened = JSON.parse(text)
                if (!opened.ok) { pane.error = opened.error; return }
                pane.card = opened.model
                // Which profile scores the plans decides who wins, so with
                // several it stays an explicit choice.
                judge.currentIndex = opened.model.profiles.length === 1 ? 0 : opened.model.profiles.findIndex(p => p.id === pane.wantedJudge)
                return
            }
            if (tag !== pane.pending) return
            pane.pending = ""
            const reply = JSON.parse(text)
            if (!reply.ok) {
                pane.error = reply.error
                if (reply.code === "stale_preview") { pane.preview = null; planTimer.restart() }
                return
            }
            if (reply.finding_id) {
                claim.clear()
                conditions.clear()
                pane.savedPath = ""
                pane.request("experiment", {experiment:pane.report.id, include_report:true})
                return
            }
            if (reply.path && reply.report_digest === pane.reportDigest) {
                pane.savedPath = reply.path
                return
            }
            if (reply.deleted) { pane.closed(); return }
            if (reply.experiment) {
                pane.report = reply.experiment
                pane.selectResult()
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
        CheckBox {
            text: qsTr("Observed frontier only")
            checked: pane.frontierOnly
            onToggled: pane.frontierOnly = checked
        }
        Item { Layout.fillWidth: true }
        StudioButton { visible: !!pane.focusCell && !pane.removing && !details.checked; text: qsTr("Open run"); onClicked: pane.inspect(pane.focusCell.version.model, pane.searchRun, null) }
        StudioButton { id: details; visible: !pane.removing; checkable: true; text: qsTr("Details") }
        StudioButton {
            visible: !pane.active && !pane.removing
            enabled: !pane.pending
            text: qsTr("Report")
            onClicked: pane.request("experiment", {experiment:pane.report.id, include_report:true})
        }
        StudioButton { visible: !!pane.report; enabled: !pane.pending; text: qsTr("Refresh"); onClicked: pane.request("experiment", {experiment:pane.report.id}) }
        StudioButton { visible: pane.active; enabled: !pane.pending; text: qsTr("Stop"); onClicked: pane.request("experiment_cancel", {experiment:pane.report.id}) }
        StudioButton { visible: !!pane.report && !pane.active; enabled: !pane.pending; text: pane.removing ? qsTr("Keep") : qsTr("Delete…"); onClicked: pane.removing = !pane.removing }
        StudioButton { visible: pane.removing; enabled: !pane.pending && matrixImpact.allowed; text: qsTr("Delete experiment and runs"); onClicked: pane.request("experiment_delete", {experiment:pane.report.id,confirmed:true,impact_token:matrixImpact.token}) }
    }
    RemovalImpact { id: matrixImpact; app: pane.app; kind: "experiment"; subject: pane.removing ? pane.report?.id ?? "" : ""
        // A finding is in this experiment's own report.
        onFollow: link => {
            if (link.kind === "run") pane.inspect(link.model, link.id, null)
            else if (link.kind === "experiment") { pane.removing = false; pane.request("experiment", {experiment: pane.report.id, include_report: true}) }
            else pane.follow(link)
        }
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
    RowLayout {
        visible: !pane.report
        Layout.fillWidth: true
        Layout.fillHeight: true
        spacing: Theme.space(5)
        ColumnLayout {
            Layout.fillHeight: true
            Layout.fillWidth: true
            spacing: Theme.space(4)
            TextField { id: name; Layout.fillWidth: true; placeholderText: qsTr("Experiment name"); Accessible.name: placeholderText }
            Caption { visible: pane.mixed; color: Theme.coral; text: qsTr("These inputs belong to different models") }
            ExperimentMatrix {
                objectName: "experimentGrid"
                Layout.fillWidth: true
                Layout.fillHeight: true
                report: null
                frontierOnly: false
                selectedRun: ""
                repeats: repeatCount.value
                seconds: solveSeconds.value
                versions: pane.pairs.map(v => {
                    const profile = pane.profiles.find(p => p.id === v.profile)
                    const used = pane.revisions[pane.pairKey(v)]
                    return Object.assign({}, v, {label: profile?.name ?? v.profile,
                        note: used && profile && used !== profile.revision ? qsTr("Ran with v%1, now v%2").arg(used).arg(profile.revision) : ""})
                })
                datasets: pane.datasets.map(id => Object.assign({}, pane.inputs.find(d => d.id === id), pane.card?.datasets.find(d => d.id === id)))
                    .filter(d => d.id).sort((a, b) => Number(!!a.held_out) - Number(!!b.held_out))
                onAddInput: at => pane.pick("input", at)
                onAddVersion: at => pane.pick("version", at)
                onDropDataset: key => pane.datasets = pane.toggle(pane.datasets,key)
                onDropVersion: index => pane.versions = pane.toggle(pane.versions,pane.versions[index])
            }
        }
        Rectangle {
            Layout.preferredWidth: Math.min(392, Math.max(318, pane.width * 0.27))
            Layout.fillHeight: true
            color: Theme.surface
            ColumnLayout {
                anchors.fill: parent
                anchors.margins: Theme.space(5)
                spacing: Theme.space(4)
                ScrollView {
                    id: limits
                    clip: true
                    Layout.fillWidth: true; Layout.fillHeight: true
                    contentWidth: availableWidth
                    ColumnLayout {
                        width: limits.availableWidth - 10
                        spacing: Theme.space(3)
                        Meta { text: qsTr("Scoring profile") }
                        ComboBox { id: judge; displayText: currentIndex < 0 ? qsTr("Choose a scoring profile") : currentText; model: pane.card?.profiles ?? []; textRole: "name"; Accessible.name: qsTr("Comparison profile"); Layout.fillWidth: true }
                        GridLayout {
                            Layout.fillWidth: true
                            columns: 2
                            rowSpacing: Theme.space(2)
                            Caption { Layout.fillWidth: true; text: qsTr("Repeats") }
                            SpinBox { Layout.preferredWidth: 140; id: repeatCount; from: 1; to: 20; value: 1; editable: true; Accessible.name: qsTr("Repeats") }
                            Caption { Layout.fillWidth: true; text: qsTr("Seconds per solve") }
                            SpinBox { Layout.preferredWidth: 140; id: solveSeconds; from: 1; to: 86400; value: 5; editable: true; Accessible.name: qsTr("Seconds per solve") }
                            Caption { Layout.fillWidth: true; text: qsTr("Priority") }
                            SpinBox { Layout.preferredWidth: 140; id: priority; from: 0; to: 10; value: 3; Accessible.name: qsTr("Priority") }
                            Caption { Layout.fillWidth: true; text: qsTr("Wall seconds") }
                            SpinBox { Layout.preferredWidth: 140; id: wall; from: 1; to: 2147483647; value: 3600; editable: true; Accessible.name: qsTr("Wall seconds") }
                            Caption { Layout.fillWidth: true; text: qsTr("CPU seconds") }
                            SpinBox { Layout.preferredWidth: 140; id: cpu; from: 1; to: 2147483647; value: 3600; editable: true; Accessible.name: qsTr("CPU seconds") }
                            Caption { Layout.fillWidth: true; text: qsTr("MiB per run") }
                            SpinBox { Layout.preferredWidth: 140; id: memory; from: 32; to: 1048576; value: 4096; editable: true; Accessible.name: qsTr("Memory per run in MiB") }
                            Caption { Layout.fillWidth: true; text: qsTr("Disk MiB") }
                            SpinBox { Layout.preferredWidth: 140; id: disk; from: 1; to: 1048576; value: 1024; editable: true; Accessible.name: qsTr("Disk in MiB") }
                        }
                        Rule {}
                        Meter {
                            Layout.fillWidth: true; label: qsTr("CPU"); unit: "s"
                            limit: cpu.value; used: pane.preview?.cpu_s ?? 0
                            segments: Math.max(1, Math.min(40,pane.total))
                            detail: pane.total === 1 ? qsTr("1 solve × %1 s").arg(solveSeconds.value)
                                                    : qsTr("%1 solves × %2 s").arg(pane.total).arg(solveSeconds.value)
                        }
                        Meter {
                            Layout.fillWidth: true; label: qsTr("Wall"); unit: "s"
                            limit: wall.value; used: pane.preview?.estimated_wall_s ?? 0
                            segments: Math.max(1, Math.min(40, Math.ceil(used / solveSeconds.value)))
                            detail: pane.preview && !pane.preview.fits ? qsTr("Partial results only") : ""
                        }
                        Repeater {
                            model: pane.checks
                            delegate: ColumnLayout {
                                id: checkRow
                                required property var modelData
                                Layout.fillWidth: true
                                Caption {
                                    Layout.fillWidth: true
                                    wrapMode: Text.WrapAnywhere
                                    elide: Text.ElideNone
                                    text: pane.card?.datasets.find(d => d.id === checkRow.modelData.dataset)?.name ?? checkRow.modelData.dataset
                                }
                                Repeater {
                                    model: checkRow.modelData.checks
                                    delegate: RadioButton {
                                        id: option
                                        required property var modelData
                                        readonly property var review: modelData.association
                                        Layout.fillWidth: true
                                        checked: checkRow.modelData.association?.artifact === review.artifact
                                        text: [review.file, option.modelData.check_owner_name ?? qsTr("Unfiled check"), qsTr("Mapping %1 · review %2").arg(review.mapping.slice(0, 12)).arg(review.artifact.slice(0, 12))].join("\n")
                                        contentItem: Text {
                                            leftPadding: option.indicator.width + option.spacing
                                            text: option.text
                                            color: Theme.text
                                            wrapMode: Text.WrapAnywhere
                                        }
                                        onClicked: {
                                            const next = Object.assign({}, pane.reviewChoices)
                                            next[checkRow.modelData.dataset] = review.artifact
                                            pane.reviewChoices = next
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                Caption {
                    Layout.fillWidth: true
                    visible: !!pane.preview?.correctness_warning
                    color: Theme.amber
                    text: pane.checkWarning(pane.preview?.correctness_warning ?? "")
                }
                CheckBox {
                    id: acceptChecks
                    visible: pane.checks.length > 0
                    enabled: pane.checksReady
                    text: pane.checksReady ? qsTr("Use these formulation checks") : qsTr("Choose a check for each input")
                }
                StudioButton {
                    Layout.fillWidth: true
                    kind: "primary"
                    text: pane.total > 200 ? qsTr("Limit: 200 solves") : pane.total === 1 ? qsTr("Queue 1 run") : qsTr("Queue %1 runs").arg(pane.total)
                    enabled: !pane.pending && !!pane.preview && !!pane.proposal && pane.checksReady && (!pane.checks.length || acceptChecks.checked)
                    onClicked: pane.request("experiment_create", Object.assign(JSON.parse(pane.proposal), {name: name.text, preview_token: pane.preview.preview_token, accept_checks: acceptChecks.checked}))
                }
            }
        }
    }
    Caption {
        Layout.fillWidth: true
        visible: pane.report?.status === "missing_evidence"
        wrapMode: Text.WrapAnywhere
        elide: Text.ElideNone
        color: Theme.amber
        text: qsTr("Missing run evidence · No ranking · %1").arg((pane.report?.evidence_gaps ?? []).filter((g, index, all) =>
            g.run || g.unexpected || !all.some(m => m.run && m.dataset === g.dataset && m.column === g.column)).map(g => {
            const name = pane.report.dataset_names[g.dataset] ?? g.dataset
            if (g.unexpected) return qsTr("%1 · unexpected run %2").arg(name).arg(g.unexpected)
            if (g.run) return qsTr("%1 · version %2, repeat %3 · %4").arg(name).arg(g.column + 1).arg(g.repeat).arg(g.run)
            return qsTr("%1 (%2/%3)").arg(name).arg(g.found).arg(g.expected)
        }).join(", "))
    }
    Caption {
        visible: !!pane.report?.correctness_warning && !pane.reviewing
        color: Theme.amber
        text: pane.checkWarning(pane.report?.correctness_warning ?? "")
    }
    RowLayout {
        Layout.fillWidth: true
        visible: !!pane.budget && !pane.reviewing && (pane.active || details.checked || pane.report?.status === "budget_spent")
        spacing: Theme.space(6)
        Meter {
            Layout.fillWidth: true; Layout.preferredWidth: 1
            label: qsTr("Checked")
            used: pane.allCells.reduce((sum,c) => sum + c.finished,0)
            limit: pane.allCells.reduce((sum,c) => sum + c.runs,0)
            segments: Math.min(40,limit)
            detail: !pane.report ? "" : Object.entries(pane.report.statuses).map(pair => pair[1] + " " + pair[0]).join("  ·  ")
        }
        Meter {
            Layout.fillWidth: true; Layout.preferredWidth: 1
            label: pane.report?.status === "budget_spent" ? qsTr("Budget spent") : qsTr("CPU budget")
            used: (pane.budget?.spent_cpu_s ?? 0) + (pane.budget?.reserved_cpu_s ?? 0)
            limit: pane.budget?.budget_cpu_s ?? 0
            unit: qsTr("s")
            detail: !pane.budget ? "" : qsTr("%1 s spent · %2 s reserved · %3 s left").arg(pane.budget.spent_cpu_s).arg(pane.budget.reserved_cpu_s).arg(pane.budget.left_cpu_s)
        }
        Meter {
            Layout.fillWidth: true; Layout.preferredWidth: 1
            label: qsTr("Disk"); unit: "MiB"
            used: Math.round((pane.budget?.disk_used_bytes ?? 0) / 1048576 * 100) / 100
            limit: pane.budget?.disk_mb ?? 0
            detail: qsTr("%1 MiB per run · %2 s deadline").arg(pane.budget?.memory_mb_per_run ?? "—").arg(pane.budget?.budget_wall_s ?? "—")
        }
    }
    Caption {
        visible: !!pane.report?.judge_errors?.length && !sourceMode.checked
        Layout.fillWidth: true
        color: Theme.coral
        text: pane.report?.judge_errors?.[0]?.error?.error ?? ""
        Accessible.role: Accessible.AlertMessage
        Accessible.name: text
    }
    ExperimentMatrix {
        Layout.fillWidth: true
        Layout.preferredHeight: Math.min(contentHeight, pane.height * (details.checked ? 0.39 : 0.56))
        visible: !!pane.report && (!pane.reviewing || !sourceMode.checked)
        report: pane.report
        versions: (pane.report?.versions ?? []).map(v => Object.assign({},v,{label:pane.report.profile_names[v.profile] ?? v.profile}))
        datasets: (pane.report?.datasets ?? []).concat(pane.report?.held_out_datasets ?? []).map(id => ({
            id: id, name: pane.report.dataset_names[id] ?? id, held_out: pane.report.held_out_datasets.includes(id),
            held_out_runs: pane.report.held_out_runs?.[id]
        }))
        repeats: pane.report?.repeats ?? 1
        seconds: 0
        frontierOnly: pane.frontierOnly
        selectedRun: pane.searchRun
        onSelectRun: key => pane.searchRun = key
        onInspect: (model,run) => pane.inspect(model,run,null)
    }
    RowLayout {
        visible: pane.reviewing && !sourceMode.checked
        enabled: !pane.pending
        Layout.fillWidth: true
        TextField {
            id: claim
            Layout.fillWidth: true
            placeholderText: qsTr("Finding")
            Accessible.name: placeholderText
        }
        TextField {
            id: conditions
            Layout.fillWidth: true
            placeholderText: qsTr("Conditions")
            Accessible.name: placeholderText
        }
        StudioButton {
            text: qsTr("Save with %1 runs").arg(pane.allCells.reduce((count, c) => count + c.samples.length, 0))
            enabled: !!pane.report?.done && !!claim.text.trim() && !!conditions.text.trim()
                && pane.allCells.some(c => !!c.best)
            onClicked: pane.request("experiment_save_finding", {
                experiment:pane.report.id, report_digest:pane.reportDigest,
                claim:claim.text.trim(), conditions:conditions.text.trim()
            })
        }
    }
    ListView {
        id: findings
        visible: count > 0 && pane.reviewing && !sourceMode.checked
        Layout.fillWidth: true
        Layout.preferredHeight: Math.min(contentHeight, pane.height * 0.18)
        model: pane.reviewing ? pane.report?.findings ?? [] : []
        clip: true
        ScrollBar.vertical: ScrollBar {}
        delegate: RowLayout {
            id: finding
            required property var modelData
            width: findings.width - Theme.space(5)
            spacing: Theme.space(3)
            Meta { text: "#" + finding.modelData.id; color: Theme.mint }
            Caption {
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                wrapMode: Text.Wrap
                color: Theme.text
                text: finding.modelData.claim
            }
            Caption {
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                wrapMode: Text.Wrap
                text: finding.modelData.conditions
            }
        }
    }
    ScrollView {
        visible: pane.reviewing && sourceMode.checked
        Layout.fillWidth: true
        Layout.fillHeight: true
        clip: true
        TextArea {
            id: reportText
            Accessible.name: qsTr("Markdown source")
            readOnly: true
            selectByMouse: true
            textFormat: TextEdit.PlainText
            wrapMode: TextEdit.Wrap
            font.family: pane.app.monoFamily
            font.pixelSize: Theme.sizeUi
            padding: Theme.space(3)
            color: Theme.text
            background: Rectangle { color: Theme.surface }
            text: sourceMode.checked ? pane.markdown : ""
        }
    }
    VersionTraces {
        objectName: "versionTraces"
        visible: !!pane.focusCell && !sourceMode.checked && !details.checked
        Layout.fillWidth: true
        Layout.fillHeight: true
        app: pane.app
        report: pane.report
        selectedRun: pane.searchRun
        onSelectRun: run => pane.searchRun = run
        onInspect: (model, run, point) => pane.inspect(model, run, point)
    }
    ListView {
        id: results
        visible: !!pane.report && !sourceMode.checked && (details.checked || !pane.focusCell)
        Layout.fillWidth: true
        Layout.fillHeight: true
        model: pane.focusCell ? [pane.focusCell] : []
        clip: true
        spacing: Theme.space(3)
        ScrollBar.vertical: ScrollBar {}
        header: Meta {
            width: results.width
            visible: !pane.focusCell || (!!pane.report?.final_run_at
                && !!pane.report?.held_out_datasets?.includes(pane.focusCell.dataset_id))
            height: visible ? 24 : 0
            color: Theme.muted
            text: !pane.focusCell ? (pane.report?.status === "missing_evidence" ? qsTr("The original run is unavailable. Its score cannot be recovered from the selection.") : qsTr("No matching run")) : qsTr("Held out · %1 · Unranked").arg(new Date(Number(pane.report?.final_run_at ?? 0)*1000).toLocaleString(Qt.locale(), Locale.ShortFormat))
        }
        delegate: ColumnLayout {
            id: cell
            required property var modelData
            width: results.width - Theme.space(5)
            readonly property var metrics: (pane.report?.held_out_datasets?.includes(modelData.dataset_id)
                ? pane.report?.final?.kpis ?? [] : pane.report?.kpis ?? []).filter(k => modelData.kpis[k.id] !== undefined)
            Rule {}
            RowLayout {
                Caption { Layout.fillWidth: true; wrapMode: Text.Wrap; text: (pane.report?.held_out_datasets?.includes(cell.modelData.dataset_id) ? qsTr("Held out · ") : "") + (pane.report?.dataset_names[ cell.modelData.dataset_id ] ?? cell.modelData.dataset_id) + "  ·  " + pane.versionLabel(cell.modelData.version,pane.report?.profile_names[cell.modelData.profile_id] ?? cell.modelData.profile_id) }
                Meta { visible: !pane.frontierOnly; text: qsTr("%1/%2 evaluated · Mean %3").arg(cell.modelData.finished).arg(cell.modelData.runs).arg(pane.measure(cell.modelData.mean_elapsed_ms, " ms")) }
                StudioButton {
                    id: toggleMetrics
                    visible: !pane.frontierOnly && cell.metrics.length > 0
                    checkable: true
                    text: checked ? qsTr("Hide averages") : qsTr("Show averages")
                }
                StudioButton { visible: !pane.frontierOnly; text: qsTr("Open best"); enabled: !!cell.modelData.best; onClicked: pane.inspect(cell.modelData.version.model,cell.modelData.best.run_id, null) }
            }
            GridLayout {
                Layout.fillWidth: true
                id: summaryGrid
                columns: cell.width >= 920 ? 4 : cell.width >= 460 ? 2 : 1
                uniformCellWidths: true
                columnSpacing: Theme.space(3)
                visible: !pane.frontierOnly
                Repeater {
                    readonly property var pairs: cell.modelData.paired
                    model: [
                        [qsTr("Best"), cell.modelData.best?.score],
                        [qsTr("Median"), cell.modelData.median],
                        [qsTr("Worst"), cell.modelData.worst],
                        cell.modelData.formulation_file
                            ? [qsTr("Formulation"), cell.modelData.formulation_file + (cell.modelData.best?.sense ? " · " + cell.modelData.best.sense : "")]
                            : [qsTr("Judge"), pane.report?.judge_name ?? pane.report?.judge]
                    ].concat(pairs ? [
                        [qsTr("Matched vs first"), pairs.matched + "/" + pairs.planned],
                        [qsTr("Δ minimum"), pairs.minimum, true],
                        [qsTr("Δ middle"), pairs.matched && pairs.lower_middle !== pairs.upper_middle
                            ? qsTr("%1 to %2").arg(pairs.lower_middle).arg(pairs.upper_middle) : pairs.lower_middle, true],
                        [qsTr("Δ maximum"), pairs.maximum, true]
                    ] : [])
                    delegate: ColumnLayout {
                        id: stat
                        required property var modelData
                        Layout.fillWidth: true
                        Layout.preferredWidth: (cell.width + summaryGrid.columnSpacing) / summaryGrid.columns - summaryGrid.columnSpacing
                        spacing: Theme.space(1)
                        Meta { text: stat.modelData[0] }
                        ScoreReadout { Layout.fillWidth: true; difference: stat.modelData[2] === true; value: String(stat.modelData[1] ?? "—") }
                    }
                }
            }
            GridLayout {
                Layout.fillWidth: true
                visible: toggleMetrics.visible && toggleMetrics.checked
                columns: Math.max(1, Math.floor(cell.width / 212))
                Repeater {
                    model: cell.metrics
                    delegate: Rectangle {
                        id: metric
                        required property var modelData
                        Layout.fillWidth: true
                        Layout.preferredWidth: 200
                        implicitHeight: metricBody.implicitHeight + 20
                        color: Theme.canvas
                        ColumnLayout {
                            id: metricBody
                            x: 10; y: 10; width: parent.width - 20
                            Meta { Layout.fillWidth: true; text: metric.modelData.label; wrapMode: Text.Wrap }
                            Caption { Layout.fillWidth: true; color: Theme.mint; font.family: pane.app.monoFamily; text: cell.modelData.kpis[metric.modelData.id] + " " + metric.modelData.unit }
                        }
                    }
                }
            }
            Repeater {
                model: cell.modelData.samples.filter(s => s.run_id === pane.searchRun)
                delegate: ColumnLayout {
                    id: sample
                    required property var modelData
                    readonly property var record: modelData
                    visible: !pane.frontierOnly || record.frontier === true
                    Layout.fillWidth: true
                    readonly property var stats: record.search
                    readonly property bool expanded: pane.searchRun === record.run_id
                    spacing: Theme.space(2)
                    RowLayout {
                        Layout.fillWidth: true
                        Caption {
                            text: cell.modelData.runs > 1 && sample.record.repeat
                                ? qsTr("Repeat %1 of %2").arg(sample.record.repeat).arg(cell.modelData.runs)
                                : qsTr("Selected run")
                        }
                        ScoreReadout {
                            value: sample.record.score ?? qsTr("No comparison score")
                        }
                        Meta {
                            color: sample.record.feasible === false ? Theme.coral : sample.record.feasible === true ? Theme.mint : Theme.muted
                            text: sample.record.formulation_check ? qsTr("Original: %1 · Domain: %2").arg(sample.record.formulation_check.original_feasibility).arg(sample.record.formulation_check.domain_feasibility)
                                : sample.record.status !== "completed" ? sample.record.status
                                : sample.record.feasible === false ? qsTr("Infeasible") : sample.record.feasible === true ? qsTr("Feasible") : qsTr("Unknown")
                        }
                        Meta { visible: sample.record.frontier === true; color: Theme.mint; text: qsTr("Observed frontier") }
                        Item { Layout.fillWidth: true }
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
                            text: qsTr("Next repeat")
                            visible: cell.modelData.samples.length > 1 && !pane.frontierOnly
                            Accessible.name: text + " · " + sample.record.run_id
                            onClicked: {
                                const runs = cell.modelData.samples
                                const current = runs.findIndex(s => s.run_id === pane.searchRun)
                                pane.searchRun = runs[(current + 1) % runs.length].run_id
                            }
                        }
                        StudioButton {
                            text: qsTr("Open run")
                            Accessible.name: text + " · " + sample.record.run_id
                            onClicked: pane.inspect(cell.modelData.version.model, sample.record.run_id, null)
                        }
                    }
                    GridLayout {
                        Layout.fillWidth: true
                        columns: sample.width >= 850 ? 6 : sample.width >= 450 ? 3 : 2
                        uniformCellWidths: true
                        columnSpacing: Theme.space(3)
                        Repeater {
                            model: [
                                [qsTr("Unassigned"), sample.record.unassigned, ""],
                                [qsTr("First feasible"), sample.stats?.first_feasible_ms, " ms"],
                                [qsTr("Checked plan"), sample.record.checked_plan_ms, " ms"],
                                [qsTr("Elapsed"), sample.record.elapsed_ms, " ms"],
                                [qsTr("Moves/s"), sample.stats?.moves_per_second, ""],
                                [qsTr("Improvements/s"), sample.stats?.improvements_per_second, ""]
                            ]
                            delegate: ColumnLayout {
                                id: reading
                                required property var modelData
                                Layout.fillWidth: true
                                spacing: Theme.space(1)
                                Meta { Layout.fillWidth: true; text: reading.modelData[0] }
                                Caption {
                                    Layout.fillWidth: true
                                    text: pane.measure(reading.modelData[1], reading.modelData[2])
                                    font.family: pane.app.monoFamily
                                    color: typeof reading.modelData[1] === "number" ? Theme.text : Theme.faint
                                }
                            }
                        }
                    }
                    Caption {
                        visible: sample.expanded && (!!pane.traceError || !pane.traceRun?.points?.length)
                        Layout.fillWidth: true
                        wrapMode: Text.Wrap
                        text: pane.traceError || (pane.traceTag ? qsTr("Loading…") : qsTr("Score history not measured"))
                        Accessible.role: Accessible.StaticText
                        Accessible.name: text
                    }
                    SearchTrace {
                        Layout.fillWidth: true
                        Layout.preferredHeight: Math.max(160, implicitHeight)
                        visible: points.length > 0
                        points: sample.expanded ? (pane.traceRun?.points ?? []) : []
                        firstFeasibleMs: sample.stats?.first_feasible_ms ?? -1
                        elapsedMs: sample.record.elapsed_ms ?? 0
                        monoFamily: pane.app.monoFamily
                        interactive: sample.expanded
                        onInspect: point => pane.inspect(cell.modelData.version.model, sample.record.run_id, point)
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Theme.space(6)
                        ColumnLayout {
                            Layout.alignment: Qt.AlignTop
                            Layout.fillWidth: true
                            Layout.preferredWidth: 1
                            Meta { text: qsTr("Phase time") }
                            Meta { visible: !sample.stats?.phases?.length; text: qsTr("Not measured") }
                            Repeater {
                                model: sample.stats?.phases ?? []
                                delegate: ColumnLayout {
                                    id: phase
                                    required property var modelData
                                    required property int index
                                    Layout.fillWidth: true
                                    RowLayout {
                                        Caption { Layout.fillWidth: true; text: phase.modelData.phase }
                                        Meta { text: pane.measure(phase.modelData.elapsed_ms," ms"); font.family: pane.app.monoFamily }
                                    }
                                    Rectangle {
                                        Layout.fillWidth: true; implicitHeight: 8; color: Theme.separator
                                        Rectangle {
                                            color: Theme.seriesColor(phase.index)
                                            height: parent.height
                                            width: parent.width * Math.min(1, (phase.modelData.elapsed_ms ?? 0) / Math.max(1, sample.record.elapsed_ms ?? 1))
                                        }
                                    }
                                }
                            }
                        }
                        ColumnLayout {
                            Layout.alignment: Qt.AlignTop
                            Layout.fillWidth: true
                            Layout.preferredWidth: 2
                            RowLayout {
                                Meta { text: qsTr("Moves"); Layout.fillWidth: true }
                                Meta { color: Theme.mint; text: qsTr("Accepted"); Layout.preferredWidth: 80; horizontalAlignment: Text.AlignRight; visible: !!sample.stats?.selectors?.length }
                                Meta { color: Theme.coral; text: qsTr("Rejected"); Layout.preferredWidth: 80; horizontalAlignment: Text.AlignRight; visible: !!sample.stats?.selectors?.length }
                                Meta { text: qsTr("Not doable"); Layout.preferredWidth: 80; horizontalAlignment: Text.AlignRight; visible: !!sample.stats?.selectors?.length }
                                Meta { text: qsTr("Ignored"); Layout.preferredWidth: 80; horizontalAlignment: Text.AlignRight; visible: !!sample.stats?.selectors?.length }
                            }
                            Meta { visible: !sample.stats?.selectors?.length; text: qsTr("Not measured") }
                            Repeater {
                                model: sample.stats?.selectors ?? []
                                delegate: RowLayout {
                                    id: selector
                                    required property var modelData
                                    Layout.fillWidth: true
                                    Caption {
                                        Layout.fillWidth: true; Layout.preferredWidth: 2
                                        text: selector.modelData.label
                                        ToolTip.visible: tip.hovered
                                        ToolTip.text: text
                                        HoverHandler { id: tip }
                                    }
                                    Rectangle {
                                        Layout.fillWidth: true; Layout.preferredWidth: 1; implicitHeight: 10
                                        color: Theme.separator
                                        id: moveTrack
                                        readonly property real total: (selector.modelData.accepted ?? 0) + (selector.modelData.rejected ?? 0)
                                        Rectangle {
                                            visible: moveTrack.total > 0 && selector.modelData.accepted != null && selector.modelData.rejected != null
                                            anchors.fill: parent; color: Theme.coral
                                            Rectangle {
                                                color: Theme.mint; height: parent.height
                                                width: parent.width * (selector.modelData.accepted ?? 0) / Math.max(1,moveTrack.total)
                                            }
                                        }
                                    }
                                    Repeater {
                                        model: ["accepted","rejected","not_doable","ignored"]
                                        delegate: Meta {
                                            required property string modelData
                                            Layout.preferredWidth: 80; horizontalAlignment: Text.AlignRight
                                            font.family: pane.app.monoFamily
                                            text: pane.measure(selector.modelData[modelData], "")
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
