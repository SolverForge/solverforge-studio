pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// One indicator across a model's finished solves, oldest first, over the
// solves themselves. The chart and the table share one selection. Points are
// joined only when every solve had the same input, build and scoring.
ColumnLayout {
    id: pane
    required property var report
    signal inspect(string run)
    readonly property var solves: report?.solves ?? []
    readonly property var metric: report?.kpis?.[choice.currentIndex]
    readonly property var samples: metric?.points ?? []
    readonly property int cursor: samples.findIndex(p => p[2] === table.selected)
    readonly property var outcomes: solves.reduce((all, s) => { all[s.run_id] = s.feasible; return all }, {})
    function step(by: int) {
        const next = samples[Math.max(0, Math.min(samples.length - 1, cursor < 0 ? samples.length - 1 : cursor + by))]
        if (next) table.selected = next[2]
    }
    spacing: 0

    RowLayout {
        Layout.fillWidth: true
        Layout.margins: Theme.space(3)
        spacing: Theme.space(3)
        ComboBox {
            id: choice
            visible: count > 0
            Layout.preferredWidth: 300
            Accessible.name: qsTr("Indicator")
            model: pane.report?.kpis ?? []
            textRole: "label"
        }
        Text {
            visible: pane.cursor >= 0
            color: Theme.text
            font.family: "JetBrains Mono"
            font.pixelSize: Theme.sizeUi
            text: (pane.samples[pane.cursor]?.[1] ?? "") + " " + (pane.metric?.unit ?? "")
        }
        Item { Layout.fillWidth: true }
        Caption {
            text: !pane.report ? "" : !pane.solves.length ? qsTr("No finished solves") : [pane.solves.length === 1 ? qsTr("1 solve") : qsTr("%1 solves").arg(pane.solves.length),
                qsTr("%1% feasible").arg(Math.round(1000 * pane.report.feasible_share) / 10)].join("  ·  ")
        }
    }
    Canvas {
        id: plot
        Layout.fillWidth: true
        Layout.preferredHeight: Math.max(140, pane.height * 0.34)
        Layout.leftMargin: Theme.space(3)
        Layout.rightMargin: Theme.space(3)
        Layout.bottomMargin: Theme.space(3)
        visible: pane.samples.length > 0
        activeFocusOnTab: true
        Accessible.name: qsTr("%1 by solve, oldest first. Arrow keys select, Enter opens the run.").arg(pane.metric?.label ?? "")
        property var points: pane.samples
        property int selected: pane.cursor
        onSelectedChanged: requestPaint()
        onPointsChanged: requestPaint()
        onActiveFocusChanged: requestPaint()
        Keys.onLeftPressed: pane.step(-1)
        Keys.onRightPressed: pane.step(1)
        Keys.onReturnPressed: if (points[selected]) pane.inspect(points[selected][2])
        TapHandler {
            onTapped: eventPoint => {
                plot.forceActiveFocus()
                const near = Math.round(Math.max(0, Math.min(1, (eventPoint.position.x - 8) / Math.max(1, plot.width - 16))) * (plot.points.length - 1))
                table.selected = plot.points[near][2]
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
            let marker = null
            ctx.beginPath()
            points.forEach((point, i) => {
                const x = points.length === 1 ? width / 2 : 8 + (width - 16) * i / (points.length - 1)
                const y = high === low ? height / 2 : 8 + (height - 16) * (high - point[1]) / (high - low)
                if (i === 0 || !pane.report?.same_basis) ctx.moveTo(x, y)
                else ctx.lineTo(x, y)
                ctx.fillStyle = pane.outcomes[point[2]] ? Theme.mint : Theme.coral
                ctx.fillRect(x - 2.5, y - 2.5, 5, 5)
                if (i === selected) marker = {x, y}
            })
            ctx.stroke()
            if (!marker) return
            ctx.strokeStyle = Theme.text
            ctx.lineWidth = 1
            ctx.strokeRect(Math.round(marker.x) - 5.5, Math.round(marker.y) - 5.5, 11, 11)
        }
    }
    RecordTable {
        id: table
        Layout.fillWidth: true
        Layout.fillHeight: true
        name: qsTr("Solves")
        actions: [{text: qsTr("Open run"), icon: "maximize-2", sequence: "Return", run: () => table.activated(table.row)},
                  {text: qsTr("Copy ID"), icon: "copy", sequence: "Ctrl+C", run: () => Theme.desktop.copyText(table.row.id)}]
        columns: [
            {key: "status", title: "", width: 40, kind: "state"},
            {key: "dataset", title: qsTr("Input"), width: 170, fill: true},
            {key: "profile", title: qsTr("Profile"), width: 180, quiet: true, above: 830},
            {key: "build_digest", title: qsTr("Build"), width: 130, kind: "digest", above: 1100},
            {key: "value", title: pane.metric?.label ?? "", width: 150, end: true, mono: true, sort: r => r.kpis?.[pane.metric?.id] ?? 0},
            {key: "score", title: qsTr("Score"), width: 270, kind: "score"},
            {key: "finished", title: qsTr("Finished"), width: 130, end: true, quiet: true, above: 965, sort: r => Number(r.finished_at ?? 0)}
        ]
        order: "finished"
        rows: pane.solves.map(s => Object.assign({}, s, {
            id: s.run_id,
            status: "completed",
            profile: s.profile ?? qsTr("Deleted profile"),
            value: s.kpis?.[pane.metric?.id] ?? "—",
            finished: Theme.when(s.finished_at),
            tails: {dataset: s.revision_number ? "r" + s.revision_number : "", profile: s.profile_revision ? "v" + s.profile_revision : ""}
        }))
        onActivated: record => pane.inspect(record.id)
    }
}
