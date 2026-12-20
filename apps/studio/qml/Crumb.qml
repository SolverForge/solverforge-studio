pragma ComponentBehavior: Bound
import QtQuick
import ai.solverforge.studio

Text {
    id: crumb
    signal clicked
    property bool current: true
    activeFocusOnTab: !current
    Keys.onReturnPressed: if (!current) clicked()
    Keys.onEnterPressed: if (!current) clicked()
    Keys.onSpacePressed: if (!current) clicked()
    Accessible.onPressAction: if (!current) clicked()
    font.underline: !current && activeFocus
    font.weight: current ? Font.DemiBold : Font.Normal
    color: current ? Theme.text : activeFocus || crumbHover.hovered ? Theme.mint : Theme.muted
    font.pixelSize: Theme.sizeUi
    textFormat: Text.PlainText
    Accessible.role: current ? Accessible.StaticText : Accessible.Link
    Accessible.name: text
    HoverHandler { id: crumbHover; enabled: !crumb.current; cursorShape: Qt.PointingHandCursor }
    TapHandler { enabled: !crumb.current; onTapped: crumb.clicked() }
}
