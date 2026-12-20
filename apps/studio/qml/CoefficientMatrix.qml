pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// Keep row labels and bounds fixed while paging the sparse coefficient window.
ColumnLayout {
    id: grid

    /// A row's bounds as the relation the row states: "= 1", "≤ 2", "≥ 0",
    /// or an interval when both ends are finite and differ.
    function relation(lower: var, upper: var): string {
        if (lower != null && upper != null) return lower === upper ? "= " + lower : "[" + lower + ", " + upper + "]"
        if (upper != null) return "≤ " + upper
        if (lower != null) return "≥ " + lower
        return qsTr("free")
    }
    required property var report
    required property var pins

    property int column: 0
    property alias rowIndex: rows.currentIndex
    signal editColumn(int index)
    readonly property int n: report?.columns.length ?? 0
    readonly property int gutter: Math.min(196, Math.max(100, width * 0.21))
    property int zoom: 100
    readonly property int page: Math.max(1, Math.floor((width - gutter - 168) / (104 * zoom / 100)))
    readonly property var selectedRow: report?.rows?.[rowIndex]
    readonly property var activity: report?.residuals?.activity_and_violation?.[rowIndex]
    readonly property string inspection: {
        if (!selectedRow || column < 0 || column >= n) return qsTr("Select a matrix cell")
        const row = selectedRow.name ?? ("r[" + rowIndex + "]")
        const variable = report.columns[column].name ?? ("x[" + column + "]")
        const value = selectedRow.terms.find(t => t[0] === column)?.[1] ?? 0
        const cell = qsTr("%1 · %2 · coefficient %3").arg(row).arg(variable).arg(String(value))
        return activity ? cell + qsTr(" · activity %1 · violation %2").arg(String(activity[0])).arg(String(activity[1])) : cell
    }
    readonly property int shown: Math.min(page, n)
    property int first: 0
    function keepVisible() {
        first = Math.max(0, Math.min(n - shown, column, Math.max(first, column - shown + 1)))
    }
    onColumnChanged: keepVisible()
    onShownChanged: keepVisible()
    onNChanged: { column = Math.max(0, Math.min(column, n - 1)); keepVisible() }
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
        property bool compact: false
        implicitHeight: compact ? 26 : Math.round(34 * grid.zoom / 100)
        color: Theme.canvas
        clip: true
        Text {
            anchors.fill: parent
            anchors.leftMargin: 6
            anchors.rightMargin: 6
            text: cell.label
            textFormat: Text.PlainText
            color: cell.ink
            font.family: "JetBrains Mono"
            font.pixelSize: cell.compact ? Theme.sizeMeta : Math.round(Theme.sizeUi * grid.zoom / 100)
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
    RowLayout {
        Layout.fillWidth: true
        Caption {
            Layout.fillWidth: true
            text: grid.inspection
            color: grid.failures[grid.rowIndex] ? Theme.coral : rows.activeFocus ? Theme.mint : Theme.text
            ToolTip.visible: truncated && inspectionHover.hovered
            ToolTip.text: text
            HoverHandler { id: inspectionHover }
        }
        StudioButton { text: "−"; Accessible.name: qsTr("Zoom matrix out"); enabled: grid.zoom > 85; onClicked: grid.zoom -= 15 }
        StudioButton { text: grid.zoom + "%"; Accessible.name: qsTr("Reset matrix zoom"); onClicked: grid.zoom = 100 }
        StudioButton { text: "+"; Accessible.name: qsTr("Zoom matrix in"); enabled: grid.zoom < 145; onClicked: grid.zoom += 15 }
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
        Accessible.name: qsTr("Coefficient matrix")
        Accessible.description: grid.inspection
        Layout.fillHeight: true
        Layout.fillWidth: true
        clip: true
        reuseItems: true
        activeFocusOnTab: true
        keyNavigationEnabled: true
        model: grid.report?.rows ?? []
        ScrollBar.vertical: ScrollBar {}
        Keys.onLeftPressed: grid.column = Math.max(0, grid.column - 1)
        Keys.onRightPressed: if (grid.n) grid.column = Math.min(grid.n - 1, grid.column + 1)
        Keys.onReturnPressed: if (grid.n) grid.editColumn(grid.column)
        Keys.onEnterPressed: if (grid.n) grid.editColumn(grid.column)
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
                    // Nonzeros stand on the material ramp by magnitude, so the
                    // sparsity pattern reads before any number does.
                    color: value === undefined || value === 0 ? line.base
                         : Math.abs(value) > 1 ? Theme.hover : Theme.raised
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
            Cell { width: 148; color: line.base; ink: line.failed ? Theme.coral : Theme.muted; label: grid.relation(line.modelData.lower, line.modelData.upper) }
        }
    }
    Rule {}
    Repeater {
        model: grid.report?.mode === "completion"
            ? [qsTr("Objective"), qsTr("Result"), qsTr("Draft pins"), qsTr("Fixed in solve")]
            : [qsTr("Objective"), qsTr("Result"), qsTr("Draft pins")]
        Row {
            id: footer
            required property int index
            required property string modelData
            Layout.fillWidth: true
            Cell { compact: true; width: grid.gutter; label: footer.modelData; flushLeft: true; ink: Theme.muted }
            Repeater {
                model: grid.shown
                Cell {
                    compact: true
                    required property int index
                    readonly property int j: grid.first + index
                    color: Theme.canvas
                    ink: j === grid.column ? Theme.mint : Theme.muted
                    label: {
                        if (footer.index === 0) return String(grid.report?.columns?.[j]?.cost ?? "—")
                        if (footer.index === 1) return String(grid.report?.values?.[j] ?? "—")
                        return String((footer.index === 2 ? grid.pins[j] : grid.report?.pins?.[j]) ?? "—")
                    }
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
