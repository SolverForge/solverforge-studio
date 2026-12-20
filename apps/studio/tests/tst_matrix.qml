import QtQuick
import QtTest
import ai.solverforge.studio

Item {
    width: 800
    height: 300
    ExperimentMatrix {
        id: matrix
        anchors.fill: parent
        datasets: [{id: "d", name: "Morning"}]
        versions: [{model: "Roster", profile: "Fast"}]
        repeats: 2
        seconds: 5
        report: null
        selectedRun: ""
        frontierOnly: false
    }
    SignalSpy { id: dropped; target: matrix; signalName: "dropDataset" }
    SignalSpy { id: removed; target: matrix; signalName: "dropVersion" }
    TestCase {
        name: "ExperimentMatrix"
        when: windowShown
        function test_wide_matrix_uses_available_width() {
            const previous = matrix.parent.width
            matrix.parent.width = 1600
            tryCompare(matrix, "width", 1600)
            compare(matrix.contentWidth, 1600)
            matrix.parent.width = previous
        }
        function test_selected_score_and_frontier() {
            const best = {run_id: "a", score: "0hard/-50soft", quality_place: 1, status: "completed", feasible: true, frontier: true}
            const other = {run_id: "b", score: "-1hard/0soft", quality_place: 2, status: "completed", feasible: false}
            matrix.report = {cells: [{dataset_id: "d", column: 0, samples: [best, other], best, feasible: 1}]}
            matrix.selectedRun = "b"
            const score = findChild(matrix, "matrixScore")
            tryCompare(score, "value", other.score)
            matrix.frontierOnly = true
            tryCompare(score, "value", best.score)
            matrix.report = null
            matrix.selectedRun = ""
            matrix.frontierOnly = false
        }
        function test_removal_requires_explicit_action() {
            mouseClick(matrix, matrix.labelWidth + 40, 20)
            mouseClick(matrix, matrix.labelWidth + 40, matrix.header + 20)
            mouseClick(matrix, 40, matrix.header + 20)
            compare(dropped.count, 0)
            compare(removed.count, 0)
            mouseClick(matrix, matrix.labelWidth + matrix.pitch - 34, matrix.header / 2)
            compare(dropped.count, 1)
            compare(dropped.signalArguments[0][0], "d")
            mouseClick(matrix, matrix.labelWidth - 28, matrix.header + 40)
            compare(removed.count, 1)
            compare(removed.signalArguments[0][0], 0)
        }
    }
}
