pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import ai.solverforge.studio

// A SolverForge score ("0hard/-2medium/-353495soft") as aligned levels:
// the number in mono, its level marked beside it, zero levels quiet and a
// negative levels in their web colors. Anything that is not a score shows as given.
RowLayout {
    id: score

    property string value: ""
    property int pixelSize: Theme.sizeUi
    property bool difference: false
    property color ink: Theme.text

    readonly property var levels: {
        const parts = value.split("/").map(p => /^([+-]?[0-9]+(?:\.[0-9]+)?)([a-zA-Z]+)$/.exec(p.trim()))
        return parts.length && parts.every(Boolean) ? parts.map(m => ({ amount: m[1], level: m[2] })) : []
    }

    spacing: Theme.space(3)
    Accessible.role: Accessible.StaticText
    Accessible.name: value

    Text {
        visible: score.levels.length === 0
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        elide: Text.ElideRight
        color: score.ink
        font.family: "JetBrains Mono"
        font.pixelSize: score.pixelSize
        text: score.value
        textFormat: Text.PlainText
    }
    Repeater {
        model: score.levels
        RowLayout {
            id: level
            required property var modelData
            spacing: Theme.space(1)
            ScoreLevel { tier: level.modelData.level; amount: level.modelData.amount; size: Math.max(18, score.pixelSize + 4) }
            Text {
                objectName: "amount-" + level.modelData.level
                Layout.minimumWidth: Math.max(implicitWidth, score.pixelSize * 1.8)
                horizontalAlignment: Text.AlignRight
                color: Theme.scoreColor(level.modelData.level, text, score.difference, score.ink)
                font.family: "JetBrains Mono"
                font.pixelSize: score.pixelSize
                text: level.modelData.amount
                textFormat: Text.PlainText
            }
        }
    }
}
