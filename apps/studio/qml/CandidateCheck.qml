pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

ColumnLayout {
    id: pane
    required property var record
    signal check(var target, var solve)
    signal locate(int row, int column)
    readonly property var datasets: record?.candidate_targets ?? []
    readonly property var selected: datasets[dataset.currentIndex]
    readonly property var runs: selected?.runs ?? []
    readonly property var result: record?.candidate
    readonly property var evaluation: result?.evaluation
    readonly property bool complete: !!record?.report?.values && !!record?.mapping?.decisions.every(d => d.round_trip)
    function submit(solve: var) {
        const d = selected
        check({model:d.model, dataset:d.dataset, version:d.version, plan_digest:d.plan_digest,
               mapping_digest:record.mapping_digest}, solve)
    }
    Caption {
        visible: !pane.datasets.length
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        text: !pane.record?.mapping ? qsTr("A verified one-hot mapping is required.") : qsTr("Register a SolverForge model with one scalar variable and create its dataset in Experiments.")
    }
    RowLayout {
        visible: pane.datasets.length > 0
        ComboBox {
            id: dataset
            Layout.fillWidth: true
            Layout.maximumWidth: 420
            Accessible.name: qsTr("SolverForge model and dataset")
            model: pane.datasets.map(d => d.model + "   ·   " + d.name + "   ·   " + d.dataset.slice(-8))
            onModelChanged: currentIndex = Math.max(0, pane.datasets.findIndex(d => d.dataset === pane.record?.candidate?.dataset))
        }
        ComboBox {
            id: runPicker
            Layout.fillWidth: true
            Layout.maximumWidth: 320
            Accessible.name: qsTr("Recent SolverForge solves")
            model: pane.runs.map(r => r.score + "   ·   " + r.id.slice(-8))
            displayText: count ? currentText : qsTr("No finished solves")
            enabled: count > 0
            onModelChanged: currentIndex = Math.max(0, pane.runs.findIndex(r => r.id === pane.record?.candidate_run?.id))
        }
        StudioButton {
            text: qsTr("Check solve against source")
            enabled: !!pane.runs[runPicker.currentIndex]
            onClicked: pane.submit(pane.runs[runPicker.currentIndex])
        }
        StudioButton {
            text: qsTr("Evaluate displayed assignment")
            enabled: pane.complete && !!pane.selected
            onClicked: pane.submit(null)
        }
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
            const origin = run ? qsTr("Solve %1   ·   %2   ·   Decisions round-tripped").arg(run.id.slice(-8)).arg(run.score) : qsTr("Displayed assignment")
            return c.model + "   ·   " + c.dataset.slice(-8) + "   ·   " + origin + "   ·   "
                + (c.evaluation.feasible ? qsTr("SolverForge feasible") : qsTr("SolverForge infeasible")) + "   " + c.evaluation.score
        }
    }
    Caption {
        Layout.fillWidth: true
        visible: !!pane.evaluation
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        text: (pane.evaluation?.analysis ?? []).map(c => c.name + "   " + c.score + "   (" + c.match_count + ")").join("         ")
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
                const d = pane.record.mapping.decisions.find(item => item.id === modelData.id)
                pane.locate(d.row, d.choices.find(c => c.value === modelData.value).index)
            }
        }
    }
}
