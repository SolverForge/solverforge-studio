pragma Singleton

import QtQuick

// Studio tokens (PLAN §8). Graphite surfaces, one accent, 4px spacing scale,
// square structural panels, 5px radius on controls only.
QtObject {
    readonly property color canvas: "#141619"
    readonly property color rail: "#101215"
    readonly property color surface: "#1B1E22"
    readonly property color raised: "#22262B"
    readonly property color hover: "#262A30"
    readonly property color separator: "#30353B"
    readonly property color text: "#E9EDF1"
    readonly property color muted: "#A6B0BB"
    readonly property color faint: "#6F7883"
    readonly property color mint: "#71DFBE"
    readonly property color mintInk: "#0E1A16"
    readonly property color amber: "#FFBC64"
    readonly property color coral: "#FF817D"
    readonly property color blue: "#8FB7FF"
    // The Serio falls wallpaper shows through a graphite veil; the rail is
    // frosted glass over the same picture.
    readonly property real veil: 0.9
    readonly property real glass: 0.78
    readonly property int radius: 5
    readonly property int sizeMeta: 12
    readonly property int sizeUi: 14
    readonly property int sizeBody: 15
    readonly property int sizeTitle: 18
    readonly property int sizeHero: 24

    function space(n) {
        return 4 * n
    }

    /// A service timestamp (Unix seconds) as people read it: "13 Dec 06:45".
    function when(seconds: var): string {
        return seconds ? Qt.formatDateTime(new Date(seconds * 1000), "d MMM hh:mm") : ""
    }
}
