pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

ColumnLayout {
    id: pane
    required property var report
    signal inspect(string run)
    readonly property var solves: report?.solves ?? []
    readonly property var metric: report?.kpis?.[choice.currentIndex]
    readonly property var samples: metric?.points ?? []
    property int cursor: samples.length - 1
    onSamplesChanged: cursor = samples.length - 1
    spacing: Theme.space(3)
    Heading { text: qsTr("Trends") }
    Caption {
        text: !pane.report ? qsTr("Loading…") : !pane.solves.length ? qsTr("No finished solves yet.")
              : (pane.solves.length === 1 ? qsTr("1 solve") : qsTr("%1 solves").arg(pane.solves.length))
                + qsTr("  ·  %1% feasible").arg((100 * pane.report.feasible_share).toFixed(1))
    }
    Caption {
        Layout.fillWidth: true
        visible: pane.solves.length > 1 && !pane.report?.same_basis
        wrapMode: Text.Wrap
        elide: Text.ElideNone
        text: qsTr("Side by side · Inputs, builds or scoring differ, or their history is incomplete.")
    }
    RowLayout {
        visible: choice.count > 0
        ComboBox {
            id: choice
            Layout.fillWidth: true
            Accessible.name: qsTr("Metric")
            model: pane.report?.kpis ?? []
            textRole: "label"
        }
        Meta { text: pane.cursor < 0 ? "" : (pane.samples[pane.cursor]?.[1] ?? "") + " " + (pane.metric?.unit ?? "") }
    }
    Canvas {
        id: plot
        Layout.fillWidth: true
        Layout.preferredHeight: 160
        visible: pane.samples.length > 0
        activeFocusOnTab: true
        Accessible.name: qsTr("%1 by solve, oldest first. Arrow keys select, Enter opens the run.").arg(pane.metric?.label ?? "")
        property var points: pane.samples
        property int selected: pane.cursor
        onSelectedChanged: requestPaint()
        onPointsChanged: requestPaint()
        onActiveFocusChanged: requestPaint()
        Keys.onLeftPressed: pane.cursor = Math.max(0, pane.cursor - 1)
        Keys.onRightPressed: pane.cursor = Math.min(points.length - 1, pane.cursor + 1)
        Keys.onReturnPressed: if (points[selected]) pane.inspect(points[selected][2])
        TapHandler {
            onTapped: eventPoint => {
                plot.forceActiveFocus()
                pane.cursor = Math.round(Math.max(0, Math.min(1, (eventPoint.position.x - 8) / Math.max(1, plot.width - 16))) * (plot.points.length - 1))
            }
        }
        onPaint: {
            const ctx = getContext("2d")
            ctx.reset()
            if (!points.length) return
            let low = points[0][1], high = low
            for (const point of points) {
                low = Math.min(low, point[1])
                high = Math.max(high, point[1])
            }
            ctx.strokeStyle = activeFocus ? Theme.mint : Theme.separator
            ctx.strokeRect(0.5, 0.5, width - 1, height - 1)
            ctx.strokeStyle = Theme.mint
            ctx.lineWidth = 2
            ctx.beginPath()
            points.forEach((point, i) => {
                const x = points.length === 1 ? width / 2 : 8 + (width - 16) * i / (points.length - 1)
                const y = high === low ? height / 2 : 8 + (height - 16) * (high - point[1]) / (high - low)
                if (i === 0 || !pane.report?.same_basis) ctx.moveTo(x, y)
                else ctx.lineTo(x, y)
                ctx.fillStyle = i === selected ? Theme.coral : Theme.mint
                const r = i === selected ? 5 : 2
                ctx.fillRect(x - r, y - r, r * 2, r * 2)
            })
            ctx.stroke()
        }
    }
    StudioButton {
        visible: pane.cursor >= 0
        text: qsTr("Open selected solve · %1").arg(Theme.when(pane.samples[pane.cursor]?.[0] ?? ""))
        onClicked: pane.inspect(pane.samples[pane.cursor][2])
    }
    ListView {
        Layout.fillWidth: true
        Layout.preferredHeight: Math.min(360, count * 44)
        clip: true
        model: pane.solves.slice().reverse()
        ScrollBar.vertical: ScrollBar {}
        delegate: RowLayout {
            id: entry
            required property var modelData
            width: ListView.view.width - Theme.space(4)
            height: 44
            Meta { text: Theme.when(entry.modelData.finished_at) }
            ColumnLayout {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                spacing: 0
                Caption { Layout.fillWidth: true; text: entry.modelData.dataset + " · " + (entry.modelData.profile ?? "") }
                Meta { Layout.fillWidth: true; text: qsTr("Input r%1 · Profile v%2 · Build %3").arg(entry.modelData.revision_number ?? "?").arg(entry.modelData.profile_revision ?? "?").arg(entry.modelData.build_digest?.slice(0, 10) ?? "?") }
            }
            ScoreReadout { value: entry.modelData.score; pixelSize: Theme.sizeMeta; ink: entry.modelData.feasible ? Theme.mint : Theme.coral }
            StudioButton { text: qsTr("Inspect"); onClicked: pane.inspect(entry.modelData.run_id) }
        }
    }
}
