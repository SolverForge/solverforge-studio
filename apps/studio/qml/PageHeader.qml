pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import ai.solverforge.studio

ColumnLayout {
    default property alias controls: row.data
    spacing: 0
    Layout.fillWidth: true
    Layout.minimumWidth: 0
    children: [
        RowLayout {
            id: row
            Layout.fillWidth: true
            Layout.preferredHeight: Theme.headerHeight
            Layout.leftMargin: Theme.space(6)
            Layout.rightMargin: Theme.space(6)
            spacing: Theme.space(2)
        },
        Rule {}
    ]
}
