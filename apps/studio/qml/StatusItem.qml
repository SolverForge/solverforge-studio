import QtQuick
import QtQuick.Controls
import ai.solverforge.studio

// Status is a word plus a shape, never colour alone (PLAN §8).
Row {
    id: item

    property string label: ""
    property string value: ""
    property real textLimit: Infinity
    ToolTip.visible: hover.hovered && caption.truncated
    ToolTip.text: caption.text
    property color tone: Theme.faint
    property bool filled: false
    /// A status that leads somewhere: clicking (or Enter) goes there.
    property bool link: false
    signal clicked

    Accessible.name: label + " " + value
    Accessible.role: link ? Accessible.Link : Accessible.StaticText
    activeFocusOnTab: link
    Keys.onReturnPressed: if (link) clicked()
    Keys.onSpacePressed: if (link) clicked()

    HoverHandler { id: hover; enabled: item.link || caption.truncated; cursorShape: item.link ? Qt.PointingHandCursor : Qt.ArrowCursor }
    TapHandler { enabled: item.link; onTapped: item.clicked() }
    spacing: Theme.space(2)

    Rectangle {
        anchors.verticalCenter: parent.verticalCenter
        border.color: item.tone
        border.width: 1
        color: item.filled ? item.tone : "transparent"
        height: 7
        radius: 3.5
        width: 7
    }

    Text {
        id: caption
        width: Math.min(implicitWidth, item.textLimit)
        textFormat: Text.PlainText
        elide: Text.ElideMiddle
        anchors.verticalCenter: parent.verticalCenter
        color: item.link && (hover.hovered || item.activeFocus) ? Theme.text : Theme.muted
        font.pixelSize: Theme.sizeMeta
        font.underline: item.link && item.activeFocus
        text: item.label + (item.value === "" ? "" : "  " + item.value)
    }
}
