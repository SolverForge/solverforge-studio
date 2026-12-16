pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

Popup {
    id: editor
    required property AppController app
    property string pending
    property int serial
    property string notice
    property string artifact
    property var coverage: null
    property var holdoutBudget: null
    property var selection: null
    property var returnedCoverage: null
    property var report: null
    property bool exposed: false
    onArtifactChanged: { returnedCoverage = null; selection = null; report = null; exposed = false; holdoutBudget = null }
    onRunningTrialChanged: if (runningTrial) report = null
    property var execution: null
    property string refreshTag
    readonly property bool runningTrial: execution?.state === "running"
    property var preview: null
    property var files: []
    property string revision
    readonly property bool busy: pending.length > 0
    anchors.centerIn: Overlay.overlay
    width: Math.min(1280, Overlay.overlay.width - 48)
    height: Overlay.overlay.height - 64
    padding: Theme.space(5)
    modal: true
    focus: true
    closePolicy: busy ? Popup.NoAutoClose : Popup.CloseOnEscape
    background: Rectangle { color: Theme.surface; border.color: Theme.separator }
    function begin() {
        revision = app.projectRevision
        refreshTag = ""
        coverage = null
        execution = null
        artifact = ""
        files = []
        preview = null
        hypothesis.clear()
        contract.clear()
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
        running: editor.visible && !!editor.artifact
        interval: editor.runningTrial ? 350 : 4000
        repeat: true
        onTriggered: editor.refresh()
    }
    function review(freeze: bool) {
        try {
            const draft = JSON.parse(contract.text)
            if (!draft || typeof draft !== "object" || Array.isArray(draft) || "hypothesis" in draft)
                throw new Error(qsTr("Use an object and enter the hypothesis above it."))
            draft.hypothesis = hypothesis.text
            send(freeze ? "freeze" : "preview", {contract: draft, review: preview?.review ?? ""})
        } catch (e) { notice = String(e) }
    }
    function invalidate() {
        preview = null
        notice = ""
    }
    readonly property var roles: ["training", "protected", "files"]
    readonly property var sourceRoles: {
        const result = new Map()
        try {
            const draft = JSON.parse(contract.text)
            for (const role of roles) {
                if (!Array.isArray(draft[role])) return null
                for (const file of draft[role]) result.set(file, role)
            }
        } catch (e) { return null }
        return result
    }
    function assignSource(file: string, role: string) {
        if (busy || preview || !sourceRoles || artifact) return
        const draft = JSON.parse(contract.text)
        for (const group of roles) {
            draft[group] = draft[group].filter(name => name !== file)
            if (group === role) draft[group].push(file)
        }
        contract.text = JSON.stringify(draft, null, 2)
    }
    onAppChanged: if (visible) close()
    Connections {
        target: editor.app
        function onProjectRevisionChanged() {
            if (editor.visible && editor.revision !== editor.app.projectRevision) editor.close()
        }
        function onWorkbenchReply(tag: string, text: string) {
            if (editor.visible && editor.refreshTag && tag === editor.refreshTag) {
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
                editor.returnedCoverage = update.frozen.holdout_result?.report?.coverage ?? null
                editor.holdoutBudget = update.frozen.holdout_budget ?? null
                editor.coverage = update.frozen.coverage ?? null
                editor.execution = update.frozen.execution ?? null
                return
            }
            if (!editor.visible || tag !== editor.pending) return
            editor.pending = ""
            const reply = JSON.parse(text)
            if (!reply.ok) {
                if (!editor.artifact) editor.preview = null
                editor.notice = reply.error
            } else if (tag.endsWith(":sources")) {
                editor.files = reply.files.filter(name => name !== "experiment.study.json")
                const draft = Object.assign({}, reply.editable ?? reply.draft ?? {family: "", baseline: "", competitor: "", variants: [], judge: "", versions: {}, training: [], protected: [], seeds: [17,29,43,61,83], files: [], budget: {trial_ms: 5000, wall_ms: 600000, cpu_ms: 600000, threads: 1, memory_mib: 2048, disk_mib: 512}})
                hypothesis.text = draft.hypothesis ?? ""
                delete draft.hypothesis
                if (!draft.holdout?.length) delete draft.holdout
                contract.text = JSON.stringify(draft, null, 2)
                contract.cursorPosition = 0
                editor.preview = reply.frozen
                editor.artifact = reply.frozen?.review ?? ""
                editor.exposed = reply.frozen?.holdout_exposed === true
                editor.selection = reply.frozen?.selection ?? null
                editor.returnedCoverage = reply.frozen?.holdout_result?.report?.coverage ?? null
                editor.holdoutBudget = reply.frozen?.holdout_budget ?? null
                editor.coverage = reply.frozen?.coverage ?? null
                editor.execution = reply.frozen?.execution ?? null
                hypothesis.forceActiveFocus()
            } else if (tag.endsWith(":compare")) {
                editor.exposed = reply.holdout_exposed === true
                editor.report = reply
            } else if (reply.state === "candidate_frozen") {
                editor.selection = reply
            } else if (reply.state === "frozen") {
                editor.artifact = reply.artifact
                editor.refresh()
            } else if (tag.endsWith(":trial") || tag.endsWith(":run") || tag.endsWith(":cancel")) {
                editor.execution = {state: "running", ordinal: reply.ordinal, batch: tag.endsWith(":run") || (tag.endsWith(":cancel") && editor.execution?.batch)}
                editor.refresh()
            } else editor.preview = reply
        }
    }
    contentItem: ColumnLayout {
        spacing: Theme.space(3)
        RowLayout {
            Heading { Layout.fillWidth: true; Layout.minimumWidth: 0; text: qsTr("Investigation · %1").arg(editor.app.projectName) }
            StudioButton { text: qsTr("Preview matrix"); visible: !editor.artifact; enabled: !editor.busy; onClicked: editor.review(false) }
            StudioButton { text: qsTr("Freeze plan"); visible: !editor.artifact; enabled: !editor.busy && !!editor.preview; onClicked: editor.review(true) }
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
            StudioButton { text: qsTr("Close"); kind: "secondary"; enabled: !editor.busy; onClicked: editor.close() }
        }
        TextField {
            id: hypothesis
            Layout.fillWidth: true
            Accessible.name: qsTr("Hypothesis")
            placeholderText: qsTr("What change should improve which cases, and by what measure?")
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
                const active = editor.execution?.batch ? qsTr("Running open trials") : qsTr("Running trial %1").arg(editor.execution?.ordinal ?? "")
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
        RowLayout {
            Layout.fillHeight: true
            spacing: Theme.space(5)
            ColumnLayout {
                Layout.fillWidth: true
                Layout.preferredWidth: 560
                Layout.minimumWidth: 0
                Heading { text: qsTr("Trial contract") }
                Caption {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    wrapMode: Text.Wrap
                    text: qsTr("Map each build and judge name to its SHA-256 in versions. Use snapshot paths for training and protected cases.")
                }
                ScrollView {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.minimumWidth: 0
                    TextArea {
                        id: contract
                        Accessible.name: qsTr("Trial contract JSON")
                        readOnly: editor.busy || !!editor.artifact
                        font.family: editor.app.monoFamily
                        color: Theme.text
                        wrapMode: TextEdit.WrapAnywhere
                        onTextChanged: editor.invalidate()
                        background: Rectangle { color: Theme.canvas }
                    }
                }
            }
            ColumnLayout {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                Layout.preferredWidth: 520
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
                        : qsTr("Freezing permanently assigns the sealed cases to this candidate. It does not open them.")
                }
                Caption {
                    visible: editor.coverage?.sealed > 0 && !editor.exposed && editor.coverage?.remaining_open === 0
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    color: !editor.holdoutBudget || editor.holdoutBudget.exhausted ? Theme.amber : Theme.muted
                    Accessible.role: Accessible.StaticText
                    Accessible.name: text
                    text: {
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
                    text: (editor.report?.promotion === "rejected" ? qsTr("Promotion rejected: worse protected median on %1.\n").arg(editor.report.protected_regressions.join(", ")) : "")
                        + qsTr("Open cases only · Negative changes favor the variant. Overall estimates use complete cases.")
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
                                    + (ci ? qsTr(" · 95% interval %1 to %2").arg(effect.pct(ci[0])).arg(effect.pct(ci[1])) : qsTr(" · Too few cases for an interval"))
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
                    model: editor.preview?.study.matrix ?? editor.files
                    ScrollBar.vertical: ScrollBar {}
                    delegate: RowLayout {
                        required property var modelData
                        required property int index
                        id: entry
                        readonly property bool source: typeof modelData === "string"
                        readonly property var result: editor.coverage?.rows[index] ?? null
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
                            text: entry.source ? entry.modelData : qsTr("%1 · %2 · %3 · seed %4 · %5").arg(entry.index+1).arg(entry.modelData.split).arg(entry.modelData.case).arg(entry.modelData.seed).arg(entry.modelData.arm)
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
                            enabled: !editor.busy && !!editor.sourceRoles && !editor.preview
                            Accessible.name: entry.source ? qsTr("Role for %1").arg(entry.modelData) : ""
                            model: [qsTr("Excluded"), qsTr("Training"), qsTr("Protected"), qsTr("Allowed file")]
                            currentIndex: editor.sourceRoles ? editor.roles.indexOf(editor.sourceRoles.get(entry.modelData)) + 1 : -1
                            onActivated: i => editor.assignSource(entry.modelData, editor.roles[i-1] ?? "")
                        }
                    }
                }
                Caption {
                    visible: editor.preview?.study.sealed_trials > 0
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    wrapMode: Text.Wrap
                    text: qsTr("Promotion requires no lost feasibility, no worse protected median and a better family median. The 95% interval across held-out instances must exclude zero in favor of the candidate.")
                }
            }
        }
    }
}
