pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

ColumnLayout {
    id: changes
    required property var report
    required property var searchKeys
    required property AppController app
    required property bool replay
    signal locate(string key, bool before)

    readonly property var categories: ["moved", "opened", "added", "removed"]
    readonly property var labels: [qsTr("Moved"), qsTr("Left open"), qsTr("Added"), qsTr("Removed")]
    readonly property var rows: {
        const result = []
        if (!report?.against) return result
        categories.forEach((key, index) => {
            for (const item of report[key] ?? []) {
                const same = item.from && item.from === item.to
                const from = same ? item.from_id : item.from ?? (key === "added" ? qsTr("Absent") : qsTr("Open"))
                const to = same ? item.to_id : item.to ?? (key === "removed" ? qsTr("Absent") : qsTr("Open"))
                const title = item.label && item.label !== item.id ? item.id + " · " + item.label : item.id
                result.push({title: title, group: labels[index], detail: from + "  →  " + to, key: item.id, category: index})
            }
        })
        return result
    }
    function copy(row: var) { app.copyText([row.group, row.title, row.detail].join("   ")) }
    function rowActions(row: var): var {
        return [{text: row.category === 3 ? qsTr("Show in first snapshot") : qsTr("Show in second snapshot"), icon: "maximize-2", sequence: "Return",
                 applies: replay, run: () => list.activate()},
                {text: qsTr("Copy details"), icon: "copy", sequence: "Ctrl+C", run: () => copy(row)}]
    }
    onReportChanged: { query.clear(); category.currentIndex = 0 }
    Caption {
        Layout.fillWidth: true
        text: !changes.report?.against ? qsTr("No earlier plan to compare.")
              : changes.replay ? qsTr("Assignments from %1 ms to %2 ms · %3 unchanged").arg(changes.report.against.from_ms).arg(changes.report.against.to_ms).arg(changes.report.stayed)
              : qsTr("Compared with %1 · %2 unchanged").arg(changes.report.against.label || changes.report.against.id).arg(changes.report.stayed)
    }
    RowLayout {
        visible: changes.rows.length > 0
        SearchField {
            id: query
            Layout.fillWidth: true
            Accessible.name: qsTr("Filter by assignment or holder")
            placeholderText: Accessible.name
            sequences: changes.searchKeys
            Shortcut {
                sequences: changes.searchKeys
                enabled: query.visible && !query.activeFocus
                onActivated: query.forceActiveFocus()
            }
            onAccepted: if (list.count) list.forceActiveFocus(Qt.TabFocusReason)
        }
        ComboBox {
            id: category
            Accessible.name: qsTr("Change type")
            model: [qsTr("All changes")].concat(changes.labels.map((label, i) => label + "  " + (changes.report?.[changes.categories[i]]?.length ?? 0)))
            Layout.preferredWidth: 190
        }
        Meta { text: qsTr("%1 of %2").arg(list.count).arg(changes.rows.length) }
    }
    Caption {
        visible: !!changes.report?.against && !list.count
        text: changes.rows.length ? qsTr("No changes match this filter.") : qsTr("No assignments changed.")
    }
    ListView {
        id: list
        Layout.fillWidth: true
        Layout.fillHeight: true
        clip: true
        activeFocusOnTab: count > 0
        Accessible.name: qsTr("Changed assignments")
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar {}
        model: {
            const group = category.currentIndex - 1
            const rows = group < 0 ? changes.rows : changes.rows.filter(row => row.category === group)
            return query.text.trim() ? JSON.parse(changes.app.search(query.text, JSON.stringify(rows))).map(hit => hit.item) : rows
        }
        onModelChanged: { currentIndex = count ? 0 : -1; positionViewAtBeginning() }
        function activate() {
            const row = model[currentIndex]
            if (row && changes.replay) changes.locate(row.key, row.category === 3)
        }
        Keys.onReturnPressed: activate()
        Keys.onEnterPressed: activate()
        Keys.onSpacePressed: activate()
        ActionMenu { id: menu }
        Keys.onPressed: event => {
            const row = model[currentIndex], copying = event.matches(StandardKey.Copy)
            event.accepted = !!row && (copying || Theme.asksForMenu(event))
            if (!event.accepted) return
            if (copying) { changes.copy(row); return }
            positionViewAtIndex(currentIndex, ListView.Contain)
            menu.show(changes.rowActions(row), list, Theme.space(3), currentItem.y + currentItem.height - contentY, true)
        }
        delegate: ItemDelegate {
            id: rowDelegate
            required property var modelData
            required property int index
            width: list.width - 14
            height: Math.max(40, contentItem.implicitHeight + 12)
            focusPolicy: Qt.NoFocus
            hoverEnabled: true
            Accessible.name: [modelData.group, modelData.title, modelData.detail].join(" · ")
            Accessible.description: !changes.replay ? "" : modelData.category === 3 ? qsTr("Show in first snapshot") : qsTr("Show in second snapshot")
            onClicked: {
                list.currentIndex = index
                list.forceActiveFocus(Qt.MouseFocusReason)
                list.activate()
            }
            ContextArea {
                actions: () => changes.rowActions(rowDelegate.modelData)
                onOpening: { list.currentIndex = rowDelegate.index; list.forceActiveFocus(Qt.MouseFocusReason) }
            }
            background: Rectangle {
                color: rowDelegate.ListView.isCurrentItem ? Theme.raised : rowDelegate.hovered ? Theme.hover : Theme.surface
                Rectangle { width: 3; height: parent.height; visible: rowDelegate.ListView.isCurrentItem; color: Theme.mint }
            }
            contentItem: RowLayout {
                spacing: 12
                Caption { Layout.preferredWidth: 100; text: rowDelegate.modelData.group }
                Caption { Layout.fillWidth: true; color: Theme.text; wrapMode: Text.Wrap; elide: Text.ElideNone; text: rowDelegate.modelData.title }
                Caption { Layout.preferredWidth: list.width * 0.35; wrapMode: Text.Wrap; elide: Text.ElideNone; text: rowDelegate.modelData.detail }
                Meta { visible: changes.replay; text: rowDelegate.modelData.category === 3 ? qsTr("Show first") : qsTr("Show second"); color: Theme.mint }
            }
        }
    }
}
