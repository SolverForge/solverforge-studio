pragma ComponentBehavior: Bound
import QtQuick
import ai.solverforge.studio

// Four thin strips share a continuous phase around the perimeter. The center
// stays transparent, including on the software scene graph.
Item {
    id: edge
    required property bool running
    required property bool reduced
    property real phase
    property int thickness: 2
    anchors.fill: parent
    visible: running
    z: 10
    readonly property real fraction: width / Math.max(1, 2 * (width + height))
    readonly property list<color> stops: [Theme.mint, Theme.series[6], Theme.blue, Theme.heldOut, Theme.amber]
    function ink(at: real): color {
        const t = ((at + phase) % 1) * stops.length
        const i = Math.floor(t)
        const a = stops[i]
        const b = stops[(i + 1) % stops.length]
        const f = t - i
        return Qt.rgba(a.r + f * (b.r - a.r), a.g + f * (b.g - a.g), a.b + f * (b.b - a.b), 1)
    }
    NumberAnimation on phase {
        running: edge.visible && !edge.reduced
        from: 1
        to: 0
        loops: Animation.Infinite
        duration: 4200
    }
    Repeater {
        model: edge.running ? 4 : 0
        delegate: Rectangle {
            id: strip
            required property int index
            readonly property bool horizontal: index % 2 === 0
            readonly property real start: [0, edge.fraction, 0.5 + edge.fraction, 1][index]
            readonly property real span: [edge.fraction, 0.5 - edge.fraction, -edge.fraction, edge.fraction - 0.5][index]
            width: horizontal ? edge.width : edge.thickness
            height: horizontal ? edge.thickness : edge.height
            x: index === 1 ? edge.width - width : 0
            y: index === 2 ? edge.height - height : 0
            gradient: Gradient {
                orientation: strip.horizontal ? Gradient.Horizontal : Gradient.Vertical
                GradientStop { position: 0; color: edge.ink(strip.start) }
                GradientStop { position: 0.25; color: edge.ink(strip.start + 0.25 * strip.span) }
                GradientStop { position: 0.5; color: edge.ink(strip.start + 0.5 * strip.span) }
                GradientStop { position: 0.75; color: edge.ink(strip.start + 0.75 * strip.span) }
                GradientStop { position: 1; color: edge.ink(strip.start + strip.span) }
            }
        }
    }
}
