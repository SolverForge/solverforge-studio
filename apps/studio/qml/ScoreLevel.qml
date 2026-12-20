import QtQuick
import QtQuick.Controls
import QtQuick.Controls.impl
import ai.solverforge.studio

Item {
    id: mark
    required property string tier
    property int size: 18
    property string amount: ""
    readonly property string key: tier.toLowerCase()
    readonly property string explanation: key === "hard" ? qsTr("Hard · Required for feasibility")
        : key === "medium" ? qsTr("Medium · Takes priority over soft constraints")
        : key === "soft" ? qsTr("Soft · Preference") : ""
    implicitWidth: explanation ? size : label.implicitWidth
    implicitHeight: explanation ? size : label.implicitHeight
    Accessible.role: Accessible.StaticText
    Accessible.name: (explanation || tier) + (amount ? " · " + amount : "")
    HoverHandler { id: hover }
    ToolTip.visible: hover.hovered && !!explanation
    ToolTip.delay: 250
    ToolTip.text: Accessible.name
    IconImage {
        anchors.centerIn: parent
        sourceSize: Qt.size(mark.size, mark.size)
        color: Theme.muted
        source: mark.explanation ? "../assets/icons/level-" + mark.key + ".svg" : ""
    }
    Text {
        id: label
        visible: !mark.explanation
        text: mark.tier
        textFormat: Text.PlainText
        color: Theme.muted
        font.pixelSize: Theme.sizeMeta
    }
}
