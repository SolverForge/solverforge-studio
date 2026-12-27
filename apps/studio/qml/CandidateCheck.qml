pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

ColumnLayout {
    id: pane
    required property var record
    required property AppController app
    property int lookup: 0
    property var older: null
    property string notice: ""
    onSelectedChanged: {
        ++lookup
        older = null
        notice = ""
        exact.clear()
    }
    function findSolve() {
        if (!selected || !exact.text.trim()) return
        notice = ""
        app.workbench("candidate-solve:" + (++lookup), "workbench.run", JSON.stringify({run: exact.text.trim()}))
    }
    Connections {
        target: pane.app
        function onWorkbenchReply(tag: string, text: string) {
            if (tag !== "candidate-solve:" + pane.lookup) return
            const result = JSON.parse(text)
            const run = result.run
            if (!run || run.dataset !== pane.selected?.dataset || run.model !== pane.selected?.model
                || run.kind !== "solve" || !run.plan_digest || !run.score
                || !["completed", "incomplete"].includes(run.status)) {
                pane.notice = result.error ?? qsTr("Choose a finished solve for this model and dataset.")
                return
            }
            pane.older = {id: run.id, score: run.score, plan_digest: run.plan_digest, created_at: run.created_at}
            pane.chosenRun = run.id
        }
    }
    required property bool completionReady
    readonly property bool needsCompletion: (record?.mapping?.auxiliaries.length ?? 0) > 0
    readonly property bool partial: (record?.mapping?.unmapped.length ?? 0) > 0
    signal check(var target, var solve)
    signal editDecisions()
    /// The checked plan can be recorded as evidence for its input.
    property bool linkable: false
    signal link()
    signal openTarget()
    readonly property var target: datasets.find(d => d.dataset === record?.candidate?.dataset) ?? null
    readonly property string targetName: target?.name ?? record?.candidate?.dataset.slice(-8) ?? ""
    signal locate(int row, int column)
    signal inspectSource(int row, int column, int line)
    readonly property var links: record?.candidate_links
    readonly property var rules: evaluation?.analysis ?? []
    readonly property var rule: rules[rulePicker.currentIndex]
    readonly property var matches: rule?.matches ?? []
    readonly property var selectedMatch: matches[matchPicker.currentIndex]
    function location(id: string): var {
        const map = links?.locations
        return map && Object.prototype.hasOwnProperty.call(map, id) ? map[id] : null
    }
    readonly property var datasets: record?.candidate_targets ?? []
    property string chosenDataset: ""
    property string chosenRun: ""
    onRecordChanged: {
        chosenDataset = ""
        chosenRun = ""
        if (record?.candidate) {
            chosenDataset = record.candidate.dataset
            chosenRun = record.candidate_run?.id ?? ""
        }
    }
    // By identity: a filled ComboBox moves itself to its first row.
    readonly property var selected: datasets.find(d => d.dataset === chosenDataset) ?? null
    readonly property var solve: runs.find(r => r.id === chosenRun) ?? null
    readonly property var targetModel: selected ? ({model:selected.model, dataset:selected.dataset,
        version:selected.version, dataset_revision:selected.dataset_revision, plan_digest:selected.plan_digest, mapping_digest:record?.mapping_digest}) : null
    readonly property var runs: older ? [older].concat((selected?.runs ?? []).filter(r => r.id !== older.id)) : selected?.runs ?? []
    readonly property var result: record?.candidate
    readonly property var evaluation: result?.evaluation
    readonly property bool complete: !!record?.report?.values && !!record?.mapping?.decisions.every(d => d.round_trip)
    function submit(solve: var) { check(targetModel, solve) }
    Caption {
        Layout.fillWidth: true
        visible: !!pane.record?.mapping?.decisions.some(d => d.continuous)
        wrapMode: Text.Wrap
        elide: Text.ElideNone
        color: pane.record?.report?.values && !pane.complete ? Theme.amber : Theme.muted
        text: pane.record?.report?.values && !pane.complete
            ? qsTr("Cannot evaluate these decisions without rounding: %1. Choose exactly one value for each.").arg(pane.record?.mapping?.decisions.filter(d => !d.round_trip).map(d => d.id).join(", ") ?? "")
            : qsTr("The source allows continuous values. Only exact zeroes and ones map to assignments.")
    }
    Caption {
        visible: !pane.datasets.length
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        text: !pane.record?.mapping ? qsTr("A verified one-hot mapping is required.") : qsTr("Needs a registered model with one scalar variable.")
    }
    RowLayout {
        visible: pane.datasets.length > 0
        ComboBox {
            id: dataset
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            Layout.preferredWidth: 260
            Layout.maximumWidth: 420
            Accessible.name: qsTr("SolverForge model and dataset")
            model: pane.datasets.map(d => [d.name, d.revision ? "r" + d.revision : "", d.model_name ?? d.model].filter(Boolean).join("   ·   "))
            displayText: pane.selected ? currentText : qsTr("Choose a dataset")
            currentIndex: pane.datasets.findIndex(d => d.dataset === pane.chosenDataset)
            onActivated: index => {
                pane.chosenDataset = pane.datasets[index].dataset
                pane.chosenRun = ""
            }
        }
        ComboBox {
            id: runPicker
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            Layout.preferredWidth: 240
            Layout.maximumWidth: 320
            Accessible.name: qsTr("Recent SolverForge solves")
            model: pane.runs.map(r => [r.score, r.created_at ? Theme.when(r.created_at) : r.id.slice(-8)].join("   ·   "))
            displayText: !pane.selected ? qsTr("Choose a solve") : !count ? qsTr("No finished solves") : pane.solve ? currentText : qsTr("Choose a solve")
            enabled: count > 0
            currentIndex: pane.runs.findIndex(r => r.id === pane.chosenRun)
            onActivated: index => pane.chosenRun = pane.runs[index].id
        }
        StudioButton {
            text: pane.needsCompletion ? qsTr("Complete auxiliaries") : qsTr("Check solve against source")
            enabled: !!pane.solve && !pane.partial && !pane.record?.index_error && (!pane.needsCompletion || pane.completionReady)
            onClicked: pane.submit({id: pane.solve.id, score: pane.solve.score, plan_digest: pane.solve.plan_digest})
        }
        StudioButton {
            text: qsTr("Evaluate displayed assignment")
            enabled: pane.complete && !!pane.selected && !pane.partial && !pane.record?.index_error
            onClicked: pane.submit(null)
        }
    }
    RowLayout {
        visible: !!pane.selected
        Layout.fillWidth: true
        TextField {
            id: exact
            Layout.fillWidth: true
            Layout.maximumWidth: 420
            placeholderText: qsTr("Find an older solve by run ID")
            Accessible.name: placeholderText
            onAccepted: pane.findSolve()
            onTextEdited: { ++pane.lookup; pane.notice = "" }
        }
        StudioButton { text: qsTr("Find solve"); enabled: !!exact.text.trim(); onClicked: pane.findSolve() }
        Caption { Layout.fillWidth: true; color: Theme.amber; wrapMode: Text.Wrap; text: pane.notice }
    }
    Caption {
        Layout.fillWidth: true
        visible: pane.partial || pane.needsCompletion
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        color: pane.partial ? Theme.amber : Theme.muted
        text: pane.partial ? qsTr("Cannot check the solve. Unmapped columns: %1").arg(pane.record.mapping.unmapped.map(i => pane.record.report.columns[i].name ?? ("x[" + i + "]")).join(", "))
            : pane.needsCompletion ? qsTr("Keep SolverForge decisions fixed. HiGHS may change only: %1.").arg(pane.record.mapping.auxiliaries.join(", ")) : ""
    }
    Caption {
        Layout.fillWidth: true
        visible: !!pane.evaluation
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        color: pane.evaluation?.feasible ? Theme.mint : Theme.coral
        text: {
            const c = pane.record?.candidate
            if (!c) return ""
            const run = pane.record.candidate_run
            const origin = run ? qsTr("Solve of %1").arg(Theme.when((pane.target?.runs ?? []).find(r => r.id === run.id)?.created_at ?? pane.older?.created_at) || run.id.slice(-8)) : qsTr("Displayed assignment")
            return (pane.target?.model_name ?? c.model) + "   ·   " + pane.targetName + "   ·   " + origin + "   ·   "
                + (c.evaluation.feasible ? qsTr("SolverForge feasible") : qsTr("SolverForge infeasible")) + "   " + c.evaluation.score
        }
    }
    RowLayout {
        visible: !!pane.evaluation
        StudioButton {
            text: qsTr("Edit decisions")
            enabled: pane.complete && !pane.partial && pane.selected?.dataset === pane.result?.dataset
            onClicked: pane.editDecisions()
        }
        StudioButton {
            visible: pane.linkable
            enabled: !pane.record?.linked_revision
            text: pane.record?.linked_revision ? qsTr("Check linked") : qsTr("Link check to %1").arg(pane.targetName)
            onClicked: pane.link()
        }
        StudioButton { kind: "quiet"; text: qsTr("Open dataset"); onClicked: pane.openTarget() }
        ComboBox {
            id: rulePicker
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            Layout.preferredWidth: 320
            Layout.maximumWidth: 320
            Accessible.name: qsTr("SolverForge constraint and score")
            model: pane.rules.map(c => c.name + "   ·   " + c.score + "   (" + c.match_count + ")")
            onModelChanged: currentIndex = Math.max(0, pane.rules.findIndex(c => c.matches.length > 0))
        }
        ComboBox {
            id: matchPicker
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            Layout.preferredWidth: 260
            Layout.maximumWidth: 260
            Accessible.name: qsTr("Individual constraint match")
            model: pane.matches.map((m, i) => qsTr("Match %1 of %2   ·   %3").arg(i + 1).arg(pane.rule?.match_count ?? 0).arg(m.score))
            onModelChanged: currentIndex = 0
            displayText: count ? currentText : qsTr("No recorded matches")
            enabled: count > 0
        }
        Caption {
            visible: pane.matches.length < (pane.rule?.match_count ?? 0)
            text: qsTr("First %1 shown").arg(pane.matches.length)
        }
    }
    ListView {
        visible: !!pane.evaluation && count > 0
        Layout.fillWidth: true
        Layout.preferredHeight: 36
        orientation: ListView.Horizontal
        clip: true
        model: pane.selectedMatch?.entities ?? []
        onModelChanged: positionViewAtBeginning()
        delegate: StudioButton {
            required property var modelData
            readonly property var link: modelData.type === pane.links?.type && typeof modelData.id === "string" ? pane.location(modelData.id) : null
            kind: link ? "secondary" : "quiet"
            enabled: !!link
            text: modelData.type + "   " + modelData.label + (link ? "   ·   " + link.symbol + "   ·   " + pane.record.file + ":" + link.line : "")
            onClicked: pane.inspectSource(link.row, link.column, link.line)
        }
    }
    ListView {
        visible: !!pane.result
        Layout.fillWidth: true
        Layout.preferredHeight: 38
        orientation: ListView.Horizontal
        clip: true
        model: pane.result?.bindings ?? []
        delegate: StudioButton {
            required property var modelData
            kind: "quiet"
            text: modelData.id + "   ·   " + (pane.result?.variable ?? "") + " = " + modelData.value
            onClicked: {
                const d = pane.location(modelData.id)
                if (d) pane.locate(d.row, d.column)
            }
        }
    }
}
