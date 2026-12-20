pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import ai.solverforge.studio

// A SolverForge score ("0hard/-2medium/-353495soft") as aligned levels:
// the number in mono, its level named beside it, zero levels quiet and a
// broken hard level in coral. Anything that is not a score shows as given.
RowLayout {
    id: score

    property string value: ""
    property int pixelSize: Theme.sizeUi

    readonly property var levels: {
        const parts = value.split("/").map(p => /^(-?[0-9]+(?:\.[0-9]+)?)([a-zA-Z]+)$/.exec(p.trim()))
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
        color: Theme.text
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
            readonly property bool zero: Number(modelData.amount) === 0
            readonly property bool broken: modelData.level === "hard" && Number(modelData.amount) < 0
            spacing: Theme.space(1)
            Text {
                color: level.broken ? Theme.coral : level.zero ? Theme.faint : Theme.text
                font.family: "JetBrains Mono"
                font.pixelSize: score.pixelSize
                text: level.modelData.amount
                textFormat: Text.PlainText
            }
            Text {
                color: Theme.faint
                font.pixelSize: Theme.sizeMeta
                text: level.modelData.level
                textFormat: Text.PlainText
            }
        }
    }
}
