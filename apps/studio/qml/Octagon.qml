pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Shapes
import ai.solverforge.studio

// The SolverForge mark as a run's state. While it solves, the outline fills
// clockwise from the horns and empties the same way; how much is drawn, and
// whether it is solid, says how it ended without relying on colour.
Item {
    id: mark

    /// draft, queued, solving, completed, incomplete, failed or cancelled.
    property string status: ""
    /// true, false or null when nobody judged the plan.
    property var feasible: null
    property color track: Theme.edge
    readonly property bool turning: status === "solving"
    readonly property bool still: Theme.motion === 0
    readonly property bool solid: status === "completed" && feasible === false
    readonly property bool waiting: status === "draft" || status === "queued"
    readonly property color ink: status === "solving" ? Theme.mint
        : status === "completed" ? (feasible === true ? Theme.mint : feasible === false ? Theme.coral : Theme.blue)
        : status === "incomplete" ? Theme.amber : waiting ? Theme.muted : Theme.coral
    readonly property string label: status === "draft" ? qsTr("Not started") : status === "queued" ? qsTr("Queued")
        : status === "solving" ? qsTr("Solving") : status === "incomplete" ? qsTr("Stopped early")
        : status === "completed" ? (feasible === true ? qsTr("Feasible") : feasible === false ? qsTr("Infeasible") : qsTr("Completed"))
        : status === "cancelled" ? qsTr("Cancelled") : qsTr("Failed")
    /// 0 to 1 fills, 1 to 2 empties.
    property real phase: 0
    readonly property real head: turning ? (still ? 0.5 : Math.min(1, phase)) : waiting ? 0 : status === "completed" ? 1 : status === "incomplete" ? 0.62 : 0.3
    readonly property real tail: turning && !still ? Math.max(0, phase - 1) : 0

    // Smaller than this the corners blur and the mark reads as a circle.
    implicitWidth: 22
    implicitHeight: 22
    Accessible.role: Accessible.StaticText
    Accessible.name: label
    HoverHandler { id: hover }
    ToolTip.visible: hover.hovered
    ToolTip.delay: 400
    ToolTip.text: label

    readonly property var corners: [[32, 6], [51, 16], [56, 32], [51, 50], [32, 59], [13, 50], [8, 32], [13, 16], [32, 6]]
    readonly property var reach: {
        const at = [0]
        for (let i = 1; i < corners.length; ++i)
            at.push(at[i - 1] + Math.hypot(corners[i][0] - corners[i - 1][0], corners[i][1] - corners[i - 1][1]))
        return at
    }
    function pointAt(distance: real): point {
        let i = 1
        while (i < reach.length - 1 && reach[i] < distance) ++i
        const f = (distance - reach[i - 1]) / (reach[i] - reach[i - 1])
        return Qt.point(corners[i - 1][0] + f * (corners[i][0] - corners[i - 1][0]),
                        corners[i - 1][1] + f * (corners[i][1] - corners[i - 1][1]))
    }
    /// The outline between two fractions of its length, corners included.
    function stretch(from: real, to: real): var {
        const total = reach[reach.length - 1]
        const a = from * total
        const b = to * total
        if (b - a < 0.01) return []
        const points = [pointAt(a)]
        for (let i = 1; i < corners.length - 1; ++i)
            if (reach[i] > a && reach[i] < b) points.push(Qt.point(corners[i][0], corners[i][1]))
        points.push(pointAt(b))
        return points
    }

    SequentialAnimation {
        running: mark.turning && mark.visible && !mark.still
        loops: Animation.Infinite
        NumberAnimation { target: mark; property: "phase"; from: 0; to: 1; duration: 900; easing.type: Easing.InOutCubic }
        NumberAnimation { target: mark; property: "phase"; from: 1; to: 2; duration: 900; easing.type: Easing.InOutCubic }
    }

    Shape {
        width: 64
        height: 64
        scale: Math.min(mark.width, mark.height) / 64
        transformOrigin: Item.TopLeft
        preferredRendererType: Shape.CurveRenderer
        ShapePath {
            strokeColor: mark.waiting ? Theme.faint : mark.track
            strokeWidth: 6
            fillColor: mark.solid ? mark.ink : "transparent"
            joinStyle: ShapePath.MiterJoin
            PathSvg { path: "M32 6L51 16L56 32L51 50L32 59L13 50L8 32L13 16Z" }
        }
        ShapePath {
            strokeColor: mark.ink
            strokeWidth: 6
            fillColor: "transparent"
            capStyle: ShapePath.FlatCap
            joinStyle: ShapePath.MiterJoin
            PathPolyline { path: mark.stretch(mark.tail, mark.head) }
        }
        ShapePath {
            strokeColor: "transparent"
            fillColor: mark.waiting ? Theme.faint : mark.ink
            PathSvg { path: "M32 6L26 0L32 3L38 0Z" }
        }
    }
}
