pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

WorkPage {
    id: editor
    required property AppController app
    property string pending
    property int serial
    property string notice
    property string artifact
    property var coverage: null
    property var holdoutBudget: null
    property var evaluation: null
    property var selection: null
    property var returnedCoverage: null
    property var report: null
    property bool exposed: false
    onArtifactChanged: { evaluation = null; returnedCoverage = null; selection = null; report = null; exposed = false; holdoutBudget = null }
    onRunningTrialChanged: if (runningTrial) report = null
    property var execution: null
    property string refreshTag
    readonly property bool runningTrial: execution?.state === "running"
    property var preview: null
    property var files: []
    property string revision
    readonly property bool busy: pending.length > 0
    origin: qsTr("Experiments")
    destinationName: editor.app.projectName
    guarded: editor.busy
    showInspectorToggle: true
    StudyEvidence {
        id: evidence
        deck: editor.nested
        report: editor.report
        busy: editor.busy
        notice: editor.notice
        onRequest: (op, args) => editor.send(op, args)
    }
    onOpened: hypothesis.forceActiveFocus()
    function begin() {
        revision = app.projectRevision
        refreshTag = ""
        coverage = null
        execution = null
        artifact = ""
        files = []
        preview = null
        hypothesis.clear()
        report = null
        setup = ({})
        open()
        send("sources", {})
    }
    function send(operation: string, args: var) {
        refreshTag = ""
        notice = ""
        pending = "study:" + (++serial) + ":" + operation
        app.workbench(pending, "study." + operation, JSON.stringify(args))
    }
    function refresh() {
        if (!visible || !artifact || busy || refreshTag) return
        refreshTag = "study:" + (++serial) + ":progress"
        app.workbench(refreshTag, "study.sources", "{}")
    }
    Timer {
        running: editor.activePage && !!editor.artifact
        interval: editor.runningTrial ? 350 : 4000
        repeat: true
        onTriggered: editor.refresh()
    }
    property var setup: ({})
    function loadSetup(source: var) {
        const configs = files.filter(f => f.endsWith(".study.toml"))
        const names = configs.map(f => f.slice(0, -".study.toml".length))
        const data = Object.assign({family: "routing", baseline: names[0] ?? "", competitor: "",
            variants: names.slice(1, 2), judge: "judge", training: files.filter(f => f.endsWith(".study.vrp")),
            protected: [], files: configs.slice(0, 2), seeds: [17],
            budget: {trial_ms: 1000, watchdog_ms: 2000, wall_ms: 600000, cpu_ms: 600000, threads: 1, memory_mib: 2048, disk_mib: 512}}, source ?? {})
        setup = data
        hypothesis.text = data.hypothesis ?? ""
        seedList.text = data.seeds.join(", ")
        reserved.text = (data.holdout ?? []).join(", ")
    }
    function change(fields: var) {
        setup = Object.assign({}, setup, fields)
        invalidate()
    }
    function review(freeze: bool) {
        const seeds = seedList.text.trim().split(/[,\s]+/)
        if (seeds.some(s => !/^\d+$/.test(s))) {
            notice = qsTr("Enter seed numbers separated by commas.")
            return
        }
        if (!setup.baseline || !setup.variants?.length || !setup.training?.length) {
            notice = qsTr("Choose a baseline, a variant and at least one training case.")
            return
        }
        if (!Number.isInteger(setup.budget.trial_ms / 1000) || setup.budget.trial_ms <= 0) {
            notice = qsTr("Use whole seconds per trial.")
            return
        }
        const draft = Object.assign({}, setup, {seeds: seeds.map(s => Number(s)), hypothesis: hypothesis.text,
            holdout: reserved.text.trim() ? reserved.text.trim().split(/[,\s]+/) : []})
        send(freeze ? "freeze" : "preview", {contract: draft, review: preview?.review ?? ""})
    }
    function invalidate() {
        report = null
        preview = null
        notice = ""
    }
    readonly property var roles: ["training", "protected", "files"]
    function choices(file: string): var {
        return file.endsWith(".study.toml") ? [qsTr("Excluded"), qsTr("Baseline"), qsTr("Variant"), qsTr("Allowed file")]
             : [qsTr("Excluded"), qsTr("Training"), qsTr("Protected"), qsTr("Allowed file")]
    }
    function roleIndex(file: string): int {
        if (file.endsWith(".study.toml")) {
            const name = file.slice(0, -".study.toml".length)
            if (setup.baseline === name) return 1
            if (setup.variants?.includes(name)) return 2
        }
        return roles.findIndex(r => setup[r]?.includes(file)) + 1
    }
    function assignSource(file: string, index: int) {
        if (busy || preview || artifact) return
        const update = {}
        for (const role of roles) update[role] = setup[role].filter(f => f !== file)
        if (file.endsWith(".study.toml")) {
            const name = file.slice(0, -".study.toml".length)
            update.variants = setup.variants.filter(v => v !== name)
            if (setup.baseline === name) update.baseline = ""
            if (index === 1) {
                if (setup.baseline && setup.baseline !== name) update.variants.push(setup.baseline)
                update.baseline = name
            } else if (index === 2) update.variants.push(name)
            if (index) update.files.push(file)
            update.versions = {}
        } else if (index) update[roles[index - 1]].push(file)
        change(update)
    }
    onAppChanged: if (activePage) close()
    Connections {
        target: editor.app
        function onProjectRevisionChanged() {
            if (editor.activePage && editor.revision !== editor.app.projectRevision) editor.close()
        }
        function onWorkbenchReply(tag: string, text: string) {
            if (editor.activePage && editor.refreshTag && tag === editor.refreshTag) {
                editor.refreshTag = ""
                const update = JSON.parse(text)
                if (!update.ok || update.frozen?.review !== editor.artifact) {
                    editor.report = null
                    editor.notice = update.error || qsTr("Frozen study changed. Reopen this investigation.")
                    editor.coverage = null
                    editor.execution = null
                    return
                }
                if (editor.report && (editor.report.attempted !== update.frozen.coverage?.attempted || editor.coverage?.valid !== update.frozen.coverage?.valid)) editor.report = null
                editor.exposed = update.frozen.holdout_exposed === true
                editor.selection = update.frozen.selection ?? null
                editor.evaluation = update.frozen.reserved ?? null
                editor.returnedCoverage = update.frozen.holdout_result?.report?.coverage ?? null
                editor.holdoutBudget = update.frozen.holdout_budget ?? null
                editor.coverage = update.frozen.coverage ?? null
                editor.execution = update.frozen.execution ?? null
                return
            }
            if (!editor.activePage || tag !== editor.pending) return
            editor.pending = ""
            const reply = JSON.parse(text)
            if (!reply.ok) {
                if (!editor.artifact) editor.preview = null
                editor.notice = reply.error
            } else if (tag.endsWith(":sources")) {
                editor.files = reply.files.filter(name => name !== "experiment.study.json")
                editor.loadSetup(reply.editable ?? reply.draft)
                editor.preview = reply.frozen
                editor.artifact = reply.frozen?.review ?? ""
                editor.exposed = reply.frozen?.holdout_exposed === true
                editor.selection = reply.frozen?.selection ?? null
                editor.evaluation = reply.frozen?.reserved ?? null
                editor.returnedCoverage = reply.frozen?.holdout_result?.report?.coverage ?? null
                editor.holdoutBudget = reply.frozen?.holdout_budget ?? null
                editor.coverage = reply.frozen?.coverage ?? null
                editor.execution = reply.frozen?.execution ?? null
                hypothesis.forceActiveFocus()
            } else if (tag.endsWith(":export")) {
                evidence.savedPath = reply.path
            } else if (tag.endsWith(":plan")) {
                evidence.plan = reply
            } else if (tag.endsWith(":findings")) {
                evidence.history = reply.findings
            } else if (tag.endsWith(":save_finding")) {
                evidence.begin()
            } else if (tag.endsWith(":compare")) {
                editor.exposed = reply.holdout_exposed === true
                editor.report = reply
            } else if (reply.state === "candidate_frozen") {
                editor.selection = reply
                editor.refresh()
            } else if (reply.state === "frozen") {
                editor.artifact = reply.artifact
                editor.refresh()
            } else if (tag.endsWith(":evaluate") || tag.endsWith(":trial") || tag.endsWith(":run") || tag.endsWith(":cancel")) {
                editor.execution = {state: "running", ordinal: reply.ordinal, batch: tag.endsWith(":run") || (tag.endsWith(":cancel") && editor.execution?.batch)}
                editor.refresh()
            } else editor.preview = reply
        }
    }
    body: ColumnLayout {
        spacing: Theme.space(3)
        RowLayout {
            Heading { Layout.fillWidth: true; Layout.minimumWidth: 0; elide: Text.ElideRight; text: editor.artifact ? qsTr("Trials") : editor.preview ? qsTr("Review matrix") : qsTr("Plan investigation") }
            StudioButton { text: qsTr("Edit inputs"); visible: !!editor.preview && !editor.artifact; enabled: !editor.busy; onClicked: editor.invalidate() }
            StudioButton { text: qsTr("Preview matrix"); kind: "primary"; visible: !editor.artifact && !editor.preview; enabled: !editor.busy; onClicked: editor.review(false) }
            StudioButton { text: qsTr("Freeze plan"); kind: "primary"; visible: !editor.artifact && !!editor.preview; enabled: !editor.busy && !!editor.preview; onClicked: editor.review(true) }
            StudioButton {
                id: singleTrial
                visible: !!editor.coverage && !editor.runningTrial
                text: qsTr("Run next trial")
                enabled: !editor.busy && !!editor.coverage && !editor.coverage.closed && editor.coverage.remaining_open > 0
                onClicked: editor.send("trial", {review: editor.artifact, ordinal: editor.coverage.attempted + 1})
            }
            StudioButton {
                visible: singleTrial.visible
                enabled: singleTrial.enabled
                kind: "primary"
                text: qsTr("Run open trials")
                onClicked: editor.send("run", {review: editor.artifact, ordinal: editor.coverage.attempted + 1})
            }
            StudioButton {
                visible: editor.runningTrial
                text: qsTr("Cancel study")
                enabled: !editor.busy
                onClicked: editor.send("cancel", {review: editor.artifact, ordinal: editor.execution.ordinal})
            }
            StudioButton {
                text: qsTr("Edit a copy"); visible: !!editor.artifact; enabled: !editor.busy && !editor.runningTrial
                onClicked: {
                    editor.refreshTag = ""
                    editor.artifact = ""
                    editor.coverage = null
                    editor.execution = null
                    editor.invalidate()
                    hypothesis.forceActiveFocus()
                }
            }
        }
        TextField {
            id: hypothesis
            Layout.fillWidth: true
            Accessible.name: qsTr("Hypothesis")
            placeholderText: qsTr("Optional hypothesis · What should improve?")
            readOnly: editor.busy || !!editor.artifact
            onTextChanged: editor.invalidate()
        }
        Caption {
            visible: !!editor.notice || !!editor.artifact
            Accessible.role: Accessible.StaticText
            Accessible.name: text
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            wrapMode: Text.WrapAnywhere
            color: editor.notice || editor.execution?.error ? Theme.coral : Theme.mint
            text: editor.notice || editor.execution?.error || qsTr("Frozen · %1").arg(editor.artifact)
        }
        Caption {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            visible: !!editor.coverage
            Accessible.role: Accessible.StaticText
            Accessible.name: text
            wrapMode: Text.Wrap
            text: {
                const c = editor.coverage
                if (!c) return ""
                const active = editor.execution?.reserved ? qsTr("Evaluating reserved cases") : editor.execution?.batch ? qsTr("Running open trials") : qsTr("Running trial %1").arg(editor.execution?.ordinal ?? "")
                const reason = c.pending_stage ? qsTr("Preparation CPU unknown")
                    : c.pending_check ? qsTr("Judge usage pending")
                    : c.failed_check ? qsTr("Judge stopped without a verdict")
                    : c.exhausted === "cpu" ? qsTr("Insufficient CPU for another trial")
                    : c.exhausted === "wall" ? qsTr("Insufficient time for another trial")
                    : c.exhausted === "output" ? qsTr("Output limit reached") : qsTr("Closed")
                const state = editor.runningTrial ? active : c.closed ? reason : c.remaining_open ? qsTr("Idle") : qsTr("Open trials complete")
                if (!c.sealed) return qsTr("%1 · %2 attempted · %3 valid · %4 remaining · Worker CPU: %5 s").arg(state).arg(c.attempted).arg(c.valid).arg(c.remaining_open).arg((c.measured_cpu_us / 1000000).toFixed(3))
                return qsTr("%1 · %2 attempted · %3 valid · %4 remaining · %5 holdout trials · Worker CPU: %6 s").arg(state).arg(c.attempted).arg(c.valid).arg(c.remaining_open).arg(c.sealed).arg((c.measured_cpu_us / 1000000).toFixed(3))
                    + (c.judge_cpu_us ? qsTr(" · Judge CPU: %1 s").arg((c.judge_cpu_us / 1000000).toFixed(3)) : "")
                    + (c.staging_cpu_us ? qsTr(" · Preparation CPU: %1 s").arg((c.staging_cpu_us / 1000000).toFixed(3)) : "")
                    + (c.missing_cpu ? qsTr(" · %1 awaiting CPU accounting").arg(c.missing_cpu) : "")
            }
        }
        InspectorSplit {
            minimumSide: 480
            minimumCanvas: 470
            primary: ColumnLayout {
                Heading { text: qsTr("Comparison") }
                Caption {
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    text: editor.setup.baseline && editor.setup.variants?.length
                        ? qsTr("%1 vs %2").arg(editor.setup.baseline).arg(editor.setup.variants.join(", "))
                        : qsTr("Baseline and variant · .study.toml · cases · .study.vrp")
                }
                ScrollView {
                    id: formScroll
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.minimumWidth: 0
                    clip: true
                    contentWidth: availableWidth
                    ColumnLayout {
                        width: formScroll.availableWidth - Theme.space(4)
                        spacing: Theme.space(3)
                        ColumnLayout {
                            Layout.fillWidth: true
                            enabled: !editor.busy && !editor.artifact
                            spacing: Theme.space(2)
                            RowLayout {
                                Caption { Layout.fillWidth: true; text: qsTr("Include HGS") }
                                Toggle {
                                    Accessible.name: qsTr("Include HGS")
                                    checked: !!editor.setup.competitor
                                    onToggled: editor.change({competitor: checked ? "hgs" : "", versions: {}})
                                }
                            }
                            Rule {}
                            Heading { text: qsTr("Budget") }
                            Repeater {
                                model: [["trial_ms", qsTr("Per trial · s"), 1000], ["wall_ms", qsTr("Elapsed time · s"), 1000],
                                    ["cpu_ms", qsTr("Total CPU · s"), 1000], ["memory_mib", qsTr("Memory · MiB"), 1],
                                    ["disk_mib", qsTr("Disk · MiB"), 1], ["watchdog_ms", qsTr("Watchdog · ms (0 = trial)"), 1]]
                                delegate: RowLayout {
                                    id: limit
                                    required property var modelData
                                    Layout.fillWidth: true
                                    Caption { Layout.fillWidth: true; text: limit.modelData[1] }
                                    TextField {
                                        Layout.preferredWidth: 132
                                        validator: IntValidator { bottom: 0 }
                                        horizontalAlignment: TextInput.AlignRight
                                        font.family: editor.app.monoFamily
                                        Accessible.name: limit.modelData[1]
                                        text: String((editor.setup.budget?.[limit.modelData[0]] ?? 0) / limit.modelData[2])
                                        onTextEdited: {
                                            const b = Object.assign({}, editor.setup.budget)
                                            const field = limit.modelData[0]
                                            const old = b.trial_ms
                                            b[field] = Number(text) * limit.modelData[2]
                                            if (field === "trial_ms" && b.watchdog_ms === old + 1000)
                                                b.watchdog_ms = b.trial_ms + 1000
                                            if (field === "watchdog_ms" && b[field] === 0) delete b[field]
                                            editor.change({budget: b})
                                        }
                                    }
                                }
                            }
                            Rule {}
                            Heading { text: qsTr("Analysis") }
                            RowLayout {
                                Caption { Layout.fillWidth: true; text: qsTr("Pool baseline routes with HiGHS") }
                                Toggle {
                                    Accessible.name: qsTr("Pool baseline routes with HiGHS")
                                    checked: editor.setup.hybrid === true
                                    onToggled: editor.change({hybrid:checked})
                                }
                            }
                            RuleList {
                                Layout.fillWidth: true
                                visible: editor.setup.hybrid === true
                                lines: [qsTr("2–32 baseline seeds per case"),
                                        qsTr("Variants start from HiGHS-selected routes, ≤ 1 s"),
                                        qsTr("Reserved cases: baseline and frozen variant only"),
                                        qsTr("Generation and checks share the budget"),
                                        qsTr("Unequal branch times block promotion")]
                            }
                            Caption { text: qsTr("Paired seeds") }
                            TextField { id: seedList; Accessible.name: qsTr("Paired seeds"); Layout.fillWidth: true; onTextEdited: editor.invalidate() }
                            Repeater {
                                model: [["interval", qsTr("95% interval across cases")], ["guard_median", qsTr("Reject worse protected medians")]]
                                delegate: RowLayout {
                                    id: policy
                                    required property var modelData
                                    Layout.fillWidth: true
                                    Caption { Layout.fillWidth: true; text: policy.modelData[1] }
                                    Toggle {
                                        Accessible.name: policy.modelData[1]
                                        checked: editor.setup[policy.modelData[0]] !== false
                                        onToggled: {
                                            const update = {}
                                            update[policy.modelData[0]] = checked
                                            editor.change(update)
                                        }
                                    }
                                }
                            }
                            TextField {
                                id: reserved
                                Layout.fillWidth: true
                                Accessible.name: qsTr("Reserved case digests")
                                placeholderText: qsTr("Optional reserved cases · SHA-256, comma-separated")
                                onTextEdited: editor.invalidate()
                            }
                        }
                        Rule {}
                        Heading { text: qsTr("Builds") }
                        Caption {
                            Layout.fillWidth: true
                            wrapMode: Text.WrapAnywhere
                            text: {
                                const versions = editor.preview?.study.contract.versions ?? editor.setup.versions ?? {}
                                return Object.keys(versions).map(k => k + "   " + versions[k]).join("\n") || qsTr("Preview records the installed builds and selected configurations.")
                            }
                            font.family: editor.app.monoFamily
                        }
                        StudioButton {
                            visible: !editor.artifact && Object.keys(editor.setup.versions ?? {}).length > 0
                            text: qsTr("Use installed builds")
                            enabled: !editor.busy
                            onClicked: editor.change({versions: {}})
                        }
                    }
                }
            }
            details: ColumnLayout {
                Heading {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    text: editor.exposed ? qsTr("Exploratory results only") : !editor.preview ? qsTr("Project snapshot") : editor.preview.study.sealed_trials ? qsTr("%1 trials · %2 sealed").arg(editor.preview.study.trials).arg(editor.preview.study.sealed_trials) : qsTr("%1 trials").arg(editor.preview.study.trials)
                }
                Caption {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    wrapMode: Text.Wrap
                    color: editor.preview?.capacity?.limiting_resource ? Theme.amber : Theme.muted
                    text: {
                        if (!editor.preview) return qsTr("Preview to check the run order and budget before freezing.")
                        const capacity = editor.preview.capacity
                        const limit = capacity.limiting_resource
                        const reason = !limit ? "" : limit === "cpu_ms" ? qsTr(" CPU limited.") : limit === "wall_ms" ? qsTr(" Wall time limited.") : qsTr(" CPU and wall time limited.")
                        return qsTr("Initial budget: %1 of %2 trial reservations before overhead.%3\nSelected inputs: %4 bytes. Initial file allowance: %5 bytes.")
                            .arg(capacity.full_trials).arg(editor.preview.study.trials).arg(reason)
                            .arg(capacity.input_bytes.toLocaleString(Qt.locale(), 'f', 0))
                            .arg(capacity.remaining_disk_bytes.toLocaleString(Qt.locale(), 'f', 0))
                    }
                }
                RowLayout {
                    visible: !!editor.artifact && !!editor.coverage && !editor.runningTrial
                    ComboBox {
                        id: variant
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        Accessible.name: qsTr("Variant to compare or freeze")
                        onActivated: editor.report = null
                        model: editor.preview?.study.contract.variants ?? []
                        enabled: !editor.busy
                    }
                    StudioButton {
                        visible: !!editor.report
                        text: qsTr("Evidence")
                        onClicked: evidence.begin()
                    }
                    StudioButton {
                        text: editor.report ? qsTr("Trial rows") : qsTr("Compare costs")
                        enabled: !editor.busy && variant.currentIndex >= 0
                        onClicked: {
                            if (editor.report) editor.report = null
                            else editor.send("compare", {review: editor.artifact, candidate: variant.currentText})
                        }
                    }
                    StudioButton {
                        visible: editor.coverage?.sealed > 0 && !editor.exposed && !editor.selection && editor.coverage?.remaining_open === 0
                        text: qsTr("Freeze candidate")
                        enabled: !editor.busy && variant.currentIndex >= 0
                        onClicked: editor.send("select", {review: editor.artifact, candidate: variant.currentText})
                    }
                    StudioButton {
                        visible: !!editor.evaluation && !editor.exposed && !editor.returnedCoverage && editor.evaluation.remaining > 0 && !editor.runningTrial
                        text: qsTr("Evaluate reserved cases")
                        enabled: !editor.busy && !editor.evaluation?.closed && !!editor.holdoutBudget && !editor.holdoutBudget.exhausted
                        onClicked: editor.send("evaluate", {review: editor.artifact, selection: editor.selection.artifact, ordinal: editor.evaluation.next})
                    }
                }
                Caption {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    visible: editor.exposed || !!editor.selection || (editor.coverage?.sealed > 0 && !!editor.artifact && editor.coverage?.remaining_open === 0 && !editor.runningTrial)
                    wrapMode: Text.Wrap
                    Accessible.role: Accessible.StaticText
                    Accessible.name: text
                    color: editor.exposed ? Theme.coral : Theme.muted
                    text: editor.exposed ? qsTr("A holdout was imported into Studio. Open results are preserved. Use new sealed cases for independent evaluation.")
                        : editor.selection ? qsTr("Frozen candidate: %1 · %2 sealed trials planned · No promotion\nSelection: %3").arg(editor.selection.candidate).arg(editor.selection.trials).arg(editor.selection.artifact)
                        : qsTr("Freezing assigns the sealed cases for good; it does not open them.")
                }
                Caption {
                    visible: editor.coverage?.sealed > 0 && !editor.exposed && editor.coverage?.remaining_open === 0
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    color: !editor.holdoutBudget || editor.holdoutBudget.exhausted ? Theme.amber : Theme.muted
                    Accessible.role: Accessible.StaticText
                    Accessible.name: text
                    text: {
                        const phase = editor.evaluation
                        if (phase?.attempted) return qsTr("Reserved cases · %1 valid · %2 attempted · %3 remaining · %4").arg(phase.valid).arg(phase.attempted).arg(phase.remaining).arg(phase.closed ? qsTr("Closed") : qsTr("Local evaluation"))
                        const result = editor.returnedCoverage
                        if (result) return qsTr("Exploratory result · %1 valid · %2 of %3 attempted. Sender unverified. No promotion.").arg(result.valid).arg(result.attempted).arg(result.planned)
                        const b = editor.holdoutBudget
                        if (!b) return qsTr("Holdout evaluation unavailable: no confirmed budget remaining.")
                        if (b.exhausted === "wall") return qsTr("Study deadline reached. Holdout trials cannot start.")
                        if (b.exhausted === "cpu") return qsTr("Not enough CPU time for another holdout trial.")
                        if (b.exhausted) return qsTr("No disk space left in the study budget.")
                        return qsTr("Holdout budget remaining: %1 s wall · %2 s CPU · %3 MiB for files").arg(Math.floor(b.wall_us / 1000000)).arg(Math.floor(b.cpu_us / 1000000)).arg(Math.floor(b.payload_bytes / 1048576))
                    }
                }
                Caption {
                    visible: !!editor.report
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    color: editor.report?.promotion === "rejected" ? Theme.coral : Theme.muted
                    text: (editor.report?.lost_plans?.length ? qsTr("Promotion rejected: %1 trials lost a valid baseline plan.\n").arg(editor.report.lost_plans.length) : "")
                        + (editor.report?.protected_regressions?.length ? qsTr("Promotion rejected: worse protected median on %1.\n").arg(editor.report.protected_regressions.join(", ")) : "")
                        + (editor.report?.promotion === "rejected" && !editor.report?.protected_regressions?.length && !editor.report?.lost_plans?.length ? qsTr("Promotion rejected: the family median did not improve.\n") : "")
                        + (editor.report?.promotion_checks?.local_criteria_met ? qsTr("Local criteria met. Independent evaluation is unverified.\n") : (editor.report?.promotion === "inconclusive" ? qsTr("Promotion inconclusive. ") : ""))
                        + (editor.report?.scope === "open_and_reserved" ? qsTr("Open and reserved cases · Local evaluation. Negative changes favor the variant.") : qsTr("Open cases only · Negative changes favor the variant. Overall estimates use complete cases."))
                }
                ListView {
                    id: contrasts
                    visible: !!editor.report
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    clip: true
                    activeFocusOnTab: true
                    model: editor.report?.comparisons ?? []
                    ScrollBar.vertical: ScrollBar {}
                    delegate: ColumnLayout {
                        id: effect
                        required property var modelData
                        width: contrasts.width - Theme.space(4)
                        function pct(value: var): string { return value == null ? "—" : value.toFixed(2) + "%" }
                        Caption {
                            Layout.fillWidth: true
                            topPadding: Theme.space(2)
                            wrapMode: Text.WrapAnywhere
                            color: effect.modelData.median_percent > 0 ? Theme.amber : effect.modelData.median_percent < 0 ? Theme.mint : Theme.text
                            Accessible.role: Accessible.StaticText
                            Accessible.name: text
                            text: {
                                const c = effect.modelData
                                const ci = c.instance_bootstrap_95
                                return qsTr("%1 · %2 vs %3 · %4").arg(c.split).arg(c.candidate).arg(c.baseline).arg(effect.pct(c.median_percent))
                                    + (editor.setup.interval === false ? "" : ci ? qsTr(" · 95% interval %1 to %2").arg(effect.pct(ci[0])).arg(effect.pct(ci[1])) : qsTr(" · Too few cases for an interval"))
                            }
                        }
                        Caption {
                            Layout.fillWidth: true
                            wrapMode: Text.Wrap
                            text: {
                                const c = effect.modelData
                                return qsTr("%1 of %2 pairs · %3 wins · %4 ties · %5 losses").arg(c.wins+c.ties+c.losses).arg(c.planned_pairs).arg(c.wins).arg(c.ties).arg(c.losses)
                            }
                        }
                        Repeater {
                            model: effect.modelData.instances
                            Caption {
                                required property var modelData
                                Layout.fillWidth: true
                                wrapMode: Text.WrapAnywhere
                                Accessible.role: Accessible.StaticText
                                Accessible.name: text
                                text: {
                                    const r = modelData
                                    const range = r.range_percent
                                    return qsTr("%1 · median costs %2 vs %3 · paired change %4").arg(r.case).arg(r.candidate_median ?? "—").arg(r.baseline_median ?? "—").arg(effect.pct(r.paired_percent))
                                        + (range ? qsTr(" (%1 to %2)").arg(effect.pct(range[0])).arg(effect.pct(range[1])) : "")
                                        + (r.complete ? "" : qsTr(" · incomplete"))
                                }
                            }
                        }
                    }
                }
                ListView {
                    id: rows
                    visible: !editor.report
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    clip: true
                    activeFocusOnTab: true
                    model: editor.preview ? editor.preview.study.matrix.concat(editor.evaluation?.matrix ?? []) : editor.files
                    ScrollBar.vertical: ScrollBar {}
                    delegate: RowLayout {
                        required property var modelData
                        required property int index
                        id: entry
                        readonly property bool source: typeof modelData === "string"
                        readonly property var result: editor.coverage?.rows[index] ?? editor.evaluation?.rows[index - (editor.preview?.study.matrix.length ?? 0)] ?? null
                        width: rows.width - Theme.space(4)
                        Caption {
                            Accessible.role: Accessible.StaticText
                            Accessible.name: text + (entry.result ? " · " + outcome.text : "")
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            topPadding: Theme.space(2)
                            bottomPadding: Theme.space(2)
                            wrapMode: Text.WrapAnywhere
                            color: entry.ListView.isCurrentItem ? Theme.mint : Theme.text
                            text: entry.source ? entry.modelData : qsTr("%1 · %2 · %3 · seed %4 · %5").arg(entry.index+1).arg(entry.modelData.split ?? qsTr("reserved")).arg(entry.modelData.case).arg(entry.modelData.seed).arg(entry.modelData.arm)
                        }
                        Caption {
                            id: outcome
                            visible: !!entry.result
                            color: entry.result?.state === "valid" ? Theme.mint : Theme.amber
                            text: {
                                const r = entry.result
                                if (!r) return ""
                                const state = r.state === "reserved" && editor.runningTrial ? qsTr("Running") : r.state
                                return state + (r.cost != null ? qsTr(" · cost %1").arg(r.cost) : "")
                                    + (r.elapsed_us != null ? qsTr(" · %1 s").arg((r.elapsed_us / 1000000).toFixed(2)) : "")
                            }
                        }
                        ComboBox {
                            visible: entry.source
                            enabled: !editor.busy && !editor.preview
                            Accessible.name: entry.source ? qsTr("Role for %1").arg(entry.modelData) : ""
                            model: entry.source ? editor.choices(entry.modelData) : []
                            currentIndex: entry.source ? editor.roleIndex(entry.modelData) : -1
                            onActivated: i => editor.assignSource(entry.modelData, i)
                        }
                    }
                }
                RuleList {
                    visible: editor.preview?.study.sealed_trials > 0
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    title: qsTr("Promotion")
                    lines: [qsTr("No lost feasibility"), qsTr("Protected median not worse"),
                            qsTr("Family median better"), qsTr("95% interval across held-out instances excludes zero")]
                }
            }
        }
    }
}
