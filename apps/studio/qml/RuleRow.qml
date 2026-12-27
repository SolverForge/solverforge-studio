import QtQuick
import QtQuick.Layouts
import ai.solverforge.studio

// One of a model's rules: its level, its name and what it asks for.
Item {
    id: rule
    required property var modelData
    implicitHeight: Theme.control + 2
    Accessible.role: Accessible.ListItem
    Accessible.name: [modelData.name, modelData.level, modelData.description].filter(Boolean).join(", ")
    Rectangle { anchors.top: parent.top; width: parent.width; height: 1; color: Theme.separator }
    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: Theme.space(3)
        anchors.rightMargin: Theme.space(4)
        spacing: Theme.space(3)
        ScoreLevel { tier: rule.modelData.level }
        Caption { Layout.preferredWidth: Math.min(320, rule.width * 0.42); color: Theme.text; text: rule.modelData.name }
        Caption { Layout.fillWidth: true; Layout.minimumWidth: 0; text: rule.modelData.description ?? "" }
    }
}
