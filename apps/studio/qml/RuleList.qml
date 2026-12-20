pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import ai.solverforge.studio

// A set of conditions as one marked line each, not a paragraph: the reader
// counts them, and each can be read on its own.
ColumnLayout {
    id: rules

    property string title: ""
    property var lines: []
    property color marker: Theme.mint

    spacing: Theme.space(2)
    Accessible.role: Accessible.List
    Accessible.name: title

    Text {
        visible: rules.title.length > 0
        color: Theme.muted
        font.pixelSize: Theme.sizeMeta
        text: rules.title
        textFormat: Text.PlainText
    }
    Repeater {
        model: rules.lines
        RowLayout {
            id: line
            required property string modelData
            Layout.fillWidth: true
            spacing: Theme.space(3)
            Rectangle {
                Layout.alignment: Qt.AlignTop
                Layout.topMargin: 6
                Layout.preferredWidth: 6
                Layout.preferredHeight: 6
                color: rules.marker
            }
            Text {
                Layout.fillWidth: true
                color: Theme.text
                font.pixelSize: Theme.sizeUi
                text: line.modelData
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                Accessible.role: Accessible.ListItem
                Accessible.name: line.modelData
            }
        }
    }
}
