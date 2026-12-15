pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls
import ai.solverforge.studio

ColumnLayout {
    id: drawing
    required property var planData
    /// Answers the desktop search for the board filter.
    property AppController app: null
    property string filter: ""
    signal rank(string item)
    property string detail: ""
    property int day: 0
    property bool mapMode: true
    readonly property var timeline: planData.kind === "routes" ? planData.timeline : planData
    readonly property var axis: timeline?.model?.axis ?? {}
    readonly property var days: axis.days ?? []
    readonly property int first: (axis.startMinute ?? 0) + day * 1440
    readonly property bool mapShown: planData.kind === "routes" && mapMode
    readonly property bool board: planData.kind === "assignments"
    property int boardIndex: 0
    readonly property var group: planData.boards?.[boardIndex] ?? {}
    readonly property var lanes: board ? [{label: qsTr("Unassigned"), id: "open", items: group.unassigned ?? []}].concat(group.lanes ?? []) : (timeline?.model?.lanes ?? [])
    function describe(item: var): string {
        return [item.label, item.meta, ...(item.broken ?? []).map(b => b.constraint + " · " + b.cost)].filter(x => !!x).join("   ")
    }
    /// A board lane's items that match every term of the filter.
    function filtered(items: var): var {
        if (!filter.trim() || !app)
            return items
        const keyed = items.map((item, i) => ({title: item.label ?? String(item.id), group: item.meta ?? "", detail: "", i: i}))
        return JSON.parse(app.search(filter, JSON.stringify(keyed))).map(hit => items[hit.item.i])
    }
    function spans(lane: var): var {
        if (board)
            return filtered(lane.items ?? [])
        const tracks = []
        const result = []
        for (const item of lane.items ?? []) {
            if (item.endMinute <= first || item.startMinute >= first + 1440)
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
        before = current
        current = places(planData)
        detail = ""
        if (!planData.kind) {
            day = 0; boardIndex = 0; mapMode = true; boardFilter.clear()
        } else {
            if (day >= (planData.timeline ?? planData).model?.axis?.days?.length) day = 0
            if (boardIndex >= (planData.boards?.length ?? 0)) boardIndex = 0
        }
    }
    // Transitions: where each item sat in the drawing before this one. An
    // item whose lane or start changed slides from there and keeps a mint
    // outline; nothing else moves. Reduce motion swaps directly.
    property var before: ({})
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
        Heading { Layout.fillWidth: true; text: drawing.planData.title ?? "" }
        TextField {
            id: boardFilter
            visible: drawing.board
            Layout.preferredWidth: 260
            placeholderText: qsTr("Filter items")
            Accessible.name: qsTr("Filter items")
            onTextChanged: drawing.filter = text
            Keys.onEscapePressed: event => {
                if (text === "") { event.accepted = false; return }
                clear()
            }
        }
        Meta { visible: drawing.board && drawing.filter.trim() !== ""; text: qsTr("%1 of %2").arg(drawing.shownItems).arg(drawing.allItems) }
        ComboBox {
            visible: drawing.board && count > 1
            model: drawing.planData.boards ?? []
            textRole: "title"
            currentIndex: drawing.boardIndex
            onActivated: index => drawing.boardIndex = index
        }
        StudioButton {
            visible: drawing.planData.kind === "routes"
            text: drawing.mapMode ? qsTr("Timeline") : qsTr("Map")
            onClicked: drawing.mapMode = !drawing.mapMode
        }
        ComboBox {
            visible: drawing.days.length > 0 && (!drawing.mapShown || drawing.days.length > 1)
            Accessible.name: qsTr("Day")
            model: drawing.days.map(d => d.label + "  " + (d.subLabel ?? ""))
            currentIndex: drawing.day
            onActivated: index => drawing.day = index
        }
    }
    Caption { Layout.fillWidth: true; text: drawing.planData.subtitle ?? "" }
    RouteDrawing {
        app: drawing.app
        firstMinute: drawing.days.length > 1 ? drawing.first : -1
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
        Meta { Layout.preferredWidth: 216; text: drawing.timeline?.label ?? "" }
        Repeater {
            model: 8
            delegate: Meta { required property int index; Layout.fillWidth: true; Layout.preferredWidth: 1; text: String(index * 3).padStart(2, "0") + ":00" }
        }
    }
    ListView {
        id: grid
        visible: !drawing.mapShown
        Layout.fillWidth: true
        Layout.fillHeight: true
        clip: true
        model: drawing.lanes
        ScrollBar.vertical: ScrollBar {}
        delegate: Rectangle {
            id: lane
            required property var modelData
            required property int index
            readonly property var entries: drawing.spans(modelData)
            readonly property int columns: Math.max(1, Math.floor(space.width / 168))
            readonly property bool open: ["open", "unplanned", "unscheduled", "unassigned"].includes(modelData.id)
            readonly property int tracks: drawing.board ? Math.ceil(entries.length / columns) : entries.reduce((n, e) => Math.max(n, e.track + 1), 0)
            width: grid.width
            height: Math.max(56, tracks * 31 + 12)
            color: index % 2 ? Theme.surface : Theme.canvas
            Column {
                x: 8; y: 7; spacing: 3
                Caption { width: 200; text: lane.modelData.label; color: lane.open ? Theme.amber : Theme.text }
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
                Repeater {
                    model: drawing.board ? 0 : 8
                    delegate: Rectangle { required property int index; x: space.width * index / 8; width: 1; height: space.height; color: Theme.separator }
                }
                Repeater {
                    model: (lane.modelData.overlays ?? []).filter(o => o.endMinute > drawing.first && o.startMinute < drawing.first + 1440)
                    delegate: Rectangle {
                        required property var modelData
                        x: (modelData.startMinute - drawing.first) * space.width / 1440
                        width: (modelData.endMinute - modelData.startMinute) * space.width / 1440
                        height: space.height
                        color: modelData.tone === "emerald" ? "#245ac599" : "#385b6874"
                        Meta { x: Math.max(3, -parent.x + 3); y: 2; text: parent.modelData.label ?? ""; color: Theme.muted }
                    }
                }
                Repeater {
                    model: lane.entries
                    delegate: AbstractButton {
                        id: task
                        required property var modelData
                        required property int index
                        readonly property var was: drawing.before[drawing.positionKey(drawing.board ? drawing.group.title ?? "" : "", modelData)]
                        readonly property bool moved: !!was && (was.lane !== (lane.open && drawing.board ? "open" : lane.modelData.id)
                                                                || (!drawing.board && was.start !== modelData.startMinute))
                        property real shift: 0
                        transform: Translate { x: task.shift }
                        NumberAnimation { id: slide; target: task; property: "shift"; to: 0; duration: 420; easing.type: Easing.OutCubic }
                        Component.onCompleted: {
                            if (!moved || drawing.still || drawing.board || was.start === null)
                                return
                            shift = (was.start - modelData.startMinute) * space.width / 1440
                            slide.start()
                        }
                        readonly property color ink: lane.open || modelData.tone === "rose" || modelData.broken?.length ? Theme.coral : modelData.tone === "amber" ? Theme.amber : Theme.mint
                        x: drawing.board ? index % lane.columns * space.width / lane.columns : (modelData.startMinute - drawing.first) * space.width / 1440
                        y: 6 + 31 * (drawing.board ? Math.floor(index / lane.columns) : modelData.track)
                        width: drawing.board ? space.width / lane.columns - 4 : Math.max(3, (modelData.endMinute - modelData.startMinute) * space.width / 1440 - 1)
                        height: 27
                        text: modelData.label ?? String(modelData.id)
                        Accessible.name: text
                        hoverEnabled: true
                        ToolTip.visible: hovered
                        ToolTip.text: drawing.describe(modelData)
                        onClicked: { drawing.detail = drawing.describe(modelData); if (lane.open) drawing.rank(String(modelData.id)) }
                        background: Rectangle {
                            color: Qt.alpha(task.ink, task.hovered || task.visualFocus ? 0.35 : 0.15)
                            border.color: task.moved ? Theme.mint : "transparent"
                            border.width: 1
                            Rectangle { width: 2; height: parent.height; color: task.ink }
                        }
                        contentItem: Caption { color: task.ink; leftPadding: 6; verticalAlignment: Text.AlignVCenter; text: task.text }
                    }
                }
            }
        }
    }
    Caption { Layout.fillWidth: true; text: drawing.detail || qsTr("Select an open item to rank placements."); wrapMode: Text.WordWrap; elide: Text.ElideNone }
}
