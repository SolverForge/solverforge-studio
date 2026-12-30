pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// Keep the version labels fixed while the dataset columns scroll.
Flickable {
    id: grid
    required property var versions
    required property var datasets
    required property var report
    required property int repeats
    required property int seconds
    required property string selectedRun
    required property bool frontierOnly
    signal addInput(Item at)
    signal addVersion(Item at)
    signal dropDataset(string key)
    signal dropVersion(int index)
    signal selectRun(string key)
    signal inspect(string model, string run)
    function runActions(model: string, sample: var): var {
        return !sample ? [] : [{text: qsTr("Open run"), icon: "maximize-2", run: () => inspect(model, sample.run_id)},
                               {text: qsTr("Copy ID"), icon: "copy", run: () => Theme.desktop?.copyText(sample.run_id)}]
    }
    readonly property int addWidth: report ? 0 : 124
    readonly property int labelWidth: Math.min(256, Math.floor(width * 0.33))
    readonly property int pitch: Math.max(284, Math.floor((width - labelWidth - 12 - addWidth) / Math.max(1, datasets.length)))
    /// Repeats wrap instead of shrinking: a small octagon reads as a circle.
    readonly property int perLine: Math.max(1, Math.floor((pitch - 32) / 27))
    readonly property int rowHeight: (report ? 132 : 92) + (Math.ceil(Math.max(1, repeats) / perLine) - 1) * 29
    readonly property int header: 58
    /// No version leads until every run is in and checked.
    readonly property bool settled: !!report && !(report.statuses?.queued || report.statuses?.solving || report.awaiting_judge)
    function tied(place: int): bool { return (report?.ranking ?? []).filter(r => r.place === place).length > 1 }
    readonly property var cells: (report?.cells ?? []).concat(report?.final?.cells ?? [])
    contentWidth: labelWidth + datasets.length * pitch + 12 + addWidth
    contentHeight: header + rowHeight * versions.length + 12 + (report ? 0 : 40)
    boundsBehavior: Flickable.StopAtBounds
    clip: true
    ScrollBar.horizontal: ScrollBar {}
    ScrollBar.vertical: ScrollBar {}
    Repeater {
        model: grid.datasets
        delegate: Item {
            id: dataset
            required property int index
            required property var modelData
            x: grid.labelWidth + index * grid.pitch
            width: grid.pitch - 8
            height: grid.contentHeight
            readonly property bool held: !!modelData.held_out
            readonly property var records: grid.cells.filter(c => c.dataset_id === modelData.id)
            readonly property int lastPlace: {
                let last = 1
                for (const cell of records) {
                    for (const row of cell.samples)
                        last = Math.max(last, row.quality_place ?? 1)
                }
                return last
            }
            Rectangle {
                visible: dataset.held && !dataset.records.length
                y: grid.header
                width: parent.width
                height: Math.max(0, grid.rowHeight * grid.versions.length - 8)
                color: Theme.canvas
                border.color: Theme.separator
                Column {
                    x: 12; y: 12; spacing: 6
                    Caption { color: Theme.text; text: qsTr("Held out") }
                    Meta { text: qsTr("Final run only") }
                }
            }
            Repeater {
                model: dataset.held && !dataset.records.length ? 0 : grid.versions.length
                delegate: AbstractButton {
                    id: tile
                    required property int index
                    readonly property var cell: dataset.records.find(c => c.column === index)
                    readonly property bool missing: !!grid.report?.evidence_gaps?.some(g => g.dataset === dataset.modelData.id && g.column === index)
                    readonly property var samples: cell?.samples ?? []
                    readonly property var eligible: grid.frontierOnly ? samples.filter(s => s.frontier === true) : samples
                    readonly property var current: eligible.find(s => s.run_id === grid.selectedRun)
                    readonly property bool selected: !!current
                    readonly property var pick: current ?? eligible.find(s => s.run_id === cell?.best?.run_id) ?? eligible[0]
                    readonly property var pair: cell?.paired
                    readonly property bool onScreen: y + height > grid.contentY && y < grid.contentY + grid.height
                        // A tile can outlive its column for one update.
                        && !!dataset && dataset.x + width > grid.contentX && dataset.x < grid.contentX + grid.width
                    y: grid.header + index * grid.rowHeight
                    width: dataset.width
                    height: grid.rowHeight - 8
                    hoverEnabled: true
                    enabled: !grid.report || !!pick
                    opacity: enabled || missing ? 1 : 0.35
                    focusPolicy: grid.report ? Qt.StrongFocus : Qt.NoFocus
                    Accessible.role: grid.report ? Accessible.Button : Accessible.StaticText
                    Accessible.name: grid.report ? qsTr("Show search for %1, version %2").arg(dataset.modelData.name).arg(index + 1)
                                                 : qsTr("%1, version %2 · %3 × %4 s").arg(dataset.modelData.name).arg(index + 1).arg(grid.repeats).arg(grid.seconds)
                    onClicked: if (grid.report && pick) grid.selectRun(pick.run_id)
                    Keys.onReturnPressed: if (grid.report) click()
                    Keys.forwardTo: [tileMenu]
                    ContextArea { id: tileMenu; actions: () => grid.report ? grid.runActions(tile.cell?.version.model ?? "", tile.pick) : []; onOpening: tile.click() }
                    background: Rectangle {
                        color: grid.report && tile.hovered ? Theme.hover : tile.selected ? Theme.raised : Theme.surface
                        border.color: tile.visualFocus || tile.selected ? Theme.seriesColor(tile.index) : Theme.separator
                    }
                    contentItem: ColumnLayout {
                        spacing: 4
                        Flow {
                            Layout.leftMargin: 12; Layout.rightMargin: 12; Layout.topMargin: 8
                            Layout.fillWidth: true
                            spacing: 3
                            Repeater {
                                model: grid.report ? tile.samples : grid.repeats
                                delegate: Item {
                                    id: tick
                                    required property int index
                                    readonly property var sample: tile.samples[index]
                                    width: 24; height: 26
                                    opacity: grid.frontierOnly && !sample?.frontier ? 0.2 : 1
                                    Octagon {
                                        // Qt's software renderer draws a shape wholly outside a clip.
                                        visible: tile.onScreen
                                        anchors.horizontalCenter: parent.horizontalCenter
                                        status: tick.sample?.status ?? "draft"
                                        feasible: tick.sample?.feasible ?? null
                                    }
                                    Rectangle { visible: !!tick.sample && tick.sample.run_id === grid.selectedRun; y: 24; width: parent.width; height: 2; color: Theme.text }
                                    TapHandler { enabled: !!tick.sample && (!grid.frontierOnly || !!tick.sample.frontier); onTapped: grid.selectRun(tick.sample.run_id); gesturePolicy: TapHandler.WithinBounds }
                                    ContextArea {
                                        visible: !!tick.sample
                                        actions: () => grid.runActions(tile.cell?.version.model ?? "", tick.sample)
                                        onOpening: if (!grid.frontierOnly || tick.sample.frontier) grid.selectRun(tick.sample.run_id)
                                    }
                                }
                            }
                        }
                        ScoreReadout {
                            objectName: "matrixScore"
                            Layout.leftMargin: 12; Layout.rightMargin: 12; Layout.fillWidth: true
                            value: !grid.report ? qsTr("%1 × %2 s").arg(grid.repeats).arg(grid.seconds) : tile.pick?.score ?? tile.pick?.status ?? "—"
                        }
                        Item {
                            id: strip
                            visible: !!grid.report
                            Layout.leftMargin: 18; Layout.rightMargin: 18; Layout.fillWidth: true; Layout.preferredHeight: 24
                            Rectangle { anchors.verticalCenter: parent.verticalCenter; width: parent.width; height: 2; color: Theme.separator }

                            Repeater {
                                model: tile.samples
                                delegate: AbstractButton {
                                    id: dot
                                    required property var modelData
                                    required property int index
                                    readonly property int place: modelData.quality_place ?? 0
                                    visible: place > 0 && (!grid.frontierOnly || modelData.frontier === true)
                                    width: 16; height: 16
                                    x: (dataset.lastPlace > 1 && visible ? (dataset.lastPlace - place) / (dataset.lastPlace - 1) : 0.5) * strip.width - width/2
                                    y: (strip.height - height)/2 + (tile.samples.length > 1 ? (index % 3 - 1) * 4 : 0)
                                    hoverEnabled: true
                                    Accessible.name: qsTr("Inspect run %1 · Quality rank %2 · %3").arg(index + 1).arg(place).arg(modelData.score ?? "—")
                                    ToolTip.visible: hovered || visualFocus
                                    ToolTip.text: Accessible.name
                                    background: Item {
                                        Rectangle {
                                            anchors.centerIn: parent
                                            width: dot.hovered || dot.visualFocus ? 14 : 10; height: width; radius: width/2
                                            color: dot.modelData.feasible ? Theme.seriesColor(tile.index) : Theme.coral
                                            border.color: dot.visualFocus || dot.modelData.run_id === grid.selectedRun ? Theme.text : Theme.canvas
                                        }
                                    }
                                    onClicked: grid.inspect(tile.cell.version.model, modelData.run_id)
                                    Keys.forwardTo: [dotMenu]
                                    ContextArea { id: dotMenu; actions: () => grid.runActions(tile.cell.version.model, dot.modelData); onOpening: grid.selectRun(dot.modelData.run_id) }
                                }
                            }
                        }
                        Meta {
                            Layout.fillWidth: true; Layout.leftMargin: 12; Layout.rightMargin: 12; Layout.bottomMargin: 8
                            font.family: "JetBrains Mono"
                            text: !grid.report ? qsTr("%1 CPU s per core").arg(grid.repeats * grid.seconds)
                                : tile.missing ? qsTr("Missing run evidence")
                                : grid.frontierOnly ? qsTr("%1/%2 on frontier").arg(tile.eligible.length).arg(tile.samples.length)
                                : tile.pair ? qsTr("Δ %1").arg([tile.pair.minimum ?? "—", tile.pair.maximum ?? "—"].filter((v, i, all) => all.indexOf(v) === i).join(" … "))
                                    + (tile.pair.matched === tile.pair.planned ? "" : qsTr(" · %1/%2").arg(tile.pair.matched).arg(tile.pair.planned))
                                : qsTr("Baseline · %1/%2 feasible").arg(tile.cell?.feasible ?? 0).arg(tile.samples.length)
                        }
                    }
                }
            }
            Rectangle {
                width: parent.width; height: grid.header; y: grid.contentY; color: Theme.surface
                ContextArea {
                    visible: !grid.report
                    actions: () => [{text: qsTr("Remove dataset"), icon: "trash-2", run: () => grid.dropDataset(dataset.modelData.id)}]
                }
                Rectangle {
                    visible: dataset.held
                    width: 3; height: 34
                    anchors.verticalCenter: parent.verticalCenter
                    color: Theme.heldOut
                }
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 12
                    anchors.rightMargin: 12
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 3
                        Caption { Layout.fillWidth: true; color: Theme.text; text: dataset.modelData.name }
                        Meta { Layout.fillWidth: true; visible: dataset.held; text: qsTr("Held out · runs to date: %1").arg(dataset.modelData.held_out_runs ?? "—") }
                    }
                    Meta {
                        visible: !!grid.report && dataset.lastPlace > 1
                        text: qsTr("Rank %1 → 1").arg(dataset.lastPlace)
                    }
                    StudioButton {
                        visible: !grid.report
                        kind: "quiet"
                        text: "×"
                        Accessible.name: qsTr("Remove dataset %1").arg(dataset.modelData.name)
                        ToolTip.visible: hovered || visualFocus
                        ToolTip.text: Accessible.name
                        onClicked: grid.dropDataset(dataset.modelData.id)
                    }
                }
            }
        }
    }
    StudioButton {
        visible: !grid.report
        x: grid.labelWidth + grid.datasets.length * grid.pitch
        y: grid.contentY + (grid.header - height) / 2
        kind: "quiet"
        text: qsTr("Add input")
        onClicked: grid.addInput(this)
    }
    Rectangle {
        x: grid.contentX; width: grid.labelWidth; height: grid.contentHeight; color: Theme.surface
        ContextArea {
            visible: !grid.report
            marks: false
            actions: at => {
                const row = Math.floor((at.y - grid.header) / grid.rowHeight)
                return row < 0 || row >= grid.versions.length ? [] : [{text: qsTr("Remove version"), icon: "trash-2", run: () => grid.dropVersion(row)}]
            }
        }
        Repeater {
            model: grid.versions
            delegate: RowLayout {
                id: version
                required property int index
                required property var modelData
                readonly property var ranking: grid.report?.ranking?.find(r => r.column === index)
                y: grid.header + grid.rowHeight * index
                width: grid.labelWidth - 8; height: grid.rowHeight - 8
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 4
                    Text { Layout.fillWidth: true; color: Theme.seriesColor(version.index); font.pixelSize: Theme.sizeUi; font.weight: Font.DemiBold; elide: Text.ElideRight; textFormat: Text.PlainText; text: version.modelData.label ?? version.modelData.profile }
                    Caption { Layout.fillWidth: true; text: version.modelData.model }
                    Digest { digest: version.modelData.build ?? ""; color: Theme.muted }
                    Meta { Layout.fillWidth: true; visible: !!text; color: Theme.amber; text: version.modelData.note ?? "" }
                    Meta { visible: grid.settled && !!version.ranking; text: (grid.tied(version.ranking?.place ?? 0) ? qsTr("Tied at %1 · %2/%3 feasible") : qsTr("Rank %1 · %2/%3 feasible")).arg(version.ranking?.place ?? "—").arg(version.ranking?.feasible ?? 0).arg(version.ranking?.runs ?? 0) }
                    Meta { visible: grid.settled && !!version.ranking; text: qsTr("%1 matched · mean place %2").arg(version.ranking?.matched_repeats ?? 0).arg(version.ranking?.average_place ?? "—") }
                }
                StudioButton {
                    visible: !grid.report
                    kind: "quiet"
                    text: "×"
                    Accessible.name: qsTr("Remove version %1").arg(version.index + 1)
                    ToolTip.visible: hovered || visualFocus
                    ToolTip.text: Accessible.name
                    onClicked: grid.dropVersion(version.index)
                }
            }
        }
        StudioButton {
            visible: !grid.report
            y: grid.header + grid.rowHeight * grid.versions.length
            kind: "quiet"
            text: qsTr("Add version")
            onClicked: grid.addVersion(this)
        }
        Rectangle {
            y: grid.contentY; width: grid.labelWidth; height: grid.header; color: Theme.surface
        }
    }
}
