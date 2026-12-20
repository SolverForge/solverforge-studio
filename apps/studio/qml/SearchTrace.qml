pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// Reports give the curve its shape. Only persisted plans are selectable.
Rectangle {
    id: trace
    required property var points
    required property string monoFamily
    property bool interactive: false
    property int selectedMs: -1
    property var displayedPoint: null
    signal inspect(var point)
    readonly property var saved: points.filter(p => p.saved)
    property real firstFeasibleMs: -1
    property real elapsedMs: 0
    readonly property real duration: Math.max(elapsedMs, points[points.length - 1]?.elapsed_ms ?? 0)
    readonly property bool measured: firstFeasibleMs >= 0 && firstFeasibleMs <= duration
    readonly property string feasibility: measured ? qsTr("Feasible by %1").arg(seconds(firstFeasibleMs)) : ""
    readonly property var levels: series(points)
    readonly property var cursor: selectedMs < 0 ? points[points.length - 1]
        : saved.find(p => p.elapsed_ms === selectedMs && (!displayedPoint || p.score === displayedPoint.score)) ?? displayedPoint
    readonly property bool canSeek: interactive && saved.length > 0
    readonly property int scoresOnly: points.length - saved.length
    readonly property string coverage: !saved.length ? qsTr("Scores only")
        : scoresOnly ? qsTr("%1 saved · %2 scores only").arg(saved.length).arg(scoresOnly) : qsTr("%1 saved").arg(saved.length)
    implicitHeight: Math.max(110, levels.length * 28 + 22)
    color: Theme.canvas
    radius: Theme.radius
    border.color: activeFocus ? Theme.mint : Theme.separator
    activeFocusOnTab: canSeek
    Accessible.role: canSeek ? Accessible.Slider : Accessible.Chart
    readonly property string reached: cursor?.target_ms == null ? "" : qsTr("Reached by %1").arg(seconds(cursor.target_ms))
    Accessible.name: [qsTr("Convergence"), coverage, cursor?.score, reached, feasibility].filter(Boolean).join(" · ")
    Accessible.onIncreaseAction: move(1)
    Accessible.onDecreaseAction: move(-1)
    Keys.onLeftPressed: move(-1)
    Keys.onRightPressed: move(1)
    Keys.onPressed: event => {
        if (canSeek && (event.key === Qt.Key_Home || event.key === Qt.Key_End)) {
            inspect(saved[event.key === Qt.Key_Home ? 0 : saved.length - 1])
            event.accepted = true
        }
    }

    function move(step: int) {
        if (!canSeek) return
        const i = selectedMs < 0 ? saved.length : saved.findIndex(p => p.elapsed_ms === selectedMs)
        inspect(saved[Math.max(0, Math.min(saved.length - 1, i + step))])
    }
    function reportAt(samples: var, ms: real): int {
        let lo = 0, hi = samples.length
        while (lo < hi) {
            const mid = Math.floor((lo + hi) / 2)
            if (samples[mid].elapsed_ms <= ms) lo = mid + 1
            else hi = mid
        }
        return lo - 1
    }
    // Keep each pixel's entry, extrema and exit in time order.
    function vertices(ys: var, pixels: int): var {
        if (pixels <= 0 || ys.length <= pixels * 4) return null
        const result = []
        const scale = pixels / Math.max(1, duration)
        for (let first = 0; first < ys.length;) {
            const bucket = Math.floor(points[first].elapsed_ms * scale)
            let low = first, high = first, next = first + 1
            while (next < ys.length && Math.floor(points[next].elapsed_ms * scale) === bucket) {
                if (ys[next] < ys[low]) low = next
                if (ys[next] > ys[high]) high = next
                ++next
            }
            result.push(first)
            for (const index of [Math.min(low, high), Math.max(low, high), next - 1])
                if (result[result.length - 1] !== index) result.push(index)
            first = next
        }
        return result
    }
    function series(samples: var): var {
        if (!samples.length) return []
        const parts = samples.map(p => p.score.split("/"))
        return parts[0].map((s, i) => {
            const name = s.replace(/^[-+\d.]+/, "") || qsTr("score")
            const ys = parts.map(row => parseFloat(row[i]))
            let low = ys[0], high = ys[0]
            for (const y of ys) { low = Math.min(low, y); high = Math.max(high, y) }
            return {name, ys, low, high}
        })
    }
    function seconds(ms: real): string { return (ms / 1000).toFixed(3) + " s" }
    RowLayout {
        anchors.fill: parent
        anchors.margins: 10
        spacing: 16
        ColumnLayout {
            Layout.preferredWidth: 134
            spacing: 3
            Meta { color: Theme.muted; text: trace.selectedMs >= 0 ? qsTr("Saved plan") : qsTr("Search history") }
            Caption { font.family: trace.monoFamily; text: trace.seconds(trace.cursor?.elapsed_ms ?? 0) }
            Meta { visible: !!text; text: trace.reached; color: Theme.mint }
            Meta { visible: trace.measured; text: trace.feasibility; color: Theme.mint }
            Meta { color: Theme.muted; text: trace.coverage }
        }
        ColumnLayout {
            Layout.fillHeight: true
            spacing: 0
            Repeater {
                model: trace.levels
                delegate: RowLayout {
                    id: level
                    required property var modelData
                    required property int index
                    Layout.fillHeight: true
                    readonly property string raw: trace.cursor?.score.split("/")[index] ?? ""
                    readonly property color ink: modelData.name === "hard" && parseFloat(raw) < 0 ? Theme.coral : modelData.name === "medium" ? Theme.amber : Theme.mint
                    Meta { Layout.preferredWidth: 64; color: Theme.muted; text: level.modelData.name }
                    Caption { Layout.preferredWidth: 100; horizontalAlignment: Text.AlignRight; font.family: trace.monoFamily; color: level.ink; text: level.raw.replace(/[a-zA-Z]+$/, "") }
                }
            }
        }
        Canvas {
            id: plot
            objectName: "convergencePlot"
            Layout.topMargin: trace.measured ? 14 : 0
            // A feasible incumbent has been observed from this instant onward.
            // This is the solver's history, independent of the final judge.
            Rectangle {
                id: track
                visible: trace.measured
                x: 4; y: -12; height: 5; width: Math.max(0, plot.width - 8)
                color: Theme.separator
                Rectangle {
                    objectName: "feasibleInterval"
                    x: trace.measured ? track.width * trace.firstFeasibleMs / Math.max(1, trace.duration) : 0
                    width: track.width - x; height: track.height
                    color: Theme.mint
                    Rectangle { x: -1; y: -2; width: 2; height: 9; color: Theme.text }
                }
            }
            Layout.fillWidth: true
            Layout.fillHeight: true
            readonly property var dataRows: trace.levels
            readonly property int selection: trace.selectedMs
            readonly property real span: trace.duration
            onSpanChanged: requestPaint()
            readonly property var samples: dataRows.map(row => trace.vertices(row.ys, Math.floor(width - 8)))
            onSamplesChanged: requestPaint()
            onSelectionChanged: requestPaint()
            onVisibleChanged: if (visible) requestPaint()
            function at(ms: real): real { return 4 + (width - 8) * ms / Math.max(1, trace.duration) }
            onPaint: {
                const ctx = getContext("2d")
                ctx.reset()
                if (!dataRows.length) return
                const h = height / dataRows.length
                ctx.lineWidth = 1
                ctx.strokeStyle = Theme.separator
                ctx.beginPath()
                for (const p of trace.saved) {
                    const x = at(p.elapsed_ms)
                    ctx.moveTo(x, 0); ctx.lineTo(x, height)
                }
                ctx.stroke()
                dataRows.forEach((row, i) => {
                    if (!isFinite(row.low) || !isFinite(row.high)) return
                    ctx.strokeStyle = row.name === "hard" ? Theme.coral : row.name === "medium" ? Theme.amber : Theme.mint
                    ctx.lineWidth = 1.6
                    ctx.beginPath()
                    let prev = 0
                    const indices = samples[i]
                    const count = indices ? indices.length : row.ys.length
                    for (let k = 0; k < count; ++k) {
                        const j = indices ? indices[k] : k
                        const p = trace.points[j]
                        const x = at(p.elapsed_ms)
                        const y = i * h + 4 + (h - 8) * (row.high === row.low ? 0.5 : (row.high - row.ys[j]) / (row.high - row.low))
                        if (j === 0) ctx.moveTo(x, y)
                        else { ctx.lineTo(x, prev); ctx.lineTo(x, y) }
                        prev = y
                    }
                    ctx.stroke()
                })
                ctx.fillStyle = Theme.text
                for (const p of trace.saved) ctx.fillRect(at(p.elapsed_ms) - 2, height - 4, 4, 4)
                ctx.fillRect(at(selection < 0 ? trace.duration : selection) - 1, 0, 2, height)
            }
            MouseArea {
                id: scrub
                anchors.fill: parent
                enabled: trace.interactive
                cursorShape: trace.canSeek ? Qt.PointingHandCursor : Qt.ArrowCursor
                hoverEnabled: true
                preventStealing: true
                readonly property real timeMs: Math.max(0, Math.min(1, (mouseX - 4) / Math.max(1, width - 8))) * trace.duration
                readonly property var report: containsMouse ? trace.points[trace.reportAt(trace.points, timeMs)] : null
                readonly property var candidate: containsMouse ? trace.saved[trace.reportAt(trace.saved, timeMs)] : null
                ToolTip.visible: containsMouse && !pressed && !!report && !report.saved
                ToolTip.delay: 300
                ToolTip.text: !report || report.saved ? "" : qsTr("%1 · %2 · score only").arg(trace.seconds(report.elapsed_ms)).arg(report.score)
                    + (candidate ? qsTr("\nReplay shows the plan saved at %1.").arg(trace.seconds(candidate.elapsed_ms)) : qsTr("\nNo plan saved yet."))
                function seek(x: real) {
                    if (!trace.canSeek) return
                    const ms = (x - 4) / Math.max(1, width - 8) * trace.duration
                    const target = trace.saved[Math.max(0, trace.reportAt(trace.saved, ms))]
                    if (target && lastTarget !== target.elapsed_ms) {
                        lastTarget = target.elapsed_ms
                        trace.inspect(target)
                    }
                }
                property int lastTarget: -1
                onPressed: mouse => { trace.forceActiveFocus(); lastTarget = -1; seek(mouse.x) }
                onPositionChanged: mouse => { if (pressed) seek(mouse.x) }
            }
        }
    }
}
