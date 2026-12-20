pragma ComponentBehavior: Bound
import QtQuick
import ai.solverforge.studio

// A shortcut as the keyboard prints it: each key a hairline cap in mono.
// "Ctrl+E" is two caps pressed together; "G, H" is two strokes in turn, set
// further apart.
Row {
    id: keys

    /// A sequence as the keymap stores it ("Ctrl+E", "G, H", "/").
    property string sequence: ""
    property color ink: Theme.faint

    readonly property var strokes: Theme.keyText(sequence).split(", ").filter(s => s.length > 0)
        .map(s => s.length > 1 && s.includes("+") ? s.split("+").filter(k => k.length > 0) : [s])

    spacing: Theme.space(2)
    Accessible.ignored: true

    Repeater {
        model: keys.strokes
        Row {
            id: stroke
            required property var modelData
            spacing: 2
            Repeater {
                model: stroke.modelData
                Rectangle {
                    id: cap
                    required property string modelData
                    width: Math.max(height, glyph.implicitWidth + 8)
                    height: 18
                    radius: 3
                    color: "transparent"
                    border.color: Theme.separator
                    Text {
                        id: glyph
                        anchors.centerIn: parent
                        anchors.verticalCenterOffset: -0.5
                        text: cap.modelData
                        color: keys.ink
                        font.family: "JetBrains Mono"
                        font.pixelSize: Theme.sizeMeta
                        textFormat: Text.PlainText
                    }
                }
            }
        }
    }
}
