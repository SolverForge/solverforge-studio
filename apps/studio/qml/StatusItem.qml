import QtQuick
import ai.solverforge.studio

// Status is a word plus a shape, never colour alone (PLAN §8).
Row {
    id: item

    property string label: ""
    property string value: ""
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

    HoverHandler { id: hover; enabled: item.link; cursorShape: Qt.PointingHandCursor }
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
        anchors.verticalCenter: parent.verticalCenter
        color: item.link && (hover.hovered || item.activeFocus) ? Theme.text : Theme.muted
        font.pixelSize: Theme.sizeMeta
        font.underline: item.link && item.activeFocus
        text: item.label + (item.value === "" ? "" : "  " + item.value)
    }
}
