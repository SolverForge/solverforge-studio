pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import ai.solverforge.studio

// A model's constraints by level: the total in mono, then one bar split into
// hard (coral), medium (amber) and soft (blue) in proportion.
RowLayout {
    id: mix

    property int hard: 0
    property int medium: 0
    property int soft: 0
    property int barWidth: 96

    readonly property int total: hard + medium + soft

    spacing: Theme.space(3)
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
        Layout.preferredWidth: mix.barWidth
        Layout.preferredHeight: 6
        spacing: 1
        Repeater {
            model: [[mix.hard, Theme.coral], [mix.medium, Theme.amber], [mix.soft, Theme.blue]]
            Rectangle {
                required property var modelData
                visible: modelData[0] > 0
                width: mix.total ? Math.max(2, (mix.barWidth - 2) * modelData[0] / mix.total) : 0
                height: bar.height
                color: modelData[1]
            }
        }
    }
    Text {
        color: Theme.faint
        font.family: "JetBrains Mono"
        font.pixelSize: Theme.sizeMeta
        text: mix.hard + " · " + mix.medium + " · " + mix.soft
    }
}
