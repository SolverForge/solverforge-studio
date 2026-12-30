pragma Singleton

import QtQuick

// Studio tokens. Graphite surfaces, one accent, 4px spacing scale,
// square structural panels, 5px radius on controls only.
QtObject {
    property var desktop: null
    readonly property color canvas: "#141619"
    readonly property color rail: "#101215"
    readonly property color surface: "#1B1E22"
    readonly property color raised: "#22262B"
    readonly property color hover: "#262A30"
    readonly property color separator: "#30353B"
    /// A separator one step lighter: the edge of a control under the pointer.
    readonly property color edge: "#454B53"
    readonly property color text: "#E9EDF1"
    readonly property color muted: "#A6B0BB"
    readonly property color faint: "#929DAA"
    readonly property color mint: "#71DFBE"
    readonly property color mintInk: "#0E1A16"
    readonly property color amber: "#FFBC64"
    readonly property color coral: "#FF817D"
    readonly property color blue: "#8FB7FF"
    // The accents sit at OKLCH hues 23 (coral), 72 (amber), 172 (mint) and
    // 262 (blue): two near-complementary pairs at one lightness band. A new
    // colour exists only for a function and is taken from the same wheel.
    // Held out fills the widest gap, blue → coral: oklch(.78 .12 318).
    readonly property color heldOut: "#D79FE9"
    /// Categorical series (vehicles, routes, versions): eight hues at
    /// L .80 C .12 on the same wheel. Past eight, repeat with a dash pattern.
    readonly property var series: ["#5ED7B5", "#EDB161", "#93BEFF", "#FF9E99",
                                   "#B1CA70", "#DEA5F0", "#4ED0F0", "#F99DC6"]
    function scoreColor(level: string, amount: string, difference: bool, ink: color): color {
        const value = Number(amount)
        if (value === 0) return muted
        if (difference || !(value < 0)) return ink
        return levelColor(level.toLowerCase())
    }

    function levelColor(level: string): color {
        // SolverForge UI: constraint dots use red-500 and amber-400.
        // Medium has no dedicated score token; use priority-medium (amber-500).
        return level === "hard" ? "#ef4444" : level === "medium" ? "#f59e0b" : level === "soft" ? "#fbbf24" : muted
    }
    function seriesColor(i: int): color {
        return series[((i % series.length) + series.length) % series.length]
    }
    readonly property string math: "STIX Two Math"
    // The Serio falls wallpaper shows through a graphite veil; the rail is
    // frosted glass over the same picture.
    readonly property real veil: 0.93
    readonly property real glass: 0.78
    readonly property int radius: 5
    readonly property int headerHeight: 56
    /// Settings → Appearance → Text size; every font size follows it.
    property real textScale: 1
    readonly property int sizeMeta: Math.round(12 * textScale)
    readonly property int sizeUi: Math.round(14 * textScale)
    readonly property int sizeBody: Math.round(15 * textScale)
    readonly property int sizeTitle: Math.round(18 * textScale)
    readonly property int sizeHero: Math.round(24 * textScale)
    /// Display equations, in STIX Two Math; inline ones use sizeTitle.
    readonly property int sizeMath: Math.round(32 * textScale)

    /// The one in-place motion: a change of state eases over this many
    /// milliseconds on OutCubic; Settings → Reduce motion makes it instant.
    readonly property int motion: desktop?.reduceMotion ? 0 : 140

    /// 1 comfortable, 0.75 compact (Settings → Appearance).
    property real density: 1

    /// Height of every single-line control: buttons, fields, combo boxes.
    /// Larger text gets taller controls, so a label never touches its edge.
    readonly property int control: Math.round((density < 1 ? 28 : 32) * Math.max(1, textScale))

    function space(n) {
        return Math.round(4 * n * density)
    }

    /// A key sequence as this platform writes it: Qt's Ctrl is ⌘ on macOS.
    function keyText(sequence: string): string {
        if (Qt.platform.os !== "osx")
            return sequence
        return sequence.replace(/Ctrl\+/g, "⌘").replace(/Meta\+/g, "⌃").replace(/Alt\+/g, "⌥").replace(/Shift\+/g, "⇧")
    }

    /// Whether a key press asks for the record's menu, on any platform.
    function asksForMenu(event: var): bool {
        return event.key === Qt.Key_Menu || (event.key === Qt.Key_F10 && !!(event.modifiers & Qt.ShiftModifier))
    }

    function actorLabel(actor: var): string {
        switch (actor) {
        case "ui": return qsTr("Desktop")
        case "cli": return qsTr("Terminal")
        case "mcp:hermes": return qsTr("Hermes")
        default: return qsTr("Unknown")
        }
    }

    /// A service timestamp (Unix seconds) as people read it: "13 Dec 06:45".
    function when(seconds: var): string {
        return seconds ? Qt.formatDateTime(new Date(seconds * 1000), "d MMM hh:mm") : ""
    }
}
