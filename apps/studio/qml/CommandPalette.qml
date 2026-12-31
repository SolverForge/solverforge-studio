pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Controls.impl
import QtQuick.Layouts
import ai.solverforge.studio

// The command palette (Ctrl+P): every destination, command, model, dataset,
// constraint and run, found by fuzzy search. Ranking
// is Rust's (`AppController.search`); this file only draws and routes.
WorkPage {
    id: palette

    required property AppController app
    /// Static entries the window owns: destinations and commands.
    property var commands: []
    property bool localOnly: false
    property string prompt: qsTr("Search everything")
    /// An entry's own actions, by the action that opens it; see ActionMenu.
    property var offers: () => []
    property var models: []
    property var datasets: []
    property var constraints: []
    property var runs: []
    readonly property var catalog: localOnly ? commands : commands.concat(models, datasets, constraints, runs)
    property var results: []
    property int generation: 0
    readonly property string requestPrefix: "palette:" + generation + ":"

    /// Asks the window to carry out an entry's action.
    signal activated(var action)

    function openWith(query: string) {
        open()
        field.text = query
        field.cursorPosition = query.length
        rank()
    }
    function reload() {
        ++generation
        models = []
        runs = []
        datasets = []
        constraints = []
        palette.app.workbench(requestPrefix + "models", "workbench.models", "{}")
        palette.app.workbench(requestPrefix + "runs", "workbench.runs", "{}")
    }
    function rank() {
        results = JSON.parse(palette.app.search(field.text, JSON.stringify(catalog)))
        list.currentIndex = results.length > 0 ? 0 : -1
    }
    function choose(index: int) {
        if (index < 0 || index >= results.length)
            return
        const action = results[index].item.action
        close()
        activated(action)
    }
    // Matched letters in mint; the title is escaped before it is marked up.
    function marked(text: string, hits: var): string {
        const on = new Set(hits)
        const escape = c => c === "&" ? "&amp;" : c === "<" ? "&lt;" : c === ">" ? "&gt;" : c
        return Array.from(text).map((c, i) => on.has(i)
            ? "<font color=\"" + Theme.mint + "\"><b>" + escape(c) + "</b></font>" : escape(c)).join("")
    }

    origin: qsTr("Studio")
    destinationName: palette.localOnly ? qsTr("Projects") : qsTr("Search")
    topInset: 0
    onOpened: {
        field.text = ""
        if (!localOnly) reload()
        rank()
        field.forceActiveFocus()
    }
    onCatalogChanged: if (activePage) rank()

    Connections {
        target: palette.app
        function onWorkbenchReply(tag: string, text: string) {
            // The project switcher shares the controller but never loads models.
            if (palette.localOnly || !tag.startsWith(palette.requestPrefix))
                return
            const operation = tag.slice(palette.requestPrefix.length)
            const reply = JSON.parse(text)
            if (reply.ok !== true)
                return
            if (operation === "models") {
                palette.models = reply.models.map(m => ({
                    title: m.name, group: qsTr("Model"), detail: m.summary ?? "",
                    icon: "shapes", action: {kind: "model", model: m.id}
                }))
                reply.models.forEach(m => palette.app.workbench(palette.requestPrefix + "model", "workbench.model",
                                                                     JSON.stringify({model: m.id})))
            } else if (operation === "model") {
                const m = reply.model
                palette.datasets = palette.datasets.concat(m.datasets.map(d => ({
                    title: d.name, group: qsTr("Dataset"), detail: [m.name, ...(d.tags ?? []), d.id].join(" · "),
                    icon: "database", action: {kind: "dataset", model: m.id, dataset: d.id}
                })))
                palette.constraints = palette.constraints.concat(m.constraints.map(c => ({
                    title: c.name, group: qsTr("Constraint"), detail: m.name + " · " + c.level + " · " + c.group,
                    icon: "sliders-horizontal", action: {kind: "model", model: m.id}
                })))
            } else if (operation === "runs") {
                palette.runs = reply.runs.map(r => ({
                    title: r.label ?? qsTr("%1 of %2").arg(r.kind === "solve" ? qsTr("Solve") : qsTr("Evaluate"))
                                                       .arg(r.dataset_name ?? r.dataset),
                    group: qsTr("Run"),
                    detail: [r.status, r.score ?? "", Theme.when(r.created_at)].filter(s => s !== "").join(" · "),
                    icon: "activity", action: {kind: "run", model: r.model, run: r.id}
                }))
            }
        }
    }

    body: ColumnLayout {
        id: contentColumn

        spacing: 0

        RowLayout {
            Layout.fillWidth: true
            Layout.preferredHeight: 56
            Layout.leftMargin: Theme.space(3)
            Layout.rightMargin: Theme.space(3)
            spacing: Theme.space(3)

            IconImage {
                Layout.preferredHeight: 18
                Layout.preferredWidth: 18
                color: Theme.muted
                source: "../assets/icons/search.svg"
                sourceSize: Qt.size(18, 18)
            }

            TextField {
                id: field

                Layout.fillWidth: true
                Accessible.name: palette.prompt
                background: null
                color: Theme.text
                font.pixelSize: Theme.sizeTitle
                placeholderText: palette.prompt
                placeholderTextColor: Theme.faint
                selectByMouse: true
                onTextEdited: palette.rank()

                Keys.onDownPressed: list.currentIndex = Math.min(list.currentIndex + 1, palette.results.length - 1)
                Keys.onUpPressed: list.currentIndex = Math.max(list.currentIndex - 1, 0)
                Keys.onReturnPressed: palette.choose(list.currentIndex)
                Keys.onEnterPressed: palette.choose(list.currentIndex)
                Keys.onEscapePressed: palette.close()
                Keys.onPressed: event => {
                    const row = list.currentItem
                    event.accepted = Theme.asksForMenu(event) && !!row
                    if (!event.accepted) return
                    list.positionViewAtIndex(list.currentIndex, ListView.Contain)
                    entryMenu.show(palette.offers.call(palette, palette.results[list.currentIndex].item.action), list, Theme.space(8), row.y + row.height - list.contentY, true)
                }
                ActionMenu { id: entryMenu }
            }

            Text {
                color: Theme.faint
                font.family: palette.app.monoFamily
                font.pixelSize: Theme.sizeMeta
                text: palette.results.length
            }
        }

        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: Theme.separator }

        ListView {
            id: list

            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: palette.results.length > 0
            boundsBehavior: Flickable.StopAtBounds
            clip: true
            highlightMoveDuration: 0
            model: palette.results

            ScrollBar.vertical: ScrollBar {}

            delegate: Rectangle {
                id: entry

                required property var modelData
                required property int index
                readonly property bool current: ListView.isCurrentItem

                width: ListView.view.width
                height: 48
                color: current ? Theme.raised : hover.hovered ? Theme.hover : "transparent"
                Accessible.name: modelData.item.title + (modelData.item.action.kind === "session" ? ", " + modelData.item.icon : "")
                Accessible.role: Accessible.ListItem

                HoverHandler { id: hover }
                TapHandler { onTapped: palette.choose(entry.index) }
                ContextArea { actions: () => palette.offers.call(palette, entry.modelData.item.action); onOpening: list.currentIndex = entry.index }

                Rectangle { width: 2; height: parent.height; color: Theme.mint; visible: entry.current }

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: Theme.space(3)
                    anchors.rightMargin: Theme.space(3)
                    spacing: Theme.space(3)

                    IconImage {
                        Layout.preferredHeight: 16
                        Layout.preferredWidth: 16
                        color: entry.modelData.item.action.kind === "session" ? "transparent" : entry.current ? Theme.mint : Theme.faint
                        source: "../assets/icons/" + entry.modelData.item.icon + ".svg"
                        sourceSize: Qt.size(16, 16)
                    }

                    Column {
                        Layout.fillWidth: true
                        spacing: 1

                        Text {
                            width: parent.width
                            color: Theme.text
                            elide: Text.ElideRight
                            font.pixelSize: Theme.sizeUi
                            text: palette.marked(entry.modelData.item.title, entry.modelData.hits)
                            textFormat: Text.StyledText
                        }

                        Text {
                            width: parent.width
                            color: Theme.faint
                            elide: Text.ElideRight
                            font.pixelSize: Theme.sizeMeta
                            text: entry.modelData.item.displayDetail ?? entry.modelData.item.detail ?? ""
                            textFormat: Text.PlainText
                            visible: text !== ""
                        }
                    }

                    Keycap {
                        sequence: entry.modelData.item.shortcut ?? ""
                        visible: sequence !== ""
                    }

                    Text {
                        color: entry.current ? Theme.mint : Theme.faint
                        font.pixelSize: Theme.sizeMeta
                        text: entry.modelData.item.group
                    }
                }
            }
        }

        Text {
            Layout.margins: Theme.space(3)
            color: Theme.muted
            font.pixelSize: Theme.sizeUi
            text: qsTr("Nothing matches every term.")
            visible: palette.results.length === 0
        }
        Item { Layout.fillHeight: true; visible: !list.visible }
    }
}
