pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// Keep row labels and bounds fixed while paging the sparse coefficient window.
ColumnLayout {
    id: grid
    required property var report
    required property var pins

    property int column: 0
    property alias rowIndex: rows.currentIndex
    signal editColumn(int index)
    readonly property int n: report?.columns.length ?? 0
    readonly property int gutter: Math.min(196, Math.max(100, width * 0.21))
    readonly property int page: Math.max(1, Math.floor((width - gutter - 168) / 104))
    readonly property int shown: Math.min(page, n)
    property int first: 0
    function keepVisible() {
        first = Math.max(0, Math.min(n - shown, column, Math.max(first, column - shown + 1)))
    }
    onColumnChanged: keepVisible()
    onShownChanged: keepVisible()
    onNChanged: keepVisible()
    readonly property int pitch: Math.max(78, Math.floor((width - gutter - 168) / Math.max(1, shown)))
    readonly property var failures: {
        const result = {}
        for (const v of report?.check?.violations ?? []) if (v.row !== undefined) result[v.row] = true
        return result
    }
    spacing: 1
    function reveal(index: int) {
        highlight(index)
        rows.forceActiveFocus()
    }
    function highlight(index: int) {
        rows.currentIndex = index
        rows.positionViewAtIndex(index, ListView.Contain)
    }
    component Cell: Rectangle {
        id: cell
        property string label: ""
        property color ink: Theme.text
        property bool flushLeft: false
        implicitWidth: grid.pitch
        implicitHeight: 34
        color: Theme.canvas
        clip: true
        Text {
            anchors.fill: parent
            anchors.margins: 6
            text: cell.label
            textFormat: Text.PlainText
            color: cell.ink
            font.family: "JetBrains Mono"
            font.pixelSize: 13
            horizontalAlignment: cell.flushLeft ? Text.AlignLeft : Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
            elide: Text.ElideRight
            ToolTip.visible: hover.hovered && truncated
            ToolTip.text: text
            HoverHandler { id: hover }
        }
        Accessible.name: label
        Accessible.role: Accessible.Cell
    }
    Row {
        Layout.fillWidth: true
        Cell { width: grid.gutter; label: qsTr("Constraint"); flushLeft: true; ink: Theme.muted }
        Repeater {
            model: grid.shown
            Cell {
                required property int index
                readonly property int j: grid.first + index
                label: grid.report?.columns?.[j]?.name ?? ("x[" + j + "]")
                color: Theme.canvas
                ink: j === grid.column ? Theme.mint : Theme.text
                Rectangle { width: parent.width; height: 2; anchors.bottom: parent.bottom; color: Theme.mint; visible: parent.j === grid.column }
                TapHandler { onTapped: { grid.column = parent.j; grid.editColumn(parent.j) } }
            }
        }
        Cell { width: 148; label: qsTr("Bounds"); ink: Theme.muted }
    }
    ListView {
        id: rows
        Layout.fillHeight: true
        Layout.fillWidth: true
        clip: true
        reuseItems: true
        activeFocusOnTab: true
        keyNavigationEnabled: true
        model: grid.report?.rows ?? []
        ScrollBar.vertical: ScrollBar {}
        Keys.onLeftPressed: grid.column = Math.max(0, grid.column - 1)
        Keys.onRightPressed: grid.column = Math.min(grid.n - 1, grid.column + 1)
        Keys.onReturnPressed: grid.editColumn(grid.column)
        delegate: Row {
            id: line
            required property int index
            required property var modelData
            readonly property bool failed: !!grid.failures[index]
            readonly property bool selected: ListView.isCurrentItem
            readonly property color base: selected ? Theme.surface : Theme.canvas
            readonly property var coefficients: {
                const values = {}
                for (const t of modelData.terms) values[t[0]] = t[1]
                return values
            }
            Cell {
                width: grid.gutter
                flushLeft: true
                color: line.base
                ink: line.failed ? Theme.coral : line.selected ? Theme.mint : Theme.text
                label: (line.failed ? "! " : "") + (line.modelData.name ?? ("r[" + line.index + "]"))
                TapHandler { onTapped: grid.reveal(line.index) }
            }
            Repeater {
                model: grid.shown
                Cell {
                    required property int index
                    readonly property int j: grid.first + index
                    readonly property var value: line.coefficients[j]
                    color: line.base
                    ink: value === undefined ? Theme.faint : line.failed ? Theme.coral : Theme.text
                    label: value === undefined ? "·" : String(value)
                    border.width: line.selected && grid.column === j ? 1 : 0
                    border.color: Theme.mint
                    TapHandler {
                        onTapped: { grid.column = parent.j; grid.reveal(line.index) }
                        onDoubleTapped: grid.editColumn(parent.j)
                    }
                }
            }
            Cell { width: 148; color: line.base; ink: line.failed ? Theme.coral : Theme.muted; label: (line.modelData.lower ?? "−∞") + " … " + (line.modelData.upper ?? "∞") }
        }
    }
    Rule {}
    Repeater {
        model: [qsTr("Objective"), qsTr("Result"), qsTr("Fixed")]
        Row {
            id: footer
            required property int index
            required property string modelData
            Layout.fillWidth: true
            Cell { width: grid.gutter; label: footer.modelData; flushLeft: true; ink: Theme.muted }
            Repeater {
                model: grid.shown
                Cell {
                    required property int index
                    readonly property int j: grid.first + index
                    color: Theme.canvas
                    ink: j === grid.column ? Theme.mint : Theme.muted
                    label: String((footer.index === 0 ? grid.report?.columns?.[j]?.cost : footer.index === 1 ? grid.report?.values?.[j] : grid.pins[j]) ?? "—")
                    TapHandler { onTapped: { grid.column = parent.j; grid.editColumn(parent.j) } }
                }
            }
        }
    }
    Slider {
        visible: grid.n > grid.page
        Layout.fillWidth: true
        Accessible.name: qsTr("Matrix column")
        from: 0; to: Math.max(1, grid.n - 1); stepSize: 1; value: grid.column
        onMoved: grid.column = Math.round(value)
    }
}
