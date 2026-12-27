import QtQuick
import QtQuick.Controls
import ai.solverforge.studio

// A table column's name. Clicking it sorts; an arrow shows which way.
AbstractButton {
    id: head
    property bool alignEnd: false
    property bool sorted: false
    property bool descending: false
    property real inset: Theme.space(2)

    height: 28
    visible: width > 0
    focusPolicy: Qt.TabFocus
    hoverEnabled: true
    Accessible.role: Accessible.ColumnHeader
    Accessible.name: text
    Accessible.description: sorted ? (descending ? qsTr("Sorted descending") : qsTr("Sorted ascending")) : ""
    contentItem: Text {
        leftPadding: head.inset
        rightPadding: Theme.space(2)
        text: !head.sorted ? head.text : head.alignEnd ? (head.descending ? "↓ " : "↑ ") + head.text : head.text + (head.descending ? " ↓" : " ↑")
        color: head.hovered || head.sorted || head.visualFocus ? Theme.text : Theme.faint
        font.pixelSize: Theme.sizeMeta
        horizontalAlignment: head.alignEnd ? Text.AlignRight : Text.AlignLeft
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }
    background: Rectangle { color: "transparent"; border.color: head.visualFocus ? Theme.mint : "transparent" }
}
