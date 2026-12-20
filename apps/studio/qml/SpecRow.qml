pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import ai.solverforge.studio

// A label, a dotted leader and a value. A value that is a digest carries its
// sigil.
RowLayout {
    id: row

    property string label: ""
    property string value: ""
    property bool digest: false
    property bool mono: true
    property color valueColor: Theme.text

    Layout.fillWidth: true
    spacing: Theme.space(2)
    Accessible.role: Accessible.StaticText
    Accessible.name: label + ": " + value

    Text {
        color: Theme.muted
        font.pixelSize: Theme.sizeUi
        text: row.label
        textFormat: Text.PlainText
    }
    Item {
        id: leader
        Layout.fillWidth: true
        Layout.minimumWidth: Theme.space(3)
        Layout.preferredHeight: 14
        Layout.alignment: Qt.AlignVCenter
        clip: true
        Row {
            y: 10
            spacing: 3
            Repeater {
                model: Math.ceil(leader.width / 4)
                Rectangle { width: 1; height: 1; color: Theme.muted }
            }
        }
    }
    Sigil { visible: row.digest && row.value.length > 0; digest: row.value; Layout.alignment: Qt.AlignVCenter }
    Text {
        Layout.maximumWidth: row.width * 0.6
        color: row.valueColor
        elide: Text.ElideMiddle
        font.family: row.mono ? "JetBrains Mono" : Theme.desktop?.bodyFamily ?? "Mona Sans"
        font.pixelSize: Theme.sizeUi
        text: row.digest ? row.value.replace(/^[a-z]+-/, "").slice(0, 8) : row.value
        textFormat: Text.PlainText
    }
}
