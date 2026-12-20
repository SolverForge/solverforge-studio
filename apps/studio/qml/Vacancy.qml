pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// A destination with nothing in it yet: its name and the operations that
// fill it, centred, with the wallpaper left open around them. No prose.
Item {
    id: vacancy

    property string title: ""
    /// [{ text, kind, keys, action }] — kind is a StudioButton kind.
    property var actions: []
    property string note: ""
    property color noteColor: Theme.faint
    /// Notes that are data (a path, a digest, an error) read in mono.
    property bool noteMono: true

    signal triggered(int index)

    implicitHeight: column.implicitHeight + Theme.space(16)
    Accessible.role: Accessible.Grouping
    Accessible.name: title

    ColumnLayout {
        id: column
        anchors.centerIn: parent
        spacing: Theme.space(5)
        width: Math.max(0, Math.min(vacancy.width - Theme.space(12), 520))

        Text {
            Layout.alignment: Qt.AlignHCenter
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            color: Theme.text
            font.pixelSize: Theme.sizeHero
            font.weight: Font.DemiBold
            text: vacancy.title
            textFormat: Text.PlainText
        }
        Text {
            visible: vacancy.note.length > 0
            Layout.alignment: Qt.AlignHCenter
            color: vacancy.noteColor
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            font.family: vacancy.noteMono ? "JetBrains Mono" : Theme.desktop?.bodyFamily ?? "Mona Sans"
            font.pixelSize: vacancy.noteMono ? Theme.sizeMeta : Theme.sizeUi
            text: vacancy.note
            textFormat: Text.PlainText
        }
        RowLayout {
            Layout.alignment: Qt.AlignHCenter
            spacing: Theme.space(2)
            Repeater {
                model: vacancy.actions
                StudioButton {
                    required property var modelData
                    required property int index
                    enabled: modelData.enabled ?? true
                    kind: modelData.kind ?? "secondary"
                    text: modelData.text
                    ToolTip.text: modelData.keys ?? ""
                    ToolTip.visible: hovered && !!ToolTip.text
                    onClicked: vacancy.triggered(index)
                }
            }
        }
    }
}
