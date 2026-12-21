import QtQuick
import QtQuick.Controls

Image {
    id: mark
    required property bool pi
    readonly property string name: pi ? "Pi" : "Hermes"
    source: pi ? "../assets/icons/pi.svg" : "../assets/icons/hermes.svg"
    sourceSize: Qt.size(20, 20)
    fillMode: Image.PreserveAspectFit
    Accessible.role: Accessible.Graphic
    Accessible.name: name
    HoverHandler { id: hover }
    ToolTip.visible: hover.hovered
    ToolTip.text: name
}
