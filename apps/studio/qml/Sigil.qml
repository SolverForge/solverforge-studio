pragma ComponentBehavior: Bound
import QtQuick
import ai.solverforge.studio

// The face of a digest: a mirrored 5×5 mark from its first hex digits, so
// the same plan, revision or build is recognised by shape in every view.
// It never replaces the digest text beside it.
Item {
    id: sigil

    property string digest: ""
    property color ink: Theme.muted
    property int cell: 3

    readonly property var bits: {
        const hex = digest.replace(/^[a-z]+-/, "").replace(/[^0-9a-fA-F]/g, "")
        const out = []
        for (let i = 0; i < 15; ++i) {
            const nibble = hex.length ? parseInt(hex.charAt(i % hex.length), 16) : 0
            out.push(((nibble >> (i % 4)) & 1) === 1)
        }
        return out
    }

    implicitWidth: cell * 5 + 2
    implicitHeight: cell * 5 + 2
    visible: digest.length > 0
    Accessible.ignored: true

    Rectangle {
        anchors.fill: parent
        border.color: Theme.separator
        border.width: 1
        color: "transparent"
    }

    Repeater {
        model: 25
        Rectangle {
            required property int index
            readonly property int row: Math.floor(index / 5)
            readonly property int column: index % 5
            readonly property int fold: column < 3 ? column : 4 - column
            x: 1 + column * sigil.cell
            y: 1 + row * sigil.cell
            width: sigil.cell
            height: sigil.cell
            color: sigil.ink
            visible: sigil.bits[row * 3 + fold]
        }
    }
}
