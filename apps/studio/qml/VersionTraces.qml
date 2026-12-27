pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// One search per version on the selected input, over the same seconds. Each
// keeps its own scale: a search is scored by its own profile's weights, so
// two curves on one axis would compare numbers that mean different things.
ListView {
    id: lanes
    required property AppController app
    required property var report
    required property string selectedRun
    signal selectRun(string run)
    signal inspect(string model, string run, var point)
    readonly property var cells: (report?.cells ?? []).concat(report?.final?.cells ?? [])
    readonly property var focused: cells.find(c => c.samples.some(s => s.run_id === selectedRun)) ?? null
    readonly property var chosen: focused?.samples.find(s => s.run_id === selectedRun) ?? null
    // The same repeat of every version, as the paired differences are taken.
    readonly property var rows: !focused ? [] : cells.filter(c => c.dataset_id === focused.dataset_id).map(c => ({
        cell: c, sample: c.column === focused.column ? chosen : c.samples.find(s => s.repeat === chosen.repeat) ?? null
    })).filter(r => !!r.sample)
    readonly property real longest: rows.reduce((most, r) => Math.max(most, r.sample.elapsed_ms ?? 0), 0)
    property var traces: ({})
    property int serial: 0
    onRowsChanged: {
        for (const row of rows) {
            if (traces[row.sample.run_id]?.status === row.sample.status) continue
            app.workbench("lane:" + (++serial), "workbench.run", JSON.stringify({run: row.sample.run_id, max_matches: 0}))
        }
    }
    Connections {
        target: lanes.app
        function onWorkbenchReply(tag: string, text: string) {
            if (!tag.startsWith("lane:")) return
            const reply = JSON.parse(text)
            if (!reply.ok) return
            const next = Object.assign({}, lanes.traces)
            next[reply.run.id] = {status: reply.run.status, points: reply.run.points ?? []}
            lanes.traces = next
        }
    }
    clip: true
    spacing: Theme.space(2)
    boundsBehavior: Flickable.StopAtBounds
    ScrollBar.vertical: ScrollBar {}
    model: rows
    delegate: RowLayout {
        id: lane
        required property var modelData
        readonly property var sample: modelData.sample
        readonly property var points: lanes.traces[sample.run_id]?.points ?? []
        width: lanes.width - Theme.space(3)
        spacing: Theme.space(3)
        AbstractButton {
            id: heading
            Layout.preferredWidth: Math.min(256, Math.floor(lanes.width * 0.33)) - Theme.space(3)
            Layout.fillHeight: true
            hoverEnabled: true
            Accessible.name: qsTr("Select %1").arg(title.text)
            onClicked: lanes.selectRun(lane.sample.run_id)
            Keys.onReturnPressed: click()
            background: Rectangle {
                color: heading.hovered ? Theme.hover : "transparent"
                border.color: heading.visualFocus ? Theme.mint : "transparent"
                Rectangle { visible: lane.sample.run_id === lanes.selectedRun; width: 2; height: parent.height; color: Theme.seriesColor(lane.modelData.cell.column) }
            }
            contentItem: ColumnLayout {
                spacing: 2
                Text {
                    id: title
                    Layout.fillWidth: true
                    Layout.leftMargin: Theme.space(3)
                    color: Theme.seriesColor(lane.modelData.cell.column)
                    font.pixelSize: Theme.sizeUi
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                    textFormat: Text.PlainText
                    text: lanes.report?.profile_names[lane.modelData.cell.profile_id] ?? lane.modelData.cell.profile_id
                }
                Meta { Layout.leftMargin: Theme.space(3); visible: lane.modelData.cell.runs > 1; text: qsTr("Repeat %1 of %2").arg(lane.sample.repeat ?? 1).arg(lane.modelData.cell.runs) }
                Item { Layout.fillHeight: true }
            }
        }
        SearchTrace {
            visible: lane.points.length > 0
            Layout.fillWidth: true
            Layout.preferredHeight: Math.max(84, Math.floor(lanes.height / Math.max(1, lanes.count)) - lanes.spacing)
            points: lane.points
            elapsedMs: lanes.longest
            firstFeasibleMs: lane.sample.search?.first_feasible_ms ?? -1
            monoFamily: lanes.app.monoFamily
            interactive: true
            onInspect: point => lanes.inspect(lane.modelData.cell.version.model, lane.sample.run_id, point)
        }
        Meta {
            visible: !lane.points.length
            Layout.fillWidth: true
            Layout.preferredHeight: 48
            verticalAlignment: Text.AlignVCenter
            text: lane.sample.status === "completed" ? qsTr("Score history not measured") : lane.sample.status
        }
    }
}
