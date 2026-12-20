import QtQuick

// A digest's face: a mirrored 5x5 glyph derived from its first hex digits.
// The same bytes always draw the same mark, so "same plan" is seen, not read.
Item {
    id: sigil
    property string digest: "0"
    property color ink: Kit.mint
    property int cell: 3
    implicitWidth: cell * 5 + 2
    implicitHeight: cell * 5 + 2
    readonly property var bits: {
        const out = []
        for (let i = 0; i < 15; ++i) {
            const c = parseInt(digest.charAt(i % digest.length), 16) || 0
            out.push(((c >> (i % 4)) & 1) === 1)
        }
        return out
    }
    Rectangle { anchors.fill: parent; color: "transparent"; border.color: Qt.rgba(sigil.ink.r, sigil.ink.g, sigil.ink.b, 0.35); border.width: 1 }
    Repeater {
        model: 25
        Rectangle {
            required property int index
            readonly property int row: Math.floor(index / 5)
            readonly property int col: index % 5
            readonly property int fold: col < 3 ? col : 4 - col
            x: 1 + col * sigil.cell; y: 1 + row * sigil.cell
            width: sigil.cell; height: sigil.cell
            color: sigil.ink
            visible: sigil.bits[row * 3 + fold]
        }
    }
}
