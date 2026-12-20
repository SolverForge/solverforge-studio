pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import ai.solverforge.studio

// A model's constraints by level: the total in mono, then one bar split into
// hard, medium and soft in proportion, keyed to the score readout.
RowLayout {
    id: mix

    property int hard: 0
    property int medium: 0
    property int soft: 0
    property bool compact: false
    readonly property int barWidth: 80
    readonly property var tiers: ["hard", "medium", "soft"]
    readonly property var counts: [hard, medium, soft]

    readonly property int total: hard + medium + soft

    spacing: compact ? 4 : 8
    Accessible.role: Accessible.StaticText
    Accessible.name: qsTr("%1 constraints: %2 hard, %3 medium, %4 soft").arg(total).arg(hard).arg(medium).arg(soft)

    Text {
        Layout.preferredWidth: 32
        horizontalAlignment: Text.AlignRight
        color: Theme.text
        font.family: "JetBrains Mono"
        font.pixelSize: Theme.sizeUi
        text: mix.total
    }
    Row {
        id: bar
        visible: !mix.compact
        Layout.preferredWidth: mix.barWidth
        Layout.preferredHeight: 6
        spacing: 1
        Repeater {
            model: mix.tiers
            Rectangle {
                required property var modelData
                required property int index
                visible: mix.counts[index] > 0
                width: mix.total ? Math.max(2, (mix.barWidth - 2) * mix.counts[index] / mix.total) : 0
                height: bar.height
                color: Theme.levelColor(modelData)
            }
        }
    }
    Repeater {
        model: mix.tiers
        delegate: RowLayout {
            id: part
            required property int index
            required property string modelData
            spacing: 3
            ScoreLevel { tier: part.modelData; amount: qsTr("%1 constraints").arg(mix.counts[part.index]) }
            Meta { font.family: "JetBrains Mono"; text: mix.counts[part.index] }
        }
    }
}
