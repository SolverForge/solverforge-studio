pragma Singleton
import QtQuick

// The shipping Theme tokens, exactly. Nothing is added.
QtObject {
    readonly property color canvas: "#141619"
    readonly property color rail: "#101215"
    readonly property color surface: "#1B1E22"
    readonly property color raised: "#22262B"
    readonly property color hover: "#262A30"
    readonly property color separator: "#30353B"
    readonly property color text: "#E9EDF1"
    readonly property color muted: "#A6B0BB"
    readonly property color faint: "#929DAA"
    readonly property color mint: "#71DFBE"
    readonly property color mintInk: "#0E1A16"
    readonly property color amber: "#FFBC64"
    readonly property color coral: "#FF817D"
    readonly property color blue: "#8FB7FF"
    readonly property string sans: "Mona Sans"
    readonly property string mono: "JetBrains Mono"
    readonly property string math: "STIX Two Math"
    // Theme.qml scale: meta 12 · ui 14 · body 15 · title 18 · hero 24.
    readonly property int sizeMeta: 12
    readonly property int sizeUi: 14
    readonly property int sizeBody: 15
    readonly property int sizeTitle: 18
    readonly property int sizeHero: 24
}
