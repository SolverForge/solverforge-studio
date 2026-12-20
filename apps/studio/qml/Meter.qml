pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import ai.solverforge.studio

// Spend against a limit, in countable segments: one per run or per wave.
ColumnLayout {
    id: meter

    property string label: ""
    property real used: 0
    property real limit: 0
    property string unit: ""
    property string detail: ""
    /// Segments drawn; each is one countable unit of the limit.
    property int segments: 20

    /// Grouped like the fields that set it; fractions keep their precision.
    function figure(value: real): string {
        const places = Number.isInteger(value) ? 0 : Math.abs(value) < 10 ? 2 : Math.abs(value) < 100 ? 1 : 0
        return Number(value).toLocaleString(Qt.locale(), "f", places)
    }
    readonly property real share: limit > 0 ? Math.min(1, used / limit) : 0
    readonly property bool over: limit > 0 && used > limit

    spacing: Theme.space(2)
    Accessible.role: Accessible.ProgressBar
    Accessible.name: label + ": " + used + " / " + limit + " " + unit

    RowLayout {
        Layout.fillWidth: true
        Text { text: meter.label; color: Theme.muted; font.pixelSize: Theme.sizeUi; Layout.fillWidth: true; textFormat: Text.PlainText }
        Text {
            color: meter.over ? Theme.coral : Theme.text
            font.family: "JetBrains Mono"
            font.pixelSize: Theme.sizeUi
            // Grouped the way the fields that set the limit group it.
            text: meter.limit > 0 ? meter.figure(meter.used) + " / " + meter.figure(meter.limit) + (meter.unit ? " " + meter.unit : "")
                                  : qsTr("no limit")
            textFormat: Text.PlainText
        }
    }
    Row {
        id: track
        Layout.fillWidth: true
        Layout.preferredHeight: 8
        spacing: 2
        Repeater {
            model: meter.limit > 0 ? meter.segments : 0
            Rectangle {
                id: segment
                required property int index
                width: Math.max(0, (track.width - (meter.segments - 1) * track.spacing) / meter.segments)
                height: track.height
                color: Theme.separator
                Rectangle {
                    width: segment.width * Math.min(1, Math.max(0, meter.share * meter.segments - segment.index))
                    height: segment.height
                    color: meter.over ? Theme.coral : Theme.mint
                }
            }
        }
    }
    Text {
        visible: meter.detail.length > 0
        color: Theme.faint
        font.pixelSize: Theme.sizeMeta
        text: meter.detail
        textFormat: Text.PlainText
    }
}
