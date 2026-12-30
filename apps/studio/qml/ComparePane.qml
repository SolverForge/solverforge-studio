pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// Runs in columns, the first as baseline. Rows open on what differs: what
// went in, then the costs that moved most, then the indicators. The service
// scores every plan by the first run's weights and sends no differences when
// the runs share no basis; the page never works one out itself.
ColumnLayout {
    id: pane
    property var report: null
    signal openRun(string id)

    readonly property var runs: report?.runs ?? []
    readonly property int line: Theme.control + 2
    readonly property int nameWidth: Math.max(160, Math.min(340, width * 0.28))
    readonly property real column: Math.max(215, (width - nameWidth) / Math.max(1, runs.length))
    readonly property var rows: {
        const row = (kind, name, values, deltas) => ({kind, name, values, deltas: deltas ?? [],
            same: values.every(v => v === values[0])})
        const facts = [
            // Named above each column too, but a run's own name may stand there.
            row("fact", qsTr("Input"), runs.map(r => [r.dataset_name ?? qsTr("Deleted dataset"), r.revision_number ? "r" + r.revision_number : ""].filter(Boolean).join("  "))),
            row("fact", qsTr("Profile"), runs.map(r => [r.profile_name ?? qsTr("Deleted profile"), r.profile_revision ? "v" + r.profile_revision : ""].filter(Boolean).join("  "))),
            row("fact", qsTr("Build"), runs.map(r => r.build_digest ? r.build_digest.slice(0, 8) : "—")),
            row("fact", qsTr("Limit"), runs.map(r => r.seconds ? r.seconds + " s" : "—")),
            row("fact", qsTr("Problem"), runs.map(r => r.problem_name ?? "—")),
            row("fact", qsTr("Status"), runs.map(r => r.status)),
            row("fact", qsTr("Time"), runs.map(r => typeof r.elapsed_ms === "number" ? (r.elapsed_ms / 1000).toFixed(1) + " s" : "—"))
        ]
        const costs = (report?.constraints ?? []).filter(c => c.scores.some(costly))
            .map(c => row("cost", c.name, c.scores, c.deltas)).sort((a, b) => further(reach(a), reach(b)))
        const indicators = (report?.kpis ?? []).map(k => row("kpi", k.label + (k.unit ? "  (" + k.unit + ")" : ""), k.values, k.deltas))
        return facts.concat(costs, indicators)
    }
    readonly property int equal: rows.filter(r => r.same).length

    function levels(score: var): var { return String(score ?? "").split("/").map(p => parseFloat(p) || 0) }
    function costly(score: var): bool { return levels(score).some(n => n !== 0) }
    function amount(score: var): string { return String(score ?? "").split("/").filter(p => parseFloat(p) !== 0).join("/") || (score ? "0" : "—") }
    function further(a: var, b: var): int {
        for (let i = 0; i < Math.max(a.length, b.length); ++i) if ((a[i] ?? 0) !== (b[i] ?? 0)) return (b[i] ?? 0) - (a[i] ?? 0) > 0 ? 1 : -1
        return 0
    }
    /// The largest change in a row, level by level; its size when none is known.
    function reach(row: var): var {
        const known = row.deltas.filter(Boolean)
        return (known.length ? known : row.values).map(v => levels(v).map(Math.abs)).sort(further)[0] ?? []
    }
    /// Every SolverForge level is better when higher; the first that moved decides.
    function verdict(delta: var): color {
        const first = levels(delta).find(n => n !== 0) ?? 0
        return first > 0 ? Theme.mint : first < 0 ? Theme.coral : Theme.muted
    }
    function signed(score: var): string {
        return String(score ?? "").split("/").filter(p => parseFloat(p) !== 0).map(p => (parseFloat(p) > 0 && p[0] !== "+" ? "+" : "") + p).join("  ")
    }

    spacing: 0

    RowLayout {
        Layout.fillWidth: true
        Layout.preferredHeight: Theme.control + Theme.space(4)
        Layout.leftMargin: Theme.space(3)
        Layout.rightMargin: Theme.space(3)
        spacing: Theme.space(3)
        Caption {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            color: pane.report?.side_by_side ? Theme.amber : Theme.muted
            text: pane.report?.side_by_side ? qsTr("Not comparable: input, build or scoring differs or was not recorded")
                : pane.report?.judged_by ? qsTr("All scored with the first run’s weights") : ""
        }
        CheckBox { id: all; visible: pane.equal > 0; text: qsTr("Equal values (%1)").arg(pane.equal) }
    }
    Flickable {
        id: sideways
        Layout.fillWidth: true
        Layout.fillHeight: true
        contentWidth: pane.nameWidth + pane.column * pane.runs.length
        contentHeight: height
        boundsBehavior: Flickable.StopAtBounds
        clip: true
        ScrollBar.horizontal: ScrollBar { policy: sideways.contentWidth > sideways.width + 1 ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff }

        Row {
            id: heads
            x: pane.nameWidth
            height: 102
            Repeater {
                model: pane.runs
                delegate: AbstractButton {
                    id: entrant
                    required property var modelData
                    required property int index
                    readonly property var delta: pane.report?.score_deltas?.[index]
                    width: pane.column
                    height: heads.height
                    focusPolicy: Qt.TabFocus
                    hoverEnabled: true
                    text: modelData.label || (modelData.dataset_name ?? qsTr("Deleted dataset"))
                    Accessible.name: qsTr("Open run %1, %2, %3").arg(text).arg(Theme.when(modelData.created_at)).arg(modelData.score ?? qsTr("no score"))
                    onClicked: pane.openRun(modelData.id)
                    Keys.forwardTo: [offered]
                    ContextArea {
                        id: offered
                        actions: () => [{text: qsTr("Open run"), icon: "maximize-2", sequence: "Return", run: () => pane.openRun(entrant.modelData.id)},
                                        {text: qsTr("Copy ID"), icon: "copy", run: () => Theme.desktop.copyText(entrant.modelData.id)}]
                        onOpening: entrant.forceActiveFocus(Qt.TabFocusReason)
                    }
                    Keys.onReturnPressed: clicked()
                    Keys.onEnterPressed: clicked()
                    background: Rectangle {
                        color: entrant.hovered ? Theme.hover : "transparent"
                        border.color: entrant.visualFocus ? Theme.mint : "transparent"
                    }
                    contentItem: ColumnLayout {
                        spacing: Theme.space(1)
                        RowLayout {
                            Layout.fillWidth: true
                            Octagon { status: entrant.modelData.status ?? ""; feasible: entrant.modelData.feasible ?? null }
                            Text { Layout.fillWidth: true; Layout.minimumWidth: 0; color: Theme.text; font.pixelSize: Theme.sizeUi; font.weight: Font.DemiBold; elide: Text.ElideRight; textFormat: Text.PlainText; text: entrant.text }
                        }
                        Meta { text: Theme.when(entrant.modelData.created_at) }
                        ScoreReadout { value: entrant.modelData.score ?? "—"; pixelSize: Theme.sizeMeta }
                        Meta {
                            font.family: "JetBrains Mono"
                            color: entrant.index === 0 ? Theme.muted : pane.verdict(entrant.delta)
                            text: entrant.index === 0 ? (pane.report?.side_by_side ? "" : qsTr("Baseline")) : pane.signed(entrant.delta)
                        }
                    }
                }
            }
        }
        ListView {
            id: list
            objectName: "comparisonRows"
            y: heads.height
            width: sideways.contentWidth
            height: sideways.height - y - (sideways.contentWidth > sideways.width + 1 ? Theme.space(3) : 0)
            clip: true
            activeFocusOnTab: true
            boundsBehavior: Flickable.StopAtBounds
            highlightMoveDuration: 0
            model: pane.rows.filter(r => all.checked || !r.same)
            ScrollBar.vertical: ScrollBar {}
            Accessible.role: Accessible.Table
            Accessible.name: qsTr("Comparison")
            Keys.onLeftPressed: sideways.contentX = Math.max(0, sideways.contentX - pane.column)
            Keys.onRightPressed: sideways.contentX = Math.max(0, Math.min(sideways.contentWidth - sideways.width, sideways.contentX + pane.column))
            delegate: Rectangle {
                id: row
                required property var modelData
                required property int index
                /// A stronger rule where costs give way to indicators.
                readonly property bool opens: index > 0 && list.model[index - 1]?.kind !== modelData.kind
                width: ListView.view?.width ?? 0
                height: pane.line
                color: ListView.isCurrentItem && list.activeFocus ? Theme.raised : "transparent"
                Accessible.role: Accessible.Row
                Accessible.name: [modelData.name].concat(modelData.values.map((v, i) => [v ?? "—", i > 0 ? modelData.deltas[i] ?? "" : ""].filter(x => x !== "").join(" "))).join(", ")
                TapHandler { onTapped: { list.currentIndex = row.index; list.forceActiveFocus() } }
                Rectangle { width: parent.width; height: 1; color: row.opens ? Theme.muted : Theme.separator }
                Caption {
                    width: pane.nameWidth
                    leftPadding: Theme.space(3)
                    rightPadding: Theme.space(2)
                    anchors.verticalCenter: parent.verticalCenter
                    text: row.modelData.name
                    HoverHandler { id: over }
                    ToolTip.visible: over.hovered && truncated
                    ToolTip.delay: 400
                    ToolTip.text: text
                }
                Repeater {
                    model: row.modelData.values
                    delegate: RowLayout {
                        id: cell
                        required property var modelData
                        required property int index
                        readonly property var delta: index > 0 ? row.modelData.deltas[index] : null
                        x: pane.nameWidth + pane.column * index + Theme.space(2)
                        width: pane.column - Theme.space(5)
                        height: row.height
                        spacing: Theme.space(3)
                        ScoreReadout {
                            visible: row.modelData.kind === "cost"
                            value: pane.amount(cell.modelData)
                            pixelSize: Theme.sizeMeta
                        }
                        Text {
                            visible: row.modelData.kind !== "cost"
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            // Without differences from the service, amber still says which value is another.
                            color: cell.index > 0 && cell.modelData !== row.modelData.values[0] ? Theme.amber : Theme.text
                            font.family: row.modelData.kind === "kpi" ? "JetBrains Mono" : Theme.desktop?.bodyFamily ?? "Mona Sans"
                            font.pixelSize: Theme.sizeUi
                            elide: Text.ElideRight
                            textFormat: Text.PlainText
                            text: cell.modelData ?? "—"
                        }
                        Item { visible: row.modelData.kind === "cost"; Layout.fillWidth: true }
                        Meta {
                            visible: text !== ""
                            font.family: "JetBrains Mono"
                            color: row.modelData.kind === "cost" ? pane.verdict(cell.delta) : Theme.muted
                            text: cell.delta === null || cell.delta === undefined || cell.delta === 0 ? ""
                                : row.modelData.kind === "cost" ? pane.signed(cell.delta) : (cell.delta > 0 ? "+" : "") + cell.delta
                        }
                    }
                }
            }
        }
    }
}
