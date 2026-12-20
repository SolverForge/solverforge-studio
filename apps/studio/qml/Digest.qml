pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls
import ai.solverforge.studio

// A digest as people meet it: its sigil and an eight-character prefix. The
// full value is the tooltip and the accessible name.
RowLayout {
    id: digestTag

    property string digest: ""
    property string prefix: ""
    property color color: Theme.faint
    property int pixelSize: Theme.sizeMeta

    readonly property string bare: digest.replace(/^[a-z]+-/, "")

    spacing: Theme.space(2)
    visible: digest.length > 0
    HoverHandler { id: hover }
    ToolTip.visible: hover.hovered && digest.length > 0
    ToolTip.text: digest
    Accessible.role: Accessible.StaticText
    Accessible.name: (prefix ? prefix + " " : "") + digest

    Sigil { digest: digestTag.digest; ink: digestTag.color; Layout.alignment: Qt.AlignVCenter }
    Text {
        color: digestTag.color
        font.family: "JetBrains Mono"
        font.pixelSize: digestTag.pixelSize
        text: (digestTag.prefix ? digestTag.prefix + " " : "") + digestTag.bare.slice(0, 8)
        textFormat: Text.PlainText
    }
}
