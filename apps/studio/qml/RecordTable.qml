pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import ai.solverforge.studio

// Records of one kind: sortable columns, one selection kept by identity and
// the whole keyboard. A page supplies the rows and draws the selected one.
Rectangle {
    id: table

    required property string name
    /// {key, title, width, fill, end, mono, kind, above, sort}. `above` hides
    /// the column in a narrower table; `kind` is text, score, mix, state or digest.
    required property var columns
    /// Plain records with an `id`. `pinned` rows stay first; `tails` and
    /// `inks` add a quiet suffix or a colour to a column's text.
    property var rows: []
    property string order: ""
    property bool descending: true
    property string selected: ""
    property var marked: []
    readonly property var row: shown.find(r => r.id === selected) ?? null
    readonly property int line: Theme.control + 2
    readonly property real wanted: heads.height + Math.max(4, shown.length) * line
    property alias contentY: list.contentY
    /// Selection follows the rows; a page that loads later keeps its own.
    property bool settled: true

    /// What the selected row offers, for its menu and its keys; see ActionMenu.
    /// An action's own `sequence` works here when it is Del, F2 or Ctrl+C.
    property var actions: []

    signal activated(var row)
    signal markToggled(var row)
    /// The name of a row was changed where it stands.
    signal renamed(var row, string name)

    function perform(sequence: string): bool {
        if (!row) return false
        const action = actions.find(a => a?.sequence === sequence)
        if (!action || action.applies === false || action.enabled === false) return false
        action.run()
        return true
    }
    function openMenu(x: real, y: real, keyboard: bool) {
        menu.show(actions, list, x, y - list.contentY, keyboard)
    }
    /// Edit the selected row's name in place.
    function rename() {
        const place = at.name
        if (!row || !place) return
        list.positionViewAtIndex(list.currentIndex, ListView.Contain)
        naming.x = place.x + Theme.space(1)
        naming.y = heads.height + (list.currentItem?.y ?? 0) - list.contentY
        naming.width = Math.min(480, place.w - Theme.space(2))
        naming.height = line
        naming.begin(row, row.name)
    }

    function grab() { list.forceActiveFocus() }
    function select(index: int) {
        if (index < 0 || index >= shown.length) return
        selected = shown[index].id
        list.currentIndex = index
        list.positionViewAtIndex(index, ListView.Contain)
    }
    function place(y: real) {
        list.forceLayout()
        list.contentY = Math.max(0, Math.min(y, list.contentHeight - list.height))
    }
    function sortBy(key: string) {
        if (order === key) descending = !descending
        else { order = key; descending = false }
    }
    readonly property var shown: {
        const column = columns.find(c => c.key === order)
        if (!column) return rows
        const value = column.sort ?? (r => r[column.key])
        const compare = (a, b) => {
            const x = value(a), y = value(b)
            if (typeof x === "number" && typeof y === "number") return x - y
            return String(x ?? "").localeCompare(String(y ?? ""))
        }
        return rows.map((r, i) => ({r, i})).sort((a, b) => Number(!!b.r.pinned) - Number(!!a.r.pinned)
            || (descending ? compare(b.r, a.r) : compare(a.r, b.r)) || a.i - b.i).map(x => x.r)
    }
    onShownChanged: {
        const y = list.contentY
        list.model = shown
        place(y)
        const lost = settled && !shown.some(r => r.id === selected)
        if (lost) selected = shown[0]?.id ?? ""
        list.currentIndex = shown.findIndex(r => r.id === selected)
        if (lost) list.positionViewAtBeginning()
    }
    onSelectedChanged: list.currentIndex = shown.findIndex(r => r.id === selected)

    readonly property var at: {
        const seen = columns.filter(c => !c.above || width > c.above)
        const rest = width - Theme.space(3) - seen.reduce((sum, c) => sum + (c.fill ? 0 : c.width), 0)
        const placed = {}
        let x = 0
        for (const c of seen) {
            const w = c.fill ? Math.max(c.width, rest) : c.width
            placed[c.key] = {x, w}
            x += w
        }
        return placed
    }

    color: Theme.surface
    clip: true

    ListView {
        id: list
        objectName: "recordTable"
        anchors.fill: parent
        anchors.topMargin: heads.height
        clip: true
        focus: true
        activeFocusOnTab: true
        keyNavigationEnabled: false
        boundsBehavior: Flickable.StopAtBounds
        highlightMoveDuration: 0
        reuseItems: true
        ScrollBar.vertical: ScrollBar {}
        Accessible.role: Accessible.Table
        Accessible.name: table.name
        Accessible.description: table.row ? table.columns.map(c => table.words(table.row, c)).filter(Boolean).join(", ") : ""
        Keys.onPressed: event => {
            if (event.matches(StandardKey.Copy)) { event.accepted = table.perform("Ctrl+C"); return }
            if (event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier)) { event.accepted = false; return }
            const page = Math.max(1, Math.floor(height / table.line) - 1)
            switch (event.key) {
            case Qt.Key_Down: table.select(Math.min(count - 1, currentIndex + 1)); break
            case Qt.Key_Up: table.select(Math.max(0, currentIndex - 1)); break
            case Qt.Key_PageDown: table.select(Math.min(count - 1, currentIndex + page)); break
            case Qt.Key_PageUp: table.select(Math.max(0, currentIndex - page)); break
            case Qt.Key_Home: table.select(0); break
            case Qt.Key_End: table.select(count - 1); break
            case Qt.Key_Return:
            case Qt.Key_Enter: if (table.row) table.activated(table.row); break
            case Qt.Key_Space: if (table.row) table.markToggled(table.row); break
            case Qt.Key_Delete: event.accepted = table.perform("Del"); return
            case Qt.Key_F2: event.accepted = table.perform("F2"); return
            default:
                event.accepted = Theme.asksForMenu(event) && !!table.row
                if (event.accepted) {
                    positionViewAtIndex(currentIndex, ListView.Contain)
                    table.openMenu(Theme.space(3), (currentItem?.y ?? 0) + table.line, true)
                }
                return
            }
            event.accepted = true
        }

        delegate: Rectangle {
            id: item
            required property var modelData
            required property int index
            readonly property bool current: table.selected === modelData.id
            width: ListView.view?.width ?? 0
            height: table.line
            color: current ? Theme.raised : hover.hovered ? Theme.hover : Theme.surface
            Accessible.role: Accessible.Row
            Accessible.selected: current
            Accessible.name: table.columns.map(c => table.words(modelData, c)).filter(Boolean).join(", ")
            HoverHandler { id: hover }
            TapHandler {
                id: tap
                acceptedButtons: Qt.LeftButton | Qt.RightButton
                onTapped: (point, button) => {
                    list.forceActiveFocus()
                    table.select(item.index)
                    if (button === Qt.RightButton) table.openMenu(point.position.x, item.y + point.position.y, false)
                    else if (tap.point.modifiers & (Qt.ControlModifier | Qt.ShiftModifier)) table.markToggled(item.modelData)
                }
                onDoubleTapped: table.activated(item.modelData)
            }
            Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Theme.separator }
            Rectangle { width: 2; height: parent.height; color: Theme.mint; visible: item.current }
            Repeater {
                model: table.columns
                delegate: Loader {
                    id: slot
                    required property var modelData
                    required property int index
                    readonly property var place: table.at[modelData.key] ?? null
                    readonly property var record: item.modelData
                    readonly property bool first: index === 0
                    /// Qt's software renderer draws a shape wholly outside a clip.
                    readonly property bool seen: item.y + 6 + 22 > list.contentY && item.y + 6 < list.contentY + list.height
                    active: !!place
                    x: place?.x ?? 0
                    width: place?.w ?? 0
                    height: table.line - 1
                    sourceComponent: modelData.kind === "score" ? score : modelData.kind === "mix" ? mix
                                   : modelData.kind === "state" ? mark : modelData.kind === "digest" ? digest : text
                }
            }
        }
    }
    ActionMenu { id: menu }
    NameEditor { id: naming; onRenamed: (record, name) => table.renamed(record, name) }
    // After the rows, so Tab reaches them first.
    Item {
        id: heads
        width: parent.width
        height: 28
        Repeater {
            model: table.columns
            delegate: ColumnHead {
                required property var modelData
                x: table.at[modelData.key]?.x ?? 0
                width: table.at[modelData.key]?.w ?? 0
                text: modelData.title ?? ""
                inset: Theme.space(3)
                enabled: !!modelData.title
                alignEnd: !!modelData.end
                sorted: table.order === modelData.key
                descending: table.descending
                onClicked: table.sortBy(modelData.key)
            }
        }
        Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Theme.separator }
    }
    component Slot: Item {
        readonly property var column: (parent as Loader)?.modelData ?? null // qmllint disable missing-property
        readonly property var record: (parent as Loader)?.record ?? null // qmllint disable missing-property
        readonly property var value: column && record ? record[column.key] : null
        readonly property bool seen: (parent as Loader)?.seen ?? true // qmllint disable missing-property
    }
    Component {
        id: text
        Slot {
            id: words
            readonly property string tail: record?.tails?.[column?.key] ?? ""
            HoverHandler { id: over }
            ToolTip.visible: over.hovered && label.truncated
            ToolTip.delay: 400
            ToolTip.text: label.text
            Text {
                id: label
                anchors.fill: parent
                leftPadding: Theme.space(3)
                rightPadding: Theme.space(2) + (rest.visible ? rest.width : 0)
                verticalAlignment: Text.AlignVCenter
                horizontalAlignment: words.column?.end ? Text.AlignRight : Text.AlignLeft
                color: words.record?.inks?.[words.column?.key] ?? (words.column?.quiet ? Theme.muted : Theme.text)
                font.family: words.column?.mono ? "JetBrains Mono" : Theme.desktop?.bodyFamily ?? "Mona Sans"
                font.pixelSize: Theme.sizeUi
                elide: Text.ElideRight
                textFormat: Text.PlainText
                text: words.value ?? ""
            }
            Meta {
                id: rest
                visible: words.tail !== ""
                x: Math.min(label.contentWidth + Theme.space(5), words.width - width)
                anchors.verticalCenter: parent.verticalCenter
                rightPadding: Theme.space(2)
                color: words.record?.inks?.tail ?? Theme.faint
                text: words.tail
            }
        }
    }
    Component {
        id: score
        Slot { id: scored; ScoreReadout { x: Theme.space(3); anchors.verticalCenter: parent.verticalCenter; visible: value !== ""; value: scored.value ?? "" } }
    }
    Component {
        id: mix
        Slot {
            id: mixed
            ConstraintMix {
                anchors.verticalCenter: parent.verticalCenter
                compact: mixed.width < 240
                hard: mixed.value?.hard ?? 0
                medium: mixed.value?.medium ?? 0
                soft: mixed.value?.soft ?? 0
            }
        }
    }
    Component {
        id: mark
        Slot { id: marked; Octagon { visible: !!marked.value && marked.seen; x: 11; anchors.verticalCenter: parent.verticalCenter; status: marked.value ?? ""; feasible: marked.record?.feasible ?? null } }
    }
    Component {
        id: digest
        Slot { id: digested; Digest { x: Theme.space(3); anchors.verticalCenter: parent.verticalCenter; digest: digested.value ?? "" } }
    }
    /// A cell as words, for screen readers and tooltips.
    function words(record: var, column: var): string {
        const value = record?.[column.key]
        if (value === null || value === undefined) return ""
        if (column.kind === "mix") return qsTr("%1 constraints").arg(value.hard + value.medium + value.soft)
        return [String(value), record.tails?.[column.key]].filter(Boolean).join(" ")
    }
}
