pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import ai.solverforge.studio

ComboBox {
    id: picker
    property bool filter: false
    model: filter ? [qsTr("All harnesses"), "Hermes", "Pi"] : ["Hermes", "Pi"]
    implicitWidth: filter ? 158 : 64
    Accessible.description: currentText
    contentItem: Item {
        implicitHeight: 20
        HarnessIcon { visible: !all.visible; pi: picker.currentText === "Pi"; anchors.centerIn: parent }
        Caption { id: all; visible: picker.filter && picker.currentIndex === 0; text: picker.currentText; anchors.centerIn: parent }
    }
    delegate: ItemDelegate {
        id: option
        required property int index
        required property string modelData
        width: ListView.view.width
        height: Theme.control
        Accessible.name: modelData
        highlighted: picker.highlightedIndex === index
        background: Rectangle {
            color: option.highlighted || option.hovered ? Theme.hover : "transparent"
            Rectangle { width: 2; height: parent.height; visible: picker.currentIndex === option.index; color: Theme.mint }
        }
        contentItem: Item {
            HarnessIcon { visible: !labelAll.visible; pi: option.modelData === "Pi"; anchors.centerIn: parent }
            Caption { id: labelAll; visible: picker.filter && option.index === 0; text: option.modelData; anchors.centerIn: parent }
        }
    }
}
