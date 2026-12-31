pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// Keep every contribution reachable, including occluded and sectioned boxes.
ColumnLayout {
    id: table
    required property var bins
    required property string selection
    required property string unit
    required property string lengthUnit
    signal picked(string bin, string entity)
    readonly property bool physical: lengthUnit.length > 0
    readonly property var columns: physical
        ? [qsTr("Bin"), qsTr("Item"), unit, qsTr("Origin (%1)").arg(lengthUnit), qsTr("Extent (%1)").arg(lengthUnit), qsTr("Axes"), qsTr("Placement")]
        : [qsTr("Bin"), qsTr("Item"), unit, qsTr("Load / capacity")]
    readonly property var entries: {
        const result = []
        for (const bin of bins) {
            const boxes = new Map()
            for (const box of bin.geometry?.boxes ?? []) boxes.set(box.id, box)
            for (const item of bin.items) {
                const box = boxes.get(item.id)
                const cells = [bin.id, item.id, String(item.quantity)]
                if (box) cells.push(box.origin.join(", "), box.extent.join(" × "), box.orientation, box.failed ? qsTr("Conflict") : qsTr("Clear"))
                else cells.push(bin.load + " / " + bin.capacity)
                result.push({bin:bin.id, id:item.id, cells, failed:!!box?.failed})
            }
        }
        return result
    }
    function copy(entry: var) { Theme.desktop?.copyText(columns.map((name, i) => name + ": " + entry.cells[i]).join("; ")) }
    function rowActions(entry: var): var {
        return [{text: qsTr("Select"), icon: "check", sequence: "Return", applies: selection !== entry.id, run: () => picked(entry.bin, entry.id)},
                {text: qsTr("Copy details"), icon: "copy", sequence: "Ctrl+C", run: () => copy(entry)}]
    }
    function reveal() {
        const index = entries.findIndex(entry => entry.id === selection)
        rows.currentIndex = Math.max(0, index)
        rows.positionViewAtIndex(rows.currentIndex, ListView.Contain)
    }
    onSelectionChanged: Qt.callLater(reveal)
    onEntriesChanged: Qt.callLater(reveal)
    onVisibleChanged: if (visible) Qt.callLater(reveal)
    spacing: 0
    component Line: Row {
        id: line
        required property var cells
        property bool heading: false
        property bool failed: false
        Repeater {
            model: line.cells
            Caption {
                required property int index
                required property string modelData
                width: line.width / table.columns.length
                height: line.height
                leftPadding: 8
                rightPadding: 4
                verticalAlignment: Text.AlignVCenter
                text: modelData
                color: line.heading ? Theme.muted : line.failed && index === table.columns.length-1 ? Theme.coral : Theme.text
                font.family: !line.heading && index >= 2 && index < table.columns.length-1 ? "JetBrains Mono" : emptyLabel.font.family
                HoverHandler { id: hover }
                ToolTip.visible: truncated && hover.hovered
                ToolTip.text: modelData
            }
        }
    }

    Line { Layout.fillWidth: true; Layout.preferredHeight: 32; heading: true; cells: table.columns }
    Rule {}
    ListView {
        id: rows
        Layout.fillWidth: true
        Layout.fillHeight: true
        clip: true
        model: table.entries
        reuseItems: true
        activeFocusOnTab: true
        Accessible.role: Accessible.List
        Accessible.name: table.physical ? qsTr("Box placements") : qsTr("Load contributions")
        ScrollBar.vertical: ScrollBar {}
        function activate() {
            const entry = table.entries[currentIndex]
            if (entry) table.picked(entry.bin,entry.id)
        }
        Keys.onReturnPressed: activate()
        Keys.onEnterPressed: activate()
        Keys.onSpacePressed: activate()
        ActionMenu { id: menu }
        Keys.onPressed: event => {
            const row = table.entries[currentIndex], copying = event.matches(StandardKey.Copy)
            event.accepted = !!row && (copying || Theme.asksForMenu(event))
            if (!event.accepted) return
            if (copying) { table.copy(row); return }
            positionViewAtIndex(currentIndex, ListView.Contain)
            menu.show(table.rowActions(row), rows, Theme.space(3), currentItem.y + currentItem.height - contentY, true)
        }
        delegate: AbstractButton {
            id: row
            required property int index
            required property var modelData
            width: rows.width
            height: 34
            padding: 0
            focusPolicy: Qt.NoFocus
            hoverEnabled: true
            Accessible.role: Accessible.ListItem
            Accessible.selected: table.selection === modelData.id
            Accessible.name: table.columns.map((name,i) => name + ": " + row.modelData.cells[i]).join("; ")
            onClicked: {
                rows.currentIndex = index
                rows.forceActiveFocus()
                table.picked(modelData.bin, modelData.id)
            }
            ContextArea {
                actions: () => table.rowActions(row.modelData)
                onOpening: { rows.currentIndex = row.index; rows.forceActiveFocus(Qt.MouseFocusReason) }
            }
            background: Rectangle {
                color: row.hovered || row.ListView.isCurrentItem ? Theme.hover : Theme.canvas
                border.color: rows.activeFocus && row.ListView.isCurrentItem ? Theme.mint : "transparent"
                Rectangle { width: 3; height: parent.height; visible: table.selection === row.modelData.id; color: Theme.mint }
            }
            contentItem: Line { cells: row.modelData.cells; failed: row.modelData.failed }
        }
    }
    Caption { id: emptyLabel; visible: !rows.count; text: qsTr("No named contributions") }
}
