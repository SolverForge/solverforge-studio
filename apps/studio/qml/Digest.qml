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
    /// Stands alone, so it can be reached and copied. A digest inside a
    /// record leaves the menu to the record.
    property bool copyable: false
    function copy() { Theme.desktop?.copyText(bare) }
    activeFocusOnTab: copyable
    Keys.onPressed: event => {
        if (!copyable) return
        event.accepted = event.matches(StandardKey.Copy) || Theme.asksForMenu(event)
        if (!event.accepted) return
        if (event.matches(StandardKey.Copy)) copy()
        else (spot.item as ContextArea).open(Qt.point(-1, -1))
    }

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
        color: digestTag.activeFocus ? Theme.mint : digestTag.color
        font.family: "JetBrains Mono"
        font.pixelSize: digestTag.pixelSize
        text: (digestTag.prefix ? digestTag.prefix + " " : "") + digestTag.bare.slice(0, 8)
        textFormat: Text.PlainText
        Loader {
            id: spot
            anchors.fill: parent
            anchors.leftMargin: -parent.x
            active: digestTag.copyable
            sourceComponent: ContextArea {
                home: digestTag
                actions: () => [{text: qsTr("Copy full SHA-256"), icon: "copy", sequence: "Ctrl+C", run: () => digestTag.copy()}]
                onOpening: digestTag.forceActiveFocus(Qt.TabFocusReason)
            }
        }
    }
}
