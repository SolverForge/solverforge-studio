pragma ComponentBehavior: Bound
import QtQuick
import ai.solverforge.studio

Text {
    id: crumb
    signal clicked
    property bool current: true
    color: current ? Theme.text : crumbHover.hovered ? Theme.mint : Theme.muted
    font.pixelSize: Theme.sizeUi
    textFormat: Text.PlainText
    Accessible.role: current ? Accessible.StaticText : Accessible.Link
    Accessible.name: text
    HoverHandler { id: crumbHover; enabled: !crumb.current; cursorShape: Qt.PointingHandCursor }
    TapHandler { enabled: !crumb.current; onTapped: crumb.clicked() }
}
