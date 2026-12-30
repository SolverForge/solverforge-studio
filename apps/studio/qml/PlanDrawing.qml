pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls
import ai.solverforge.studio

ColumnLayout {
    id: drawing
    signal manageMaps()
    required property var planData
    required property var searchKeys
    /// Answers the desktop search for the board filter.
    property AppController app: null
    property string filter: ""
    signal rank(string item)
    signal propose(string item, string lane)
    property bool editableRoster: false
    property string proposedLane: ""
    property bool showOriginal: false
    property int hoverRow: -1
    readonly property var picked: selectedLane >= 0 && visibleLanes[selectedLane] ? spans(visibleLanes[selectedLane])[selectedEntry] : null
    readonly property var people: editableRoster ? lanes.filter(l => String(l.id).startsWith("employee:") && l.id !== visibleLanes[selectedLane]?.id) : []
    function preview(row: var) {
        if (!picked || !row || !people.some(l => l.id === row.id)) return
        propose(String(picked.id), row.id)
        const index = visibleLanes.findIndex(l => l.id === row.id)
        if (index >= 0) grid.positionViewAtIndex(index, ListView.Contain)
    }
    property bool canRank: true
    property string detail: ""
    property int selectedLane: -1
    property int selectedEntry: -1
    /// What an item of the plan offers; the board's and the timeline's menu.
    function itemActions(row: int, item: var): var {
        const waiting = ["open", "unplanned", "unscheduled", "unassigned"].includes(visibleLanes[row]?.id)
        return [{text: qsTr("Find a place"), icon: "search", sequence: "Return", applies: waiting && canRank, run: () => rank(String(item.id))},
                {text: qsTr("Show on map"), icon: "map-pin", applies: planData.kind === "routes", run: () => { mapMode = true; routeMap.revealStop(String(item.id)) }}, "-",
                {text: qsTr("Copy details"), icon: "copy", sequence: "Ctrl+C", run: () => copyItem(item)}]
    }
    function laneAt(row: int): var { return grid.itemAtIndex(row) }
    function copyItem(item: var) { Theme.desktop?.copyText(describe(item) || String(item.id)) }
    function clearSelection() {
        selectedLane = -1
        selectedEntry = -1
        detail = ""
    }
    onDayChanged: { windowIndex = -1; clearSelection() }
    onWindowIndexChanged: { clearSelection(); grid.positionViewAtBeginning() }
    onBoardIndexChanged: clearSelection()
    onMapShownChanged: clearSelection()
    function selectEntry(row: int, column: int, item: var) {
        selectedLane = row
        selectedEntry = column
        detail = describe(item) || String(item.id)
    }
    function revealAssignment(key: string): bool {
        const groups = board ? planData.boards : [timeline?.model ?? {}]
        for (let i = 0; i < groups.length; ++i) {
            const title = board ? groups[i].title : ""
            const prefix = board ? title + ":" : ""
            if (!key.startsWith(prefix)) continue
            const id = key.slice(prefix.length)
            const place = current[positionKey(title, {id: id})]
            if (!place) continue
            boardFilter.clear()
            mapMode = false
            windowIndex = -1
            if (board) boardIndex = i
            else if (place.start !== null && days.length)
                day = Math.max(0, Math.min(days.length - 1, Math.floor((place.start - (axis.startMinute ?? 0)) / 1440)))
            const row = visibleLanes.findIndex(lane => lane.id === place.lane)
            if (row < 0) return false
            const entries = spans(visibleLanes[row])
            const column = entries.findIndex(item => String(item.id) === id)
            if (column < 0) return false
            selectEntry(row, column, entries[column])
            grid.forceActiveFocus(Qt.TabFocusReason)
            revealEntry(row, column)
            return true
        }
        return false
    }
    function navigate(vertical: int, horizontal: int) {
        let row = selectedLane < 0 ? (vertical < 0 ? visibleLanes.length - 1 : 0) : selectedLane + vertical
        const step = vertical || (horizontal < 0 ? -1 : 1)
        for (; row >= 0 && row < visibleLanes.length; row += step) {
            const entries = spans(visibleLanes[row])
            if (!entries.length) continue
            let column = Math.max(0, Math.min(selectedEntry, entries.length - 1))
            if (horizontal) {
                column = selectedLane === row ? selectedEntry + horizontal : (horizontal < 0 ? entries.length - 1 : 0)
                if (column < 0 || column >= entries.length) continue
            }
            selectEntry(row, column, entries[column])
            revealEntry(row, column)
            return
        }
    }
    function revealEntry(row: int, column: int) {
        grid.currentIndex = row
        grid.positionViewAtIndex(row, ListView.Contain)
        const lane = grid.itemAtIndex(row)
        if (lane && board) {
            const top = lane.y + 6 + Math.floor(column / grid.columns) * 31
            if (top < grid.contentY) grid.contentY = top - 6
            else if (top + 27 > grid.contentY + grid.height) grid.contentY = top + 33 - grid.height
        }
    }
    function activateSelection() {
        if (selectedLane < 0) navigate(0, 1)
        if (!canRank) return
        const lane = visibleLanes[selectedLane]
        if (lane && ["open", "unplanned", "unscheduled", "unassigned"].includes(lane.id)) {
            const item = spans(lane)[selectedEntry]
            if (item) rank(String(item.id))
        }
    }
    property int day: 0
    property bool mapMode: true
    readonly property var timeline: planData.kind === "routes" ? planData.timeline : planData
    readonly property var axis: timeline?.model?.axis ?? {}
    readonly property var days: axis.days ?? []
    property int windowIndex: -1
    readonly property int span: windowIndex < 0 ? 1440 : 180
    readonly property int dayStart: (axis.startMinute ?? 0) + day * 1440
    readonly property int first: dayStart + Math.max(0, windowIndex) * 180
    readonly property var pressure: planData.pressure?.slice(day * 8, day * 8 + 8) ?? []
    readonly property int peak: Math.max(1, ...pressure.map(p => Math.max(p.open, p.overlapping)))
    function clock(minute: int): string {
        return String(Math.floor(minute / 60)).padStart(2, "0") + ":" + String(minute % 60).padStart(2, "0")
    }
    readonly property bool mapShown: planData.kind === "routes" && (mapMode || !planData.timeline)
    readonly property bool board: planData.kind === "assignments"
    property int boardIndex: 0
    readonly property var group: planData.boards?.[boardIndex] ?? {}
    readonly property var lanes: board ? [{label: qsTr("Unassigned"), id: "open", items: group.unassigned ?? []}].concat(group.lanes ?? []) : (timeline?.model?.lanes ?? [])
    function describe(item: var): string {
        return [item.label, item.meta, ...(item.broken ?? []).map(b => b.constraint + " · " + b.cost)].filter(x => !!x).join("   ")
    }
    readonly property var visibleLanes: {
        if (board || mapShown || !filter.trim() || !app) return lanes
        const keys = lanes.map((lane, i) => {
            const labels = (lane.items ?? []).filter(item => item.endMinute > first && item.startMinute < first + span)
                .map(item => [item.id, item.label, item.meta].join(" "))
            for (const overlay of lane.overlays ?? []) {
                if (overlay.endMinute > first && overlay.startMinute < first + span) labels.push(overlay.label)
            }
            return {title: lane.label ?? "", group: String(lane.id), detail: labels.join(" "), i: i}
        })
        return JSON.parse(app.search(filter, JSON.stringify(keys))).map(hit => lanes[hit.item.i])
    }
    /// A board lane's items that match every term of the filter.
    function filtered(items: var): var {
        if (!filter.trim() || !app)
            return items
        const keyed = items.map((item, i) => ({title: item.label ?? String(item.id), group: item.meta ?? "", detail: String(item.id), i: i}))
        return JSON.parse(app.search(filter, JSON.stringify(keyed))).map(hit => items[hit.item.i])
    }
    // Keep this JS array transformation in the JS engine. Qt 6.9.3 can stall
    // marking the AOT binding's QVariant arguments during delegate creation.
    function spans(lane) {
        if (board)
            return filtered(lane.items ?? [])
        const tracks = []
        const result = []
        for (const item of lane.items ?? []) {
            if (item.endMinute <= first || item.startMinute >= first + span)
                continue
            let track = 0
            while (track < tracks.length && tracks[track] > item.startMinute)
                ++track
            tracks[track] = item.endMinute
            result.push(Object.assign({track: track}, item))
        }
        return result
    }
    onPlanDataChanged: {
        before = subject === placed ? current : {}
        placed = subject
        current = places(planData)
        clearSelection()
        if (!planData.kind) {
            day = 0; windowIndex = -1; boardIndex = 0; mapMode = true; boardFilter.clear()
        } else {
            if (day >= (planData.timeline ?? planData).model?.axis?.days?.length) day = 0
            if (boardIndex >= (planData.boards?.length ?? 0)) boardIndex = 0
        }
    }
    // Transitions: where each item sat in the drawing before this one. An
    // item whose lane or start changed slides from there and keeps a mint
    // outline; nothing else moves. Reduce motion swaps directly.
    property var before: ({})
    /// The record these plans belong to; another record starts afresh.
    property string subject: ""
    property string placed: ""
    property var current: ({})
    readonly property bool still: !app || app.reduceMotion
    function positionKey(title: string, item: var): string {
        return JSON.stringify([title, String(item.id)])
    }
    function places(data: var): var {
        const at = {}
        const line = data.kind === "routes" ? data.timeline : data
        const groups = data.kind === "assignments" ? data.boards ?? [] : [line?.model ?? {}]
        for (const group of groups) {
            const title = data.kind === "assignments" ? group.title : ""
            for (const item of group.unassigned ?? [])
                at[positionKey(title, item)] = {lane: "open", start: null}
            for (const lane of group.lanes ?? [])
                for (const item of lane.items ?? [])
                    at[positionKey(title, item)] = {lane: lane.id, start: item.startMinute ?? null}
        }
        return at
    }
    readonly property int shownItems: board ? lanes.reduce((n, l) => n + spans(l).length, 0) : 0
    readonly property int allItems: board ? lanes.reduce((n, l) => n + (l.items ?? []).length, 0) : 0
    RowLayout {
        Layout.fillWidth: true
        Item { Layout.fillWidth: true }
        SearchField {
            id: boardFilter
            visible: !drawing.mapShown
            Layout.preferredWidth: 260
            placeholderText: Accessible.name
            sequences: drawing.searchKeys
            Accessible.name: drawing.board ? qsTr("Filter items") : qsTr("Filter lanes for this day")
            Shortcut {
                sequences: drawing.searchKeys
                enabled: boardFilter.visible && boardFilter.enabled && !boardFilter.activeFocus
                onActivated: boardFilter.forceActiveFocus()
            }
            onTextChanged: {
                drawing.filter = text
                drawing.clearSelection()
                grid.positionViewAtBeginning()
            }
            Keys.onEscapePressed: event => {
                if (text === "") { event.accepted = false; return }
                clear()
            }
        }
        Meta { visible: drawing.board && drawing.filter.trim() !== ""; text: qsTr("%1 of %2").arg(drawing.shownItems).arg(drawing.allItems) }
        Meta { visible: !drawing.board && !drawing.mapShown && !!drawing.filter.trim(); text: qsTr("%1 of %2 lanes").arg(drawing.visibleLanes.length).arg(drawing.lanes.length) }
        ComboBox {
            visible: drawing.board && count > 1
            model: drawing.planData.boards ?? []
            textRole: "title"
            currentIndex: model.length ? drawing.boardIndex : -1
            onActivated: index => drawing.boardIndex = index
        }
        StudioButton {
            visible: drawing.planData.kind === "routes" && !!drawing.planData.timeline
            text: drawing.mapMode ? qsTr("Timeline") : qsTr("Map")
            onClicked: {
                if (drawing.mapShown) {
                    const key = routeMap.stopId
                    if (!key || !drawing.revealAssignment(key)) drawing.mapMode = false
                } else {
                    const item = drawing.picked
                    drawing.mapMode = true
                    if (item) routeMap.revealStop(String(item.id))
                }
            }
        }
        ComboBox {
            visible: drawing.days.length > 0 && (!drawing.mapShown || drawing.days.length > 1)
            Accessible.name: qsTr("Day")
            model: drawing.days.map(d => d.label + "  " + (d.subLabel ?? ""))
            currentIndex: model.length ? drawing.day : -1
            onActivated: index => drawing.day = index
        }
    }
    RouteDrawing {
        onManageMaps: drawing.manageMaps()
        id: routeMap
        app: drawing.app
        canRank: drawing.canRank
        firstMinute: drawing.days.length > 1 ? drawing.dayStart : -1
        visible: drawing.mapShown
        Layout.fillHeight: true
        Layout.fillWidth: true
        routes: drawing.planData.kind === "routes" ? drawing.planData : null
        onRank: item => drawing.rank(item)
    }
    RowLayout {
        visible: !drawing.board && !drawing.mapShown
        Layout.fillWidth: true
        spacing: 0
        StudioButton {
            Layout.preferredWidth: 216
            kind: "quiet"
            text: qsTr("Show full day")
            enabled: drawing.windowIndex >= 0
            opacity: enabled ? 1 : 0
            onClicked: { drawing.windowIndex = -1; grid.forceActiveFocus(Qt.TabFocusReason) }
        }
        Repeater {
            model: drawing.windowIndex < 0 ? 8 : 6
            delegate: AbstractButton {
                id: period
                required property int index
                readonly property bool full: drawing.windowIndex < 0
                readonly property var counts: full ? drawing.pressure[index] : null
                readonly property string label: drawing.clock(full ? index * 180 : drawing.windowIndex * 180 + index * 30)
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                Layout.minimumWidth: 0
                implicitHeight: counts ? 44 : 34
                hoverEnabled: true
                Accessible.name: counts ? qsTr("%1, %2 open shifts, %3 employees with overlapping shifts. Zoom to three hours.").arg(label).arg(counts.open).arg(counts.overlapping)
                                        : full ? qsTr("Zoom to %1").arg(label) : qsTr("Show full day")
                ToolTip.visible: full && hovered
                ToolTip.delay: 450
                ToolTip.text: period.Accessible.name
                onClicked: {
                    drawing.windowIndex = full ? index : -1
                    grid.forceActiveFocus(Qt.TabFocusReason)
                }
                background: Rectangle {
                    color: period.hovered ? Theme.hover : Theme.surface
                    border.color: period.visualFocus ? Theme.mint : Theme.separator
                    Row {
                        visible: !!period.counts
                        anchors.bottom: parent.bottom
                        anchors.right: parent.right
                        anchors.margins: 4
                        spacing: 2
                        Rectangle { anchors.bottom: parent.bottom; width: 6; height: 34 * (period.counts?.open ?? 0) / drawing.peak; color: Theme.amber }
                        Rectangle { anchors.bottom: parent.bottom; width: 6; height: 34 * (period.counts?.overlapping ?? 0) / drawing.peak; color: Theme.coral }
                    }
                }
                contentItem: Column {
                    leftPadding: 6
                    topPadding: 3
                    Meta { text: period.label; color: Theme.text }
                    Meta { visible: !!period.counts; text: (period.counts?.open ?? 0) + " / " + (period.counts?.overlapping ?? 0) }
                }
            }
        }
    }
    RowLayout {
        visible: drawing.editableRoster && !!drawing.picked
        Layout.fillWidth: true
        Caption {
            Layout.fillWidth: true
            text: drawing.picked ? qsTr("Shift %1 · %2").arg(drawing.picked.id).arg(drawing.visibleLanes[drawing.selectedLane]?.label ?? "") : ""
        }
        ComboBox {
            id: destination
            Accessible.name: qsTr("Destination employee")
            visible: !!drawing.picked
            Layout.preferredWidth: 220
            model: drawing.people
            textRole: "label"
            onActivated: if (drawing.proposedLane) drawing.preview(drawing.people[currentIndex])
            currentIndex: Math.max(0, drawing.people.findIndex(p => p.id === drawing.proposedLane))
        }
        StudioButton {
            visible: destination.visible
            enabled: destination.count > 0
            text: qsTr("Preview move")
            onClicked: drawing.preview(drawing.people[destination.currentIndex])
        }
    }
    ListView {
        id: grid
        KeyNavigation.tab: drawing.editableRoster && drawing.picked ? destination : null
        readonly property int columns: Math.max(1, Math.floor((width - 216) / 168))
        objectName: "scheduleGrid"
        activeFocusOnTab: visible && count > 0
        keyNavigationEnabled: false
        Accessible.role: Accessible.List
        Accessible.name: drawing.board ? qsTr("Assignments") : qsTr("Schedule")
        Accessible.description: drawing.detail || (drawing.canRank ? qsTr("Use arrows to select a task. Enter ranks an open task.") : qsTr("Use arrows to inspect this saved plan."))
        Keys.onDownPressed: drawing.navigate(1, 0)
        Keys.onUpPressed: drawing.navigate(-1, 0)
        Keys.onRightPressed: drawing.navigate(0, 1)
        Keys.onLeftPressed: drawing.navigate(0, -1)
        Keys.onReturnPressed: drawing.activateSelection()
        Keys.onEnterPressed: drawing.activateSelection()
        Keys.onSpacePressed: drawing.activateSelection()
        Keys.onPressed: event => {
            const copying = event.matches(StandardKey.Copy)
            event.accepted = !!drawing.picked && (copying || Theme.asksForMenu(event))
            if (!event.accepted) return
            if (copying) { drawing.copyItem(drawing.picked); return }
            drawing.revealEntry(drawing.selectedLane, drawing.selectedEntry)
            const task = drawing.laneAt(drawing.selectedLane)?.taskFor(drawing.selectedEntry)
            const at = task ? task.mapToItem(grid, 0, task.height) : Qt.point(216, 0)
            itemMenu.show(drawing.itemActions(drawing.selectedLane, drawing.picked), grid, Math.max(216, at.x), at.y, true)
        }
        // One handler for every bar: a plan can hold thousands.
        TapHandler {
            acceptedButtons: Qt.RightButton
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: point => {
                const at = grid.contentItem.mapFromItem(null, point.scenePosition.x, point.scenePosition.y)
                const row = grid.indexAt(at.x, at.y)
                const task = drawing.laneAt(row)?.taskAt(point.scenePosition)
                if (!task) return
                grid.forceActiveFocus(Qt.MouseFocusReason)
                drawing.selectEntry(row, task.index, task.modelData)
                const spot = grid.mapFromItem(null, point.scenePosition.x, point.scenePosition.y)
                itemMenu.show(drawing.itemActions(row, task.modelData), grid, spot.x, spot.y)
            }
        }
        ActionMenu { id: itemMenu }
        Keys.onEscapePressed: event => {
            if (drawing.windowIndex < 0 || drawing.board) { event.accepted = false; return }
            drawing.windowIndex = -1
        }
        visible: !drawing.mapShown
        Layout.fillWidth: true
        Layout.fillHeight: true
        clip: true
        model: drawing.visibleLanes
        ScrollBar.vertical: ScrollBar {}
        delegate: Rectangle {
            id: lane
            function taskFor(entry: int): var { return bars.itemAt(entry) }
            function taskAt(scene: point): var {
                for (let i = bars.count - 1; i >= 0; --i) {
                    const bar = bars.itemAt(i)
                    if (bar?.contains(bar.mapFromItem(null, scene.x, scene.y))) return bar
                }
                return null
            }
            required property var modelData
            required property int index
            readonly property var entries: drawing.spans(modelData)
            readonly property int columns: grid.columns
            readonly property bool open: ["open", "unplanned", "unscheduled", "unassigned"].includes(modelData.id)
            readonly property int tracks: drawing.board ? Math.ceil(entries.length / columns) : entries.reduce((n, e) => Math.max(n, e.track + 1), 0)
            width: grid.width
            readonly property bool proposed: drawing.proposedLane === modelData.id && !!drawing.picked
            height: Math.max(56, (tracks + (proposed ? 1 : 0)) * 31 + 12)
            color: index % 2 ? Theme.surface : Theme.canvas
            Column {
                x: 8; y: 7; spacing: 3
                Caption {
                    width: 200
                    text: lane.modelData.label
                    color: lane.open ? Theme.amber : Theme.text
                    ToolTip.visible: truncated && nameHover.hovered
                    ToolTip.text: text
                    HoverHandler { id: nameHover }
                }
                Meta {
                    width: 200
                    color: text ? Theme.coral : Theme.faint
                    text: (lane.modelData.badges ?? []).filter(b => b.style).map(b => b.label).concat((lane.modelData.broken ?? []).map(b => b.constraint)).join(" · ")
                    ToolTip.visible: badgeHover.hovered && text !== ""
                    ToolTip.text: text
                    HoverHandler { id: badgeHover }
                }
            }
            Item {
                id: space
                x: 216; width: Math.max(1, lane.width - x); height: lane.height; clip: true
                Rectangle {
                    visible: !!drawing.picked && !drawing.showOriginal && (drawing.hoverRow >= 0 ? drawing.hoverRow === lane?.index : drawing.proposedLane === lane?.modelData.id)
                    z: 2
                    x: Math.max(0, (drawing.picked?.startMinute ?? 0) - drawing.first) * space.width / drawing.span
                    width: Math.max(3, (Math.min(drawing.picked?.endMinute ?? 0, drawing.first + drawing.span) - drawing.first) * space.width / drawing.span - x)
                    y: 6 + (lane?.proposed ? lane.tracks * 31 : 0); height: 27
                    color: Theme.raised
                    border.color: Theme.mint; border.width: 2
                    clip: true
                    Caption { anchors.centerIn: parent; text: qsTr("Proposed · %1").arg(drawing.picked?.id ?? "") }
                }
                Repeater {
                    id: ticks
                    model: drawing.board ? 0 : drawing.windowIndex < 0 ? 8 : 6
                    delegate: Rectangle { required property int index; x: space.width * index / Math.max(1, ticks.count); width: 1; height: space.height; color: Theme.separator }
                }
                Repeater {
                    model: (lane?.modelData.overlays ?? []).filter(o => o.endMinute > drawing.first && o.startMinute < drawing.first + drawing.span)
                    delegate: Rectangle {
                        required property var modelData
                        x: (modelData.startMinute - drawing.first) * (space?.width ?? 0) / drawing.span
                        width: (modelData.endMinute - modelData.startMinute) * (space?.width ?? 0) / drawing.span
                        height: space.height
                        color: modelData.tone === "emerald" ? Theme.raised : Theme.hover
                        Rectangle { width: parent.width; height: 2; color: parent.modelData.tone === "emerald" ? Theme.mint : Theme.faint }
                        Meta { x: Math.max(3, -parent.x + 3); y: 2; text: parent.modelData.label ?? ""; color: Theme.muted }
                    }
                }
                Repeater {
                    id: bars
                    model: lane.entries
                    delegate: AbstractButton {
                        id: task
                        focusPolicy: Qt.NoFocus
                        // A bar can outlive its row for one update while the rows change,
                        // so anything that also follows the drawing must allow for that.
                        readonly property bool selected: drawing.selectedLane === lane?.index && drawing.selectedEntry === index
                        required property var modelData
                        required property int index
                        readonly property var was: drawing.before[drawing.positionKey(drawing.board ? drawing.group.title ?? "" : "", modelData)]
                        readonly property bool moved: !!was && !!lane && (was.lane !== (lane.open && drawing.board ? "open" : lane.modelData.id)
                                                                || (!drawing.board && was.start !== modelData.startMinute))
                        property real shift: 0
                        transform: Translate { x: task.shift }
                        NumberAnimation { id: slide; target: task; property: "shift"; to: 0; duration: 420; easing.type: Easing.OutCubic }
                        Component.onCompleted: {
                            if (!moved || drawing.still || drawing.board || was.start === null)
                                return
                            shift = (was.start - modelData.startMinute) * space.width / drawing.span
                            slide.start()
                        }
                        readonly property color ink: lane?.open || modelData.tone === "rose" || modelData.broken?.length ? Theme.coral : modelData.tone === "amber" ? Theme.amber : Theme.mint
                        readonly property int columns: lane?.columns ?? 1
                        readonly property real room: space?.width ?? 0
                        x: drawing.board ? index % columns * room / columns : Math.max(0, modelData.startMinute - drawing.first) * room / drawing.span
                        y: 6 + 31 * (drawing.board ? Math.floor(index / columns) : modelData.track)
                        width: drawing.board ? room / columns - 4 : Math.max(3, (Math.min(modelData.endMinute, drawing.first + drawing.span) - Math.max(drawing.first, modelData.startMinute)) * room / drawing.span - 1)
                        height: 27
                        text: modelData.label ?? String(modelData.id)
                        Accessible.name: text
                        Accessible.description: drawing.describe(modelData)
                        Accessible.selected: selected
                        hoverEnabled: true
                        ToolTip.visible: hovered && !moveDrag.active
                        opacity: selected && drawing.proposedLane && !drawing.showOriginal ? 0.35 : 1
                        DragHandler {
                            id: moveDrag
                            enabled: drawing.editableRoster
                            target: null
                            xAxis.enabled: false
                            onCentroidChanged: {
                                if (!active) return
                                const pt = task.mapToItem(grid.contentItem, centroid.position.x, centroid.position.y)
                                drawing.hoverRow = grid.indexAt(pt.x, pt.y)
                            }
                            onActiveChanged: {
                                if (active) {
                                    grid.forceActiveFocus(Qt.MouseFocusReason)
                                    drawing.selectEntry(lane.index, task.index, task.modelData)
                                } else {
                                    const row = drawing.hoverRow
                                    drawing.hoverRow = -1
                                    if (row >= 0) drawing.preview(drawing.visibleLanes[row])
                                }
                            }
                        }
                        ToolTip.text: drawing.describe(modelData)
                        onClicked: {
                            grid.forceActiveFocus(Qt.MouseFocusReason)
                            drawing.selectEntry(lane.index, index, modelData)
                            if (lane.open && drawing.canRank) drawing.rank(String(modelData.id))
                        }
                        background: Rectangle {
                            color: task.hovered || task.selected ? Theme.hover : Theme.raised
                            border.color: task.selected ? Theme.text : task.moved ? Theme.mint : "transparent"
                            border.width: 1
                            Rectangle { width: 2; height: parent.height; color: task.ink }
                        }
                        contentItem: Caption { color: task.ink; leftPadding: 6; verticalAlignment: Text.AlignVCenter; text: task.text }
                    }
                }
            }
        }
    }
    Caption {
        Layout.fillWidth: true
        visible: text !== ""
        color: grid.activeFocus ? Theme.mint : Theme.muted
        text: drawing.detail
        wrapMode: Text.WordWrap
        elide: Text.ElideNone
    }
}
