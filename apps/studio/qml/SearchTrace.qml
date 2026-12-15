pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import ai.solverforge.studio

// Reports give the curve its shape. Only persisted plans are selectable.
Rectangle {
    id: trace
    required property var points
    required property string monoFamily
    property bool interactive: false
    property int selectedMs: -1
    signal inspect(var point)
    readonly property var saved: points.filter(p => p.saved)
    readonly property real duration: points[points.length - 1]?.elapsed_ms ?? 0
    readonly property var levels: series(points)
    readonly property var cursor: selectedMs < 0 ? points[points.length - 1] : saved.find(p => p.elapsed_ms === selectedMs)
    readonly property bool canSeek: interactive && saved.length > 0
    implicitHeight: Math.max(88, levels.length * 28 + 22)
    color: Theme.canvas
    radius: Theme.radius
    border.color: activeFocus ? Theme.mint : Theme.separator
    activeFocusOnTab: canSeek
    Accessible.role: canSeek ? Accessible.Slider : Accessible.Chart
    Accessible.name: qsTr("Convergence · %1 saved plans · %2").arg(saved.length).arg(cursor?.score ?? "")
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
            Meta { color: Theme.muted; text: trace.saved.length ? qsTr("%1 saved").arg(trace.saved.length) : qsTr("Scores only") }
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
            Layout.fillWidth: true
            Layout.fillHeight: true
            readonly property var dataRows: trace.levels
            readonly property int selection: trace.selectedMs
            onDataRowsChanged: requestPaint()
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
                    trace.points.forEach((p, j) => {
                        const x = at(p.elapsed_ms)
                        const y = i * h + 4 + (h - 8) * (row.high === row.low ? 0.5 : (row.high - row.ys[j]) / (row.high - row.low))
                        if (j === 0) ctx.moveTo(x, y)
                        else { ctx.lineTo(x, prev); ctx.lineTo(x, y) }
                        prev = y
                    })
                    ctx.stroke()
                })
                ctx.fillStyle = Theme.text
                for (const p of trace.saved) ctx.fillRect(at(p.elapsed_ms) - 2, height - 4, 4, 4)
                ctx.fillRect(at(selection < 0 ? trace.duration : selection) - 1, 0, 2, height)
            }
            MouseArea {
                id: scrub
                anchors.fill: parent
                enabled: trace.canSeek
                cursorShape: Qt.PointingHandCursor
                preventStealing: true
                function seek(x: real) {
                    const ms = (x - 4) / Math.max(1, width - 8) * trace.duration
                    let target = null
                    for (const p of trace.saved) {
                        if (p.elapsed_ms > ms + 0.001) break
                        target = p
                    }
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
