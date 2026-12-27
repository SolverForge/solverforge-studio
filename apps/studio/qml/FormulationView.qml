pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

Rectangle {
    id: view
    color: "transparent"
    readonly property bool mapped: !!mapping?.capacity && !countResult?.reason && !!mapping.capacity.resources?.length && !!mapping.decisions.length
    readonly property var overload: countResult?.resources?.find(r => r.load > r.capacity)
    property bool showFlow: true
    property bool volume: false
    readonly property bool checkedLoads: !!countResult?.resources && mapped
    onCheckedLoadsChanged: if (!checkedLoads) volume = false
    readonly property int inset: Theme.space(6)
    required property AppController app
    signal openCandidate(string modelId, string datasetId)
    property var record: null
    property var originProblem: null
    property var pins: ({})
    property var choices: []
    readonly property var mapping: record?.mapping
    readonly property bool invalidPins: Object.values(pins).some(v => !Number.isFinite(Number(v)))
    readonly property bool completeAssignment: !invalidPins && columns.length > 0 && Object.keys(pins).length === columns.length
    property string failure: ""
    readonly property var report: record?.report
    readonly property var columns: report?.columns ?? []
    readonly property var saved: record?.regressions ?? []
    readonly property var prior: record?.prior_checks ?? []
    readonly property bool captured: saved.some(r => r.artifact === record?.artifact)
    readonly property bool hasIntegers: columns.some(c => c.integer)
    readonly property bool ready: !!report && report.supported && !record?.index_error && !app.inspecting && (!timeCap.text || timeCap.acceptableInput)
    readonly property bool originalReady: ready && (!workCap.text || workCap.acceptableInput)
    property var resumePoint: null
    readonly property var bookmark: {
        if (resumePoint || !record?.digest || record.file !== source.currentText) return null
        const page = tab.currentIndex === 3 ? snapshot.page : null
        const input = page?.input
        return {id: app.projectId, revision: app.projectRevision, page: "formulation",
                file: source.currentText, digest: record.digest, row: matrix.rowIndex,
                column: matrix.column, tab: tab.currentIndex, line: page?.target, part: page?.part,
                input: input ? {name: input.name, snapshot_sha256: input.snapshot_sha256} : null}
    }
    onResumePointChanged: {
        if (!resumePoint) return
        const index = source.find(resumePoint.file)
        if (index >= 0) source.currentIndex = index
        else resumePoint = null
    }
    function restorePosition() {
        const saved = resumePoint
        if (!saved || app.inspecting || !record) return
        if (record.file !== saved.file || record.digest !== saved.digest) { resumePoint = null; return }
        if (saved.row >= 0 && saved.row < (report?.rows?.length ?? 0)) matrix.reveal(saved.row)
        if (saved.column >= 0 && saved.column < columns.length) matrix.column = saved.column
        if (saved.tab === 3 && saved.line > 0) {
            readSource(saved.line, saved.part ?? 0, saved.input)
            return
        }
        if (saved.tab >= 0 && saved.tab < 3) tab.currentIndex = saved.tab
        resumePoint = null
    }
    function readSource(line: int, part: int, input = null) {
        if (app.inspecting || !source.currentText) return
        failure = ""
        app.investigate("formulation.source", JSON.stringify({file: source.currentText, digest: record?.digest, line, part, input: input ?? undefined}))
    }
    function revealInspector() {
        if (instruments.compact) instruments.inspecting = true
        else if (Theme.desktop.inspectorCollapsed) Theme.desktop.collapseInspector(false)
    }
    function selectRow(i: int) {
        view.revealInspector()
        matrix.column = report.rows[i]?.terms?.[0]?.[0] ?? 0
        matrix.reveal(i)
        tab.currentIndex = 1
        items.currentIndex = i
        items.positionViewAtIndex(i, ListView.Contain)
    }

    function limits(relaxed: bool): var {
        const options = {presolve: !disablePresolve.checked}
        if (timeCap.text) options.milliseconds = Math.round(Number(timeCap.text) * 1000)
        const field = relaxed && hasIntegers ? relaxationCap : workCap
        if (field.text) options[hasIntegers && !relaxed ? "nodes" : "iterations"] = Number(field.text)
        return options
    }
    readonly property var countResult: record?.capacity_check
    readonly property var reducedLoad: record?.reduced_load
    property bool reducedScene: false
    readonly property var displayedLoad: reducedScene && reducedLoad ? reducedLoad.replay : countResult
    onReducedLoadChanged: reducedScene = false
    onVolumeChanged: if (!volume) reducedScene = false
    readonly property var geometry: countResult?.geometry
    readonly property var conflict: geometry?.issues[0]
    readonly property var forbidden: countResult?.separation?.issues[0]
    readonly property bool canSave: !!report?.reduced || report?.domain_verdict === "fail" || !!record?.feasibility_mismatch
    onGeometryChanged: if (geometry) { volume = true; showFlow = true }
    function run(mode, recount = false, useStart = false) {
        if (!source.currentText || app.inspecting) return
        failure = ""
        const args = {file: source.currentText, mode: mode}
        if (useStart) args.start = columns.map((col,i) => Number(pins[i]))
        if (mode !== "check" && mode !== "inspect") args.limits = limits(mode === "relaxation")
        if (mode === "check") {
            args.values = columns.map((col,i) => Number(pins[i]))
            if (recount) args.reviewed_capacity = record.mapping_digest
            if (claim.text.trim()) args.claimed = Number(claim.text)
        }
        if (mode === "completion") {
            if (invalidPins) return
            args.pins = {}
            for (const key of Object.keys(pins)) args.pins[key] = Number(pins[key])
        }
        app.investigate("formulation.review", JSON.stringify(args))
    }
    function regression(action: string, artifact: string) {
        failure = ""
        const args = {file: source.currentText, artifact: artifact}
        if (action === "replay" && saved.some(r => r.artifact === artifact && r.severity === "solverforge"))
            args.recheck_candidate = true
        app.investigate("formulation." + action, JSON.stringify(args))
    }
    function selectFile(file: string): bool {
        const index = source.find(file)
        if (index < 0) return false
        if (source.currentIndex !== index) {
            source.currentIndex = index
            source.activated(index)
        }
        return true
    }
    function initial() {
        if (resumePoint && record && !failure) { restorePosition(); return }
        if (visible && source.currentText && !record && !failure && !app.inspecting)
            app.investigate("formulation.current", JSON.stringify({file: source.currentText}))
    }
    function variable(i: int): string { return columns[i]?.name ?? ("x[" + i + "]") }
    function probe(without: var) {
        const args = {file: source.currentText, mode: report.mode, without}
        if (report.pins) args.pins = report.pins
        if (report.settings.limits) args.limits = report.settings.limits
        failure = ""
        app.investigate("formulation.review", JSON.stringify(args))
    }
    function conflictText(): string {
        const conflict = report?.conflict
        if (!conflict) return ""
        const rows = conflict.rows.map(t => (report.rows[t[0]].name ?? ("r[" + t[0] + "]")) + " (" + t[1] + ")")
        const variables = conflict.columns.map(t => variable(t[0]) + " (" + t[1] + ")")
        return qsTr("Conflicting bounds: %1").arg(rows.concat(variables).join("  ·  "))
    }
    /// A variable's domain in interval notation; an infinite end stays open.
    function bounds(item: var): string {
        return (item.lower == null ? "(−∞" : "[" + item.lower) + ", " + (item.upper == null ? "+∞)" : item.upper + "]")
    }
    onVisibleChanged: Qt.callLater(initial)
    Component.onCompleted: Qt.callLater(initial)
    Connections {
        target: view.app
        function onInspectingChanged() { Qt.callLater(view.initial) }
        function onReviewChanged() {
            if (!view.app.review) return
            const result = JSON.parse(view.app.review)
            if (!result.ok) { view.failure = result.error; view.resumePoint = null }
            else if (result.file === source.currentText) {
                if (result.source_page) {
                    if (view.record && view.record.digest !== result.digest) return
                    snapshot.show(result)
                    view.revealInspector()
                    tab.currentIndex = 3
                    view.resumePoint = null
                } else if (result.linked_revision) {
                    if (result.artifact === view.record?.artifact)
                        view.record = Object.assign({}, view.record, {linked_revision: result.linked_revision})
                } else if (result.child_dataset) {
                    if (result.artifact === view.record?.artifact)
                        view.record = Object.assign({}, view.record, {child_dataset: result.child_dataset})
                } else if (result.captured) {
                    if (result.captured === view.record?.artifact)
                        view.record = Object.assign({}, view.record, {regressions: result.regressions})
                } else {
                    view.record = result
                    if (view.resumePoint) Qt.callLater(view.restorePosition)
                    if (result.replay || result.impact || result.candidate_run) {
                        view.pins = {}
                        view.choices = []
                        claim.clear()
                        tab.currentIndex = 0
                    }
                }
            }
        }
    }
    PageViewport {
        anchors.fill: parent
        minimumWidth: Math.max(760, solveToolbar.Layout.minimumWidth + 2 * view.inset)
        minimumHeight: solveToolbar.height + Theme.space(9) + 420
    ColumnLayout {
        id: solveToolbar
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.leftMargin: view.inset
        anchors.rightMargin: view.inset
        anchors.topMargin: Theme.space(3)
        spacing: 3
        RowLayout {
            spacing: 3
            ComboBox {
                id: source
                Layout.preferredWidth: view.width < 950 ? 130 : 212
                Layout.preferredHeight: 32
                enabled: !view.app.inspecting
                Accessible.name: qsTr("Snapshot file")
                model: JSON.parse(view.app.formulations || "[]")
                onActivated: { view.originProblem = null; view.record = null; matrix.column = 0; view.pins = {}; view.choices = []; tab.currentIndex = 0; claim.clear(); timeCap.clear(); workCap.clear(); relaxationCap.clear(); disablePresolve.checked = false; view.failure = ""; view.initial() }
            }
            Meta {
                readonly property var version: view.record?.version
                visible: !!version
                Layout.leftMargin: Theme.space(1)
                Layout.rightMargin: Theme.space(3)
                text: "v" + version
                HoverHandler { id: versionHover }
                ToolTip.visible: versionHover.hovered
                ToolTip.text: String(view.app.projectRevision) + "\n" + (view.record?.digest ?? "")
            }
            StudioButton { text: qsTr("Solve original"); kind: "primary"; enabled: view.originalReady; onClicked: view.run("original") }
            StudioButton { text: qsTr("Relax integers"); kind: "quiet"; enabled: view.ready && view.hasIntegers && (!relaxationCap.text || relaxationCap.acceptableInput); onClicked: view.run("relaxation") }
            StudioButton {
                visible: !!view.mapping
                text: qsTr("Check a plan…")
                kind: "quiet"
                onClicked: { consolePane.visible = true; outputTab.currentIndex = 5; consolePane.contentY = 0 }
            }
            StudioButton { text: solveLimits.visible ? qsTr("Hide limits") : qsTr("Limits"); kind: "quiet"; onClicked: solveLimits.visible = !solveLimits.visible }
            Item { Layout.fillWidth: true }
            StudioButton { visible: view.checkedLoads; text: qsTr("3D"); kind: "quiet"; onClicked: { view.volume = !view.volume; view.showFlow = true } Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 2; color: Theme.mint; visible: view.volume } }
            StudioButton { visible: view.mapped; text: qsTr("Flow"); kind: "quiet"; onClicked: { view.showFlow = view.volume || !view.showFlow; view.volume = false } Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 2; color: Theme.mint; visible: view.showFlow && !view.volume } }
            InspectorToggle { split: instruments; subject: qsTr("formulation inspector") }
            StudioButton { text: qsTr("Console"); kind: "quiet"; onClicked: consolePane.visible = !consolePane.visible; Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 2; color: Theme.mint; visible: consolePane.visible } }
        }
        GridLayout {
            id: solveLimits
            visible: false
            Layout.fillWidth: true
            columns: solveToolbar.width > 930 ? 8 : 4
            enabled: !view.app.inspecting
            Caption { text: qsTr("Seconds") }
            TextField {
                id: timeCap
                Layout.preferredWidth: 85
                placeholderText: qsTr("1 (default)")
                Accessible.name: qsTr("Time limit in seconds, 0 to 3600, default 1")
                validator: RegularExpressionValidator { regularExpression: /(?:(?:[0-9]{1,3}|[12][0-9]{3}|3[0-5][0-9]{2})(?:\.[0-9]{1,3})?|3600(?:\.0{1,3})?)/ }
                ToolTip.visible: hovered || activeFocus
                ToolTip.text: qsTr("0–3600 seconds, e.g. 0.250 or 60")
            }
            Caption { text: view.hasIntegers ? qsTr("Nodes") : qsTr("Iterations") }
            TextField {
                id: workCap
                Layout.preferredWidth: 100
                placeholderText: qsTr("Unlimited")
                Accessible.name: view.hasIntegers ? qsTr("Max nodes") : qsTr("Max iterations")
                validator: RegularExpressionValidator { regularExpression: /[0-9]{1,9}/ }
            }
            Caption { visible: view.hasIntegers; text: qsTr("Relaxation iterations") }
            TextField {
                id: relaxationCap
                visible: view.hasIntegers
                Layout.preferredWidth: 100
                placeholderText: qsTr("Unlimited")
                Accessible.name: qsTr("Relaxation iterations")
                validator: RegularExpressionValidator { regularExpression: /[0-9]{1,9}/ }
            }
            CheckBox { id: disablePresolve; text: qsTr("Disable presolve") }
            StudioButton { text: qsTr("Done"); onClicked: solveLimits.visible = false }
        }
    }
    ColumnLayout {
        anchors.fill: parent
        anchors.leftMargin: view.inset
        anchors.rightMargin: view.inset
        anchors.topMargin: solveToolbar.height + Theme.space(6)
        anchors.bottomMargin: Theme.space(3)
        spacing: 3
    RowLayout {
        visible: !!view.failure || !!view.record?.index_error
        Caption { Layout.fillWidth: true; color: Theme.coral; text: view.failure || view.record?.index_error || ""; wrapMode: Text.Wrap }
        StudioButton { text: qsTr("Inspect again"); enabled: !view.app.inspecting; onClicked: view.run("inspect") }
    }
    Rule {}
    component Divider: Rectangle {
        implicitWidth: 7; implicitHeight: 7
        color: SplitHandle.pressed ? Theme.mint : SplitHandle.hovered ? Theme.hover : "transparent"
        Rectangle { anchors.centerIn: parent; width: parent.width > parent.height ? parent.width : 1; height: parent.width > parent.height ? 1 : parent.height; color: Theme.separator }
    }
    SplitView {
        Layout.fillWidth: true
        Layout.fillHeight: true
        orientation: Qt.Vertical
        handle: Divider {}
        InspectorSplit {
            id: instruments
            minimumStackHeight: 540
            SplitView.fillHeight: true
            SplitView.minimumHeight: 230
            minimumSide: 510
            minimumCanvas: 400
            inset: Theme.space(2)
            primary: ColumnLayout {
                RowLayout {
                    Layout.fillWidth: true
                    Layout.topMargin: 10
                    Layout.bottomMargin: 6
                    Text {
                        Layout.fillWidth: true
                        font.pixelSize: Theme.sizeHero
                        font.weight: Font.DemiBold
                        color: Theme.text
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        text: {
                            if (view.app.inspecting) return qsTr("Working…")
                            const issue = view.conflict
                            if (issue?.overlap) return qsTr("%1 and %2 overlap in %3").arg(issue.overlap[0]).arg(issue.overlap[1]).arg(issue.bin)
                            if (issue?.outside) return qsTr("%1 extends outside %2").arg(issue.outside).arg(issue.bin)
                            if (view.forbidden) return qsTr("%1 and %2 cannot share %3").arg(view.forbidden.pair[0]).arg(view.forbidden.pair[1]).arg(view.forbidden.resource)
                            if (view.overload) return qsTr("%1 exceeds capacity by %2").arg(view.overload.id).arg(view.overload.load - view.overload.capacity)
                            const r = view.report
                            if (r?.status === "optimal") {
                                if (r.mode === "relaxation") return qsTr("Continuous relaxation")
                                if (r.mode === "completion") return qsTr("Optimal completion")
                                return qsTr("Optimal assignment")
                            }
                            if (r?.status === "infeasible") {
                                if (r.mode === "completion") return qsTr("No completion for these fixed values")
                                return r.mode === "check" ? qsTr("Infeasible assignment") : qsTr("No feasible solution")
                            }
                            return view.mapped ? qsTr("Resource allocation") : source.currentText
                        }
                    }
                    Caption { visible: !!view.record?.restored; text: qsTr("Restored result") }
                    Caption { text: view.overload ? view.overload.contributors.join("   +   ") : (view.report?.objective != null ? qsTr("Objective  %1").arg(String(view.report.objective)) : ""); color: view.overload ? Theme.coral : Theme.text; textFormat: Text.PlainText; Layout.maximumWidth: parent.width * 0.4; elide: Text.ElideRight }
                }
                // How much of the file the mapping explains, and so how far any
                // check here can speak for the business rules.
                RowLayout {
                    visible: !!view.report
                    Layout.fillWidth: true
                    Layout.bottomMargin: 6
                    spacing: Theme.space(4)
                    Accessible.role: Accessible.StaticText
                    Accessible.name: coverage.text + ", " + unread.text
                    readonly property var open: view.mapping?.unmapped ?? []
                    readonly property int helpers: view.mapping?.auxiliaries.length ?? 0
                    id: reach
                    Caption {
                        id: coverage
                        color: !view.mapping ? Theme.muted : reach.open.length ? Theme.amber : Theme.mint
                        text: view.record?.mapping_error ? qsTr("Mapping rejected") : !view.mapping ? qsTr("No mapping")
                            : qsTr("%1 of %2 variables mapped").arg(view.columns.length - reach.open.length - reach.helpers).arg(view.columns.length)
                        Accessible.role: Accessible.StaticText
                        Accessible.name: text
                    }
                    Caption { visible: reach.helpers > 0; text: qsTr("%1 auxiliary").arg(reach.helpers) }
                    Caption {
                        id: unread
                        Layout.fillWidth: true
                        elide: Text.ElideRight
                        textFormat: Text.PlainText
                        color: reach.open.length ? Theme.amber : Theme.muted
                        text: reach.open.length ? qsTr("Unknown: %1").arg(reach.open.map(i => view.variable(i)).join(", "))
                            : view.report?.domain_verdict === "fail" ? qsTr("Business rules violated")
                            : view.record?.candidate?.evaluation ? (view.record.candidate.evaluation.feasible ? qsTr("Rules hold in %1") : qsTr("Rules broken in %1")).arg(view.record.candidate.model)
                            : qsTr("Business rules unchecked")
                    }
                }
                RowLayout {
                    visible: !!view.reducedLoad && view.checkedLoads && matrix.width >= 660 && view.height > 680
                    StudioButton {
                        text: view.reducedScene ? qsTr("Show full load") : qsTr("Show reduced case")
                        kind: "quiet"
                        onClicked: {
                            if (view.reducedScene) { view.reducedScene = false; return }
                            const first = view.reducedLoad.input.decisions[0]
                            matrix.highlight(first.row)
                            matrix.column = first.choices[0].index
                            view.volume = true
                            view.showFlow = true
                            view.reducedScene = true
                        }
                    }
                    Caption {
                        Layout.fillWidth: true
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        text: {
                            const r = view.record?.reduced_load
                            if (!r) return ""
                            const rule = r.rule === "geometry" ? qsTr("Placement conflict") : r.rule === "separation" ? qsTr("Forbidden pair") : qsTr("Overload")
                            return qsTr("%1 reproduced with %2 of %3 items").arg(rule).arg(r.input.decisions.length).arg(view.record.mapping.decisions.length)
                                + (view.reducedScene ? qsTr("   ·   Reduced load only. Matrix shows the original.") : "")
                        }
                    }
                }
                Loader {
                    id: diagram
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.minimumHeight: 156
                    visible: active
                    active: view.mapped && view.showFlow && matrix.width >= 660 && view.height > 680
                    sourceComponent: view.volume && view.checkedLoads ? volumePanel : flowPanel
                }
                Component {
                    id: volumePanel
                    CapacityVolume {
                        unit: view.displayedLoad?.unit ?? ""
                        lengthUnit: view.displayedLoad?.geometry?.unit ?? ""
                        bins: {
                            const record = view.record
                            const reduced = view.reducedScene ? record?.reduced_load : null
                            const resources = (reduced?.replay ?? record?.capacity_check)?.resources
                            if (!resources) return []
                            const quantities = new Map()
                            for (const demand of (reduced?.input ?? record.mapping).capacity.demands)
                                quantities.set(demand.id, demand.quantity)
                            return resources.map(r => ({
                                id:r.id, load:r.load, capacity:r.capacity, geometry:r.geometry,
                                items:r.contributors.map(id => ({id, quantity:quantities.get(id)}))
                            }))
                        }
                        selection: view.mapping?.decisions.find(d => d.choices.some(c => c.index === matrix.column && c.value === d.decoded))?.id ?? ""
                        onPicked: (bin,entity) => {
                            const decision = view.mapping.decisions.find(d => d.id === entity)
                            if (!decision) return
                            matrix.highlight(decision.row)
                            matrix.column = decision.choices.find(c => c.value === bin).index
                            if (tab.currentIndex === 0) {
                                items.currentIndex = matrix.column
                                items.positionViewAtIndex(matrix.column, ListView.Contain)
                            }
                        }
                    }
                }
                Component {
                    id: flowPanel
                    Flickable {
                        id: flow
                        clip: true
                        contentWidth: width
                        contentHeight: Math.max(height, 64 * Math.max(view.mapping?.decisions.length ?? 0, view.mapping?.capacity?.resources?.length ?? 0) + 52)
                        ScrollBar.vertical: ScrollBar {}
                        AllocationTrace {
                            width: parent.width; height: parent.height
                            mapping: view.mapping
                            counts: view.countResult
                            selectedRow: matrix.rowIndex
                            reducedMotion: view.app.reduceMotion
                            onRevealNode: (top, bottom) => {
                                if (top < flow.contentY) flow.contentY = top
                                else if (bottom > flow.contentY + flow.height) flow.contentY = bottom - flow.height
                            }
                            onInspectColumn: (row, column) => {
                                matrix.highlight(row)
                                matrix.column = column
                                matrix.editColumn(column)
                            }
                        }
                    }
                }
                Rule { visible: diagram.active }
                Caption {
                    Layout.fillWidth: true
                    elide: Text.ElideRight
                    visible: !diagram.active
                    text: !view.report ? (view.failure ? "" : qsTr("Reading snapshot…")) : qsTr("%1   ·   offset %2   ·   Variables: %3   ·   Constraints: %4   ·   Nonzeros: %5   ·   |coefficient| %6").arg(view.report.sense).arg(view.report.offset).arg(view.columns.length).arg(view.report.rows.length).arg(view.report.nonzeros).arg(view.report.coefficient_range?.join(" … ") ?? "—")
                }
                CoefficientMatrix {
                    id: matrix
                    Layout.fillHeight: !diagram.active
                    Layout.preferredHeight: diagram.active ? Math.min(290, view.height * 0.32) : 220
                    Layout.fillWidth: true
                    report: view.report
                    pins: view.pins
                    onEditColumn: i => { view.revealInspector(); tab.currentIndex = 0; items.currentIndex = i; items.positionViewAtIndex(i, ListView.Contain) }
                    onRowIndexChanged: if (tab.currentIndex === 1 && rowIndex >= 0) items.currentIndex = rowIndex
                }
            }
            details: ColumnLayout {
                id: inspector
                spacing: 3
            }
        }
        Flickable {
            id: consolePane
            // Leave room for the matrix header, fixed totals and editable rows.
            readonly property int requestedHeight: outputTab.currentIndex === 0 ? 172 : outputTab.currentIndex === 5 ? 280 : 244
            SplitView.preferredHeight: Math.min(requestedHeight, Math.max(94, SplitView.view.height - 350))
            SplitView.minimumHeight: 94
            clip: true
            contentWidth: width
            contentHeight: consoleBody.implicitHeight
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar {}
            ColumnLayout {
            id: consoleBody
            width: consolePane.width - Theme.space(4)
            spacing: 3
            RowLayout {
                Repeater {
                    model: [qsTr("Output"), qsTr("Assignment"), qsTr("Regressions"), qsTr("Numerics"), qsTr("Provenance"), qsTr("Check a plan")]
                    StudioButton {
                        required property int index
                        required property string modelData
                        text: modelData
                        kind: "quiet"
                        onClicked: { outputTab.currentIndex = index; consolePane.contentY = 0 }
                        Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 2; visible: parent.index === outputTab.currentIndex; color: Theme.mint }
                    }
                }
                Item { id: outputTab; property int currentIndex: 0; Layout.fillWidth: true }
            }
    CandidateCheck {
        id: candidateCheck
        app: view.app
        completionReady: view.originalReady
        Layout.fillWidth: true
        visible: outputTab.currentIndex === 5
        enabled: !view.app.inspecting
        record: view.record
        onEditDecisions: {
            view.choices = view.mapping.decisions.map(d => ({id:d.id, value:d.decoded}))
            view.pins = {}
            claim.clear()
            view.revealInspector()
            tab.currentIndex = -1
        }
        onCheck: (target, run) => {
            const args = {file: source.currentText, mode: "check", candidate: target}
            if (run) {
                args.candidate_run = run
                if (candidateCheck.needsCompletion) {
                    args.mode = "completion"
                    args.limits = view.limits(false)
                }
            } else args.values = view.report.values
            view.failure = ""
            view.app.investigate("formulation.review", JSON.stringify(args))
        }
        onLocate: (row, column) => { matrix.highlight(row); matrix.column = column }
        onInspectSource: (row, column, line) => {
            view.revealInspector()
            matrix.highlight(row)
            matrix.column = column
            view.readSource(line, 0)
        }
    }
    RowLayout {
        visible: !!view.record?.feasibility_mismatch && (outputTab.currentIndex === 5 || outputTab.currentIndex === 2)
        Caption {
            Layout.fillWidth: true
            color: Theme.coral
            wrapMode: Text.Wrap
            text: view.report?.check?.feasible ? qsTr("The source accepts this assignment. SolverForge rejects it.") : qsTr("SolverForge accepts this assignment. The source rejects it.")
        }
        StudioButton {
            visible: outputTab.currentIndex === 5 && !view.record?.replay
            enabled: !view.app.inspecting && !view.captured
            text: view.captured ? qsTr("Regression saved") : qsTr("Save discrepancy")
            onClicked: view.regression("capture", view.record.artifact)
        }
        StudioButton {
            visible: outputTab.currentIndex === 2
            text: qsTr("Inspect scores")
            onClicked: { outputTab.currentIndex = 5; consolePane.contentY = 0 }
        }
    }
    RowLayout {
        id: inputPicker
        readonly property var captured: (view.record?.["export"]?.inputs ?? []).filter(i => i.snapshot_sha256)
        visible: outputTab.currentIndex === 4 && captured.length > 0
        ComboBox {
            id: inputChoice
            Layout.fillWidth: true
            Accessible.name: qsTr("Captured export input")
            model: inputPicker.captured.map(i => i.name + (i.status === "differs" ? qsTr(" · Digest mismatch") : ""))
        }
        StudioButton {
            text: qsTr("Inspect input")
            enabled: !view.app.inspecting && inputChoice.currentIndex >= 0
            onClicked: view.readSource(1, 0, inputPicker.captured[inputChoice.currentIndex])
        }
    }
    TextArea {
        Layout.fillWidth: true
        visible: outputTab.currentIndex === 4 && !!view.report
        readOnly: true
        selectByMouse: true
        textFormat: TextEdit.PlainText
        wrapMode: TextEdit.Wrap
        background: null
        color: Theme.text
        Accessible.name: qsTr("Snapshot and export provenance")
        text: {
            const r = view.record
            if (!r?.report) return ""
            const lines = [qsTr("Snapshot   %1   ·   SHA-256  %2").arg(r.file).arg(r.digest),
                           qsTr("Revision   %1   ·   HiGHS %2   ·   %3   ·   tolerance %4").arg(r.revision).arg(r.report.highs).arg(r.report.sense).arg(String(r.report.settings.tolerance))]
            if (r.mapping_digest) lines.push(qsTr("Mapping   %1").arg(r.mapping_digest))
            if (r.solution_digest) lines.push(qsTr("%1.sol   ·   SHA-256  %2").arg(r.file).arg(r.solution_digest))
            if (r.index_digest) lines.push(qsTr("GLPK column index   %1.glp   ·   SHA-256  %2").arg(r.file).arg(r.index_digest))
            if (r.export_digest) lines.push(qsTr("Export declaration   %1").arg(r.export_digest))
            const e = r["export"]
            if (!e) lines.push(r.export_error ? qsTr("Declaration rejected: %1").arg(r.export_error) : qsTr("No export declaration supplied."))
            else {
                lines.push(qsTr("Declared generator   %1   ·   %2").arg(e.generator).arg(e.environment),
                           qsTr("Working directory   %1").arg(e.working_directory),
                           qsTr("Arguments   %1").arg(JSON.stringify(e.arguments)),
                           qsTr("Units   %1   ·   Assumptions   %2").arg(e.units ?? qsTr("missing")).arg(e.assumptions.join("   ·   ") || qsTr("none supplied")))
                if (!e.inputs.length) lines.push(qsTr("No inputs declared."))
                for (const input of e.inputs) {
                    const status = input.status === "matches" ? qsTr("Matches snapshot") : input.status === "differs" ? qsTr("Digest mismatch") : qsTr("Not captured")
                    lines.push(status + "   ·   " + input.name + "   " + input.sha256)
                    if (input.status === "differs") lines.push(qsTr("Captured SHA-256   %1").arg(input.snapshot_sha256))
                }
            }
            return lines.join("\n")
        }
    }
    Caption {
        visible: !!view.record?.export_error || !!view.record?.["export"]?.inputs.some(i => i.status === "differs")
        Layout.fillWidth: true
        color: Theme.amber
        text: view.record?.export_error ? qsTr("Export declaration rejected. See Provenance.") : qsTr("An export input differs from this snapshot. See Provenance.")
        Accessible.role: Accessible.AlertMessage
        Accessible.name: text
    }
    ColumnLayout {
        visible: outputTab.currentIndex === 3 && !!view.report
        Layout.fillWidth: true
        spacing: 6
        Caption {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: {
                const m = view.report?.magnitudes
                if (!m) return ""
                const range = a => a ? (a[0] === a[1] ? String(a[0]) : a.join(" … ")) : "—"
                return qsTr("Nonzero magnitudes    Matrix %1    Linear cost %2    Hessian %3    Variable bounds %4    Row bounds %5")
                    .arg(range(m.matrix)).arg(range(m.linear)).arg(range(m.quadratic)).arg(range(m.bounds)).arg(range(m.rows))
            }
        }
        Meta {
            Layout.fillWidth: true
            text: view.report?.residuals ? qsTr("Maximum residuals   ·   Absolute tolerance %1").arg(String(view.report.settings.tolerance)) : qsTr("No assignment to check")
        }
        Flow {
            Layout.fillWidth: true
            spacing: 8
            Repeater {
                model: view.report?.residuals ? (view.hasIntegers ? ["rows", "bounds", "integrality"] : ["rows", "bounds"]) : []
                StudioButton {
                    required property string modelData
                    readonly property var peak: view.report?.residuals?.[modelData]
                    readonly property bool rowPeak: modelData === "rows"
                    readonly property bool relaxed: modelData === "integrality" && !!view.report?.residuals?.relaxed
                    kind: "quiet"
                    enabled: peak?.index != null
                    text: {
                        if (!peak) return ""
                        const name = rowPeak ? qsTr("Row") : modelData === "bounds" ? qsTr("Bound") : relaxed ? qsTr("Distance to integer (relaxed)") : qsTr("Integrality")
                        const target = peak.index == null ? "" : rowPeak ? view.report.rows[peak.index].name ?? ("row[" + peak.index + "]") : view.variable(peak.index)
                        return name + "   " + String(peak.value) + (target ? "   ·   " + target : "")
                    }
                    onClicked: {
                        view.revealInspector()
                        if (rowPeak) view.selectRow(peak.index)
                        else { matrix.column = peak.index; matrix.editColumn(peak.index) }
                    }
                }
            }
        }
    }
    Caption {
        visible: outputTab.currentIndex === 2 && !view.canSave && !view.saved.length && !view.prior.length
        text: qsTr("No saved discrepancies for this source.")
    }
    Caption {
        Layout.fillWidth: true
        visible: !!view.report
        text: {
            const r = view.report
            if (!r) return ""
            if (r.mode === "inspect") return r.supported ? qsTr("Source model") : qsTr("Cannot certify quadratic curvature")
            const status = r.status === "objective_mismatch" ? qsTr("Feasible assignment, incorrect objective") : r.status === "feasible" ? qsTr("Mathematically feasible") : r.status.replace(/_/g, " ")
            const incumbent = r.native_status != null ? (r.values ? qsTr("   ·   incumbent %1").arg(String(r.objective)) : qsTr("   ·   no incumbent")) : (r.objective !== undefined ? qsTr("   ·   objective %1").arg(String(r.objective)) : "")
            const start = r.start ? qsTr("   ·   start %1").arg(String(r.start.objective)) : ""
            const origin = view.record?.checked_solution ? view.record.file + ".sol" : r.mode
            const bound = r.mode === "completion" ? qsTr("   ·   restricted bound %1") : qsTr("   ·   bound %1")
            return qsTr("%1  ·  %2").arg(origin).arg(status) + start + incumbent + (r.bound != null ? bound.arg(String(r.bound)) : "")
        }
    }
    Caption {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        visible: outputTab.currentIndex === 1 || !!view.record?.mapping_error || view.report?.mode === "completion" || view.report?.mode === "relaxation"
        color: Theme.muted
        textFormat: Text.PlainText
        text: {
            const r = view.report
            const scope = r?.mode === "relaxation" ? qsTr("Continuous bound only. Fractional: %1. ").arg(r.check?.fractional.map(i => view.variable(i)).join(", ") || "—") : r?.mode === "completion" ? qsTr("Restricted to %1. ").arg(Object.keys(r.pins).map(i => view.variable(Number(i)) + " = " + r.pins[i]).join(", ")) : ""
            if (view.record?.mapping_error) return scope + qsTr("Mapping rejected: %1. Business rules unchecked.").arg(view.record.mapping_error)
            if (!view.mapping) return scope + qsTr("Business rules unchecked. No mapping assumed.")
            const verdict = view.conflict ? qsTr("Placement conflict.") : view.forbidden ? qsTr("Forbidden pair.") : r?.domain_verdict === "fail" ? qsTr("Business rule violated: capacity.") : qsTr("Overall business feasibility unknown.")
            return scope + qsTr("Decisions: %1   ·   Unmapped: %2   ·   Auxiliaries: %3   ·   Units: %4   ·   ").arg(view.mapping.decisions.length).arg(view.mapping.unmapped.map(i => view.variable(i)).join(", ") || qsTr("none")).arg(view.mapping.auxiliaries.join(", ") || qsTr("none")).arg(view.mapping.units ?? qsTr("missing")) + verdict
        }
    }
    Caption {
        Layout.fillWidth: true
        visible: !!view.report?.conflict || view.report?.absolute_gap != null
        wrapMode: Text.Wrap
        color: view.report?.conflict ? Theme.coral : Theme.muted
        text: view.report?.conflict ? view.conflictText() : qsTr("Absolute gap: %1").arg(String(view.report?.absolute_gap ?? "—")) + (view.report?.relative_gap != null ? qsTr("   ·   Relative gap: %1%").arg(100 * view.report.relative_gap) : "")
    }
    RowLayout {
        id: diagnosis
        visible: view.report?.status === "infeasible" && view.report?.mode !== "check"
        enabled: !view.app.inspecting
        Layout.fillWidth: true
        readonly property var trial: view.report?.probe
        readonly property int selectedRow: matrix.rowIndex
        function rowName(i: int): string { return view.report?.rows?.[i]?.name ?? ("row[" + i + "]") }
        StudioButton {
            kind: "quiet"
            enabled: diagnosis.selectedRow >= 0
            text: diagnosis.selectedRow < 0 ? qsTr("Select a constraint") : qsTr("Test without %1").arg(diagnosis.rowName(diagnosis.selectedRow))
            onClicked: view.probe({row: diagnosis.selectedRow})
        }
        StudioButton {
            kind: "quiet"
            visible: !!view.report?.pins
            enabled: view.report?.pins?.[matrix.column] != null
            text: enabled ? qsTr("Test freeing %1").arg(view.variable(matrix.column)) : qsTr("Select a fixed variable")
            onClicked: view.probe({pin: matrix.column})
        }
        Caption {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            text: {
                const p = diagnosis.trial
                if (!p) return qsTr("Select a row or fixed variable to test its removal on a copy.")
                const name = p.without.row != null ? diagnosis.rowName(p.without.row) : view.variable(p.without.pin) + " = " + view.report.pins[p.without.pin]
                if (p.result === "still_infeasible") return qsTr("Still infeasible without %1.").arg(name)
                if (p.result === "feasible_without") return qsTr("Feasible without %1. Original unchanged.").arg(name)
                return qsTr("Without %1: inconclusive (%2).").arg(name).arg(p.status.replace(/_/g, " "))
            }
        }
    }
    RowLayout {
        visible: !!view.report && outputTab.currentIndex === 1
        StudioButton {
            visible: !!view.record?.solution_digest
            enabled: !view.app.inspecting && !view.record?.index_error
            text: qsTr("Check .sol file")
            onClicked: {
                view.failure = ""
                view.app.investigate("formulation.review", JSON.stringify({file: source.currentText, mode: "solution", solution_digest: view.record.solution_digest, index_digest: view.record.index_digest}))
            }
        }
        StudioButton {
            text: qsTr("Use result values")
            enabled: !!view.report?.values && !view.app.inspecting
            onClicked: {
                const next = {}
                view.report.values.forEach((v,i) => next[i] = String(v))
                view.pins = next
                view.choices = []
                tab.currentIndex = 0
                claim.clear()
            }
        }
        TextField {
            id: claim
            Layout.preferredWidth: 200
            enabled: !view.app.inspecting
            placeholderText: qsTr("Claimed objective (optional)")
            Accessible.name: placeholderText
            validator: DoubleValidator { locale: "C" }
        }
        StudioButton {
            id: checkAssignment
            text: qsTr("Check assignment")
            enabled: !view.app.inspecting && view.completeAssignment && (!claim.text.trim() || (claim.acceptableInput && Number.isFinite(Number(claim.text))))
            onClicked: view.run("check")
        }
        StudioButton {
            visible: view.hasIntegers
            text: qsTr("Solve from values")
            enabled: view.originalReady && view.completeAssignment
            onClicked: view.run("original", false, true)
        }
        Caption {
            Layout.fillWidth: true
            text: view.hasIntegers && view.completeAssignment ? qsTr("Starting values can change during the solve.") : qsTr("Enter every variable to check without solving.")
        }
    }
    RowLayout {
        visible: !!view.countResult && (outputTab.currentIndex === 1 || (!!view.record?.reviewed_capacity && !diagram.active))
        StudioButton {
            text: view.mapping?.capacity?.forbidden_pairs?.length ? qsTr("Approve and check all load rules") : view.mapping?.capacity?.geometry ? qsTr("Approve and check placements") : qsTr("Approve and check capacity")
            visible: outputTab.currentIndex === 1
            enabled: checkAssignment.enabled && !!view.mapping?.capacity && (!view.countResult?.reason || !!view.record?.reviewed_capacity)
            onClicked: view.run("check", true)
        }
        Flickable {
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(115, countText.implicitHeight + 8)
            clip: true
            contentWidth: width
            contentHeight: countText.implicitHeight
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar {}
            TextArea {
                id: countText
                width: parent.width - Theme.space(4)
                readOnly: true
                selectByMouse: true
                textFormat: TextEdit.PlainText
                wrapMode: TextEdit.Wrap
                background: null
                color: Theme.text
                text: {
                    const c = view.mapping?.capacity
                    const r = view.countResult
                    if (!r) return ""
                    if (r.reason) return qsTr("Capacity unknown: %1").arg(r.reason)
                    if (!c) return ""
                    let rules = qsTr("Provisional capacity check   ·   Starting loads (%1): ").arg(c.unit) + c.resources.map(v => v.id + " " + v.initial + "/" + v.capacity).join(", ") + qsTr("   ·   Demand: ") + c.demands.map(d => d.id + " × " + d.quantity).join(", ")
                    if (c.forbidden_pairs?.length) rules += qsTr("\nKeep apart: ") + c.forbidden_pairs.map(p => p.join(" + ")).join("   ·   ")
                    if (r.separation) rules += r.separation.verdict === "pass" ? qsTr("\nAll required pairs separated.") : qsTr("\nForbidden pairs together: ") + r.separation.issues.map(i => i.resource + ": " + i.pair.join(" + ")).join("   ·   ")
                    if (!r.resources) {
                        if (!c.geometry) return rules
                        const g = c.geometry
                        const bins = Object.keys(g.bins).map(id => id + " " + g.bins[id].join(" × ")).join("   ·   ")
                        const boxes = Object.keys(g.boxes).map(id => {
                            const b = g.boxes[id]
                            return id + " " + b.size.join(" × ") + " @ (" + b.origin.join(", ") + ") " + b.orientation
                        })
                        return rules + "\n" + g.unit + ": " + bins + "\n" + boxes.join("   ·   ")
                    }
                    const fit = !r.geometry ? "" : r.geometry.verdict === "pass" ? qsTr("\nAll boxes inside bounds without overlap.") : "\n" + r.geometry.issues.map(i => i.bin + ": " + (i.overlap ? qsTr("Overlap: ") + i.overlap.join(" + ") : qsTr("Outside: ") + i.outside)).join("   ·   ") + qsTr("   ·   Overlapping pairs: %1").arg(r.geometry.overlap_count)
                    return rules + "\n" + (r.verdict === "fail" ? qsTr("Capacity exceeded: ") : qsTr("Capacity passes: ")) + r.resources.map(v => v.id + " " + v.load + "/" + v.capacity + " (" + (v.contributors.join(", ") || "—") + ")").join("   ·   ") + fit
                }
            }
        }
    }
    RowLayout {
        visible: outputTab.currentIndex === 2 && view.prior.length > 0
        enabled: !view.app.inspecting
        Caption { text: qsTr("Other snapshots") }
        ComboBox {
            id: priorPicker
            Layout.preferredWidth: 340
            Accessible.name: qsTr("Saved checks from other source versions")
            model: view.prior.map(p => p.severity.replace(/_/g, " ") + "   ·   " + p.source.slice(0, 10) + "   ·   " + p.artifact.slice(0, 10))
            onModelChanged: currentIndex = Math.max(0, view.prior.findIndex(p => p.artifact === view.record?.impact?.artifact))
        }
        StudioButton {
            text: qsTr("Compare by column name")
            enabled: !!view.prior[priorPicker.currentIndex]
            onClicked: {
                const p = view.prior[priorPicker.currentIndex]
                view.failure = ""
                view.app.investigate("formulation.compare", JSON.stringify({file: source.currentText, artifact: p.artifact, source: p.source, target: view.record.digest}))
            }
        }
    }
    Caption {
        visible: outputTab.currentIndex === 2 && !!view.record?.impact
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        textFormat: Text.PlainText
        text: {
            const i = view.record?.impact
            if (!i) return ""
            return qsTr("Saved %1: %2, %3 %4   ·   Current %5: %6, %7 %8").arg(i.source.slice(0, 10)).arg(i.before.replace(/_/g, " ")).arg(i.previous_sense).arg(String(i.previous_objective)).arg(view.record.digest.slice(0, 10)).arg(i.after.replace(/_/g, " ")).arg(i.sense).arg(String(i.objective))
                + (i.reordered ? qsTr("   ·   Reordered by name") : "") + qsTr("\nFixed assignment only. Business rules unchecked.")
        }
    }
    RowLayout {
        visible: outputTab.currentIndex === 2 && (view.canSave || view.saved.length > 0)
        StudioButton {
            visible: view.canSave && !view.record?.replay
            enabled: !view.app.inspecting && !view.captured
            text: view.captured ? qsTr("Regression saved") : qsTr("Save regression")
            onClicked: view.regression("capture", view.record.artifact)
        }
        ComboBox {
            id: regressionPicker
            visible: view.saved.length > 0
            Layout.preferredWidth: 290
            Accessible.name: qsTr("Saved regressions")
            enabled: !view.app.inspecting
            model: view.saved.map(r => (r.severity === "solverforge" ? qsTr("SolverForge disagreement") : r.severity === "geometry" ? qsTr("Placement conflict") : r.severity === "separation" ? qsTr("Forbidden pair") : r.severity === "capacity" ? qsTr("Capacity exceeded") : r.severity === "infeasible" ? qsTr("Infeasible") : qsTr("Objective mismatch")) + "  ·  " + r.artifact.slice(0, 10))
            onModelChanged: currentIndex = Math.max(0, view.saved.findIndex(r => r.artifact === (view.record?.replay?.artifact ?? view.record?.artifact)))
        }
        StudioButton {
            visible: regressionPicker.visible
            text: view.saved[regressionPicker.currentIndex]?.severity === "solverforge" ? qsTr("Replay with SolverForge") : qsTr("Replay regression")
            enabled: !view.app.inspecting && !!view.saved[regressionPicker.currentIndex]
            onClicked: view.regression("replay", view.saved[regressionPicker.currentIndex].artifact)
        }
        Caption {
            Layout.fillWidth: true
            visible: !!view.record?.replay
            text: (view.record?.replay?.reproduced ? qsTr("Saved checks reproduced") : qsTr("Results differ from saved evidence")) + (view.record?.replay?.mapping_changed ? qsTr(" · Mapping changed") : "") + (view.record?.replay?.export_changed ? qsTr(" · Export evidence changed") : "")
        }
    }
    Caption {
        Layout.fillWidth: true
        visible: !!view.report?.reduced
        color: Theme.muted
        elide: Text.ElideRight
        text: {
            const r = view.report?.reduced
            if (!r) return ""
            const values = r.source_columns.map((j,i) => view.variable(j) + " = " + r.values[i])
            return qsTr("Reduced case reproduced the first discrepancy: %1").arg(values.join(", ") || qsTr("constant term only"))
        }
    }
    ListView {
        id: problems
        visible: count > 0 && outputTab.currentIndex === 0
        Layout.fillWidth: true
        Layout.preferredHeight: Math.min(contentHeight, Theme.space(24))
        clip: true
        model: view.report?.check?.violations ?? []
        ScrollBar.vertical: ScrollBar {}
        delegate: StudioButton {
            required property var modelData
            kind: "quiet"
            text: {
                const v = modelData
                if (v.row !== undefined) return qsTr("%1: activity %2 outside %3 by %4").arg(view.report.rows[v.row].name ?? ("r[" + v.row + "]")).arg(String(v.activity)).arg(view.bounds(view.report.rows[v.row])).arg(String(v.residual))
                if (v.column !== undefined) return v.fractional !== undefined ? qsTr("%1 must be an integer, got %2").arg(view.variable(v.column)).arg(String(v.fractional)) : qsTr("%1 outside bounds by %2").arg(view.variable(v.column)).arg(String(v.bound_residual))
                return qsTr("Objective mismatch: claimed %1, calculated %2").arg(String(v.reported)).arg(String(v.reconstructed))
            }
            onClicked: {
                if (modelData.row !== undefined) { view.selectRow(modelData.row); return }
                view.revealInspector()
                tab.currentIndex = 0
                matrix.column = modelData.column ?? 0
                items.currentIndex = modelData.row ?? modelData.column ?? 0
                items.positionViewAtIndex(items.currentIndex, ListView.Beginning)
            }
        }
    }
            }
        }
    }
    ColumnLayout {
    parent: inspector
    Layout.leftMargin: Theme.space(3)
    Layout.fillWidth: true
    Layout.fillHeight: true
    RowLayout {
        // What the inspector reads: -1 decisions, 0 variables, 1 constraints,
        // 2 quadratic terms, 3 source.
        Segments {
            id: tab
            property int currentIndex: 0
            current: String(currentIndex)
            enabled: !view.app.inspecting
            Accessible.name: qsTr("Model details")
            options: [{key: "0", label: qsTr("Variables")},
                      {key: "1", label: qsTr("Constraints")},
                      {key: "2", label: qsTr("Quadratic"), visible: (view.report?.hessian?.length ?? 0) > 0},
                      {key: "3", label: qsTr("Source")},
                      {key: "-1", label: qsTr("Decisions"), visible: !!view.mapping}]
            onPicked: key => {
                currentIndex = Number(key)
                // Source opens where the selected row's decision is written.
                if (currentIndex === 3)
                    view.readSource(view.mapping?.decisions.find(d => d.row === matrix.rowIndex)?.line ?? 1, 0)
            }
        }
    }
    RowLayout {
        Item { Layout.fillWidth: true }
        visible: tab.currentIndex !== 3
        StudioButton { text: qsTr("Clear pins"); kind: "quiet"; enabled: (view.choices.length > 0 || Object.keys(view.pins).length > 0) && !view.app.inspecting; onClicked: { view.pins = {}; view.choices = []; claim.clear() } }
        StudioButton { visible: tab.currentIndex !== -1; text: view.invalidPins ? qsTr("Check fixed values") : qsTr("Complete with %1 fixed").arg(Object.keys(view.pins).length); enabled: view.originalReady && !view.invalidPins && Object.keys(view.pins).length > 0; onClicked: view.run("completion") }
        StudioButton {
            visible: tab.currentIndex === -1
            text: qsTr("Complete decisions (%1)").arg(view.choices.length)
            enabled: view.originalReady && view.choices.length > 0
            onClicked: {
                view.failure = ""
                view.app.investigate("formulation.review", JSON.stringify({file: source.currentText, mode: "completion", decisions: view.choices, limits: view.limits(false)}))
            }
        }
    }
    Rule {}
    RowLayout {
        visible: tab.currentIndex === -1 && !!view.record?.candidate && outputTab.currentIndex === 5
        Caption {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: qsTr("Check all choices together. Keep auxiliary values unchanged.")
        }
        StudioButton {
            text: qsTr("Check edits")
            enabled: !view.app.inspecting && !candidateCheck.partial && !!view.report?.values
                && candidateCheck.selected?.dataset === view.record?.candidate?.dataset
                && view.choices.length > 0 && view.choices.length === view.mapping?.decisions.length
            onClicked: {
                view.failure = ""
                view.app.investigate("formulation.review", JSON.stringify({file: source.currentText,
                    mode: "check", candidate: candidateCheck.targetModel, base_values: view.report.values,
                    decisions: view.choices}))
            }
        }
    }
    StudioButton {
        Layout.fillWidth: true
        visible: saveCopy.visible
        enabled: saveCopy.enabled && !view.record?.linked_revision
        text: view.record?.linked_revision ? qsTr("Check linked to this input revision") : qsTr("Link check without changing the starting plan")
        onClicked: {
            view.failure = ""
            view.app.investigate("formulation.save_candidate", JSON.stringify({file: source.currentText,
                artifact: view.record.artifact, review: view.record.review, link_only: true}))
        }
    }
    StudioButton {
        id: saveCopy
        Layout.fillWidth: true
        visible: tab.currentIndex === -1 && outputTab.currentIndex === 5 && !!view.record?.review
            && view.report?.status === "feasible" && view.report?.domain_verdict !== "fail"
            && view.record?.candidate?.evaluation?.feasible === true
        enabled: !view.app.inspecting && candidateCheck.selected?.dataset === view.record?.candidate?.dataset
            && view.choices.length === view.mapping?.decisions.length
            && view.mapping.decisions.every(d => view.choices.some(c => c.id === d.id && c.value === d.decoded))
        text: view.record?.child_dataset ? qsTr("Open corrected dataset") : qsTr("Save checked edits as new dataset")
        onClicked: {
            const child = view.record.child_dataset
            if (child) view.openCandidate(child.model, child.id)
            else {
                view.failure = ""
                view.app.investigate("formulation.save_candidate", JSON.stringify({file: source.currentText,
                    artifact: view.record.artifact, review: view.record.review,
                    problem: view.originProblem?.id, problem_revision: view.originProblem?.revision}))
            }
        }
    }
    Caption {
        visible: tab.currentIndex === -1
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        textFormat: Text.PlainText
        text: qsTr("Declared assumptions: %1").arg(view.mapping?.assumptions.join("  ·  ") || qsTr("none supplied"))
    }
    ListView {
        visible: tab.currentIndex === -1
        Layout.fillWidth: true
        Layout.fillHeight: true
        clip: true
        model: view.mapping?.decisions ?? []
        ScrollBar.vertical: ScrollBar {}
        spacing: Theme.space(4)
        delegate: GridLayout {
            id: decision
            columns: 4
            required property var modelData
            width: ListView.view.width - Theme.space(5)
            Caption { Layout.fillWidth: true; wrapMode: Text.Wrap; textFormat: Text.PlainText; text: decision.modelData.id }
            Caption { Layout.fillWidth: true; wrapMode: Text.Wrap; textFormat: Text.PlainText; text: decision.modelData.decoded ?? (decision.modelData.round_trip === false ? qsTr("Not one-hot") : "—") }
            ComboBox {
                Layout.preferredWidth: 126
                Accessible.name: decision.modelData.id
                enabled: !view.app.inspecting && !Object.keys(view.pins).length
                model: [qsTr("Free")].concat(decision.modelData.choices.map(c => c.value))
                currentIndex: decision.modelData.choices.findIndex(c => view.choices.some(d => d.id === decision.modelData.id && d.value === c.value)) + 1
                onActivated: index => {
                    const next = view.choices.filter(d => d.id !== decision.modelData.id)
                    if (index > 0) next.push({id: decision.modelData.id, value: decision.modelData.choices[index-1].value})
                    view.choices = next
                }
            }
            StudioButton {
                text: source.currentText + ":" + decision.modelData.line
                Layout.maximumWidth: decision.width * 0.32
                kind: "quiet"
                enabled: !view.app.inspecting
                onClicked: {
                    matrix.highlight(decision.modelData.row)
                    matrix.column = decision.modelData.choices.find(c => c.value === decision.modelData.decoded)?.index ?? decision.modelData.choices[0].index
                    view.readSource(decision.modelData.line, 0)
                }
            }
            Caption {
                Layout.columnSpan: 4
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                text: decision.modelData.entity + " · " + decision.modelData.variable + " · " + decision.modelData.rule + "\n" + decision.modelData.choices.map(c => c.column + " = " + c.value).join("   ·   ")
            }
        }
    }
    SnapshotSource {
        id: snapshot
        visible: tab.currentIndex === 3
        Layout.fillWidth: true
        Layout.fillHeight: true
        busy: view.app.inspecting
        decisions: snapshot.page?.input ? [] : view.mapping?.decisions ?? []
        onRequest: (line, part) => view.readSource(line, part, snapshot.page?.input)
        onLocate: row => view.selectRow(row)
        Connections {
            target: source
            function onCurrentTextChanged() { snapshot.page = null; snapshot.digest = "" }
        }
    }
    RowLayout {
        id: lookup
        visible: tab.currentIndex === 0 || tab.currentIndex === 1
        readonly property var matches: {
            const query = findName.text.trim().toLowerCase()
            if (!visible || !query) return []
            const hits = []
            const terms = query.split(/\s+/)
            const vars = tab.currentIndex === 0
            const entries = vars ? view.columns : view.report?.rows ?? []
            for (let i = 0; i < entries.length; ++i) {
                const label = (vars ? view.variable(i) : entries[i].name ?? ("r[" + i + "]")).toLowerCase()
                if (terms.every(term => label.includes(term))) hits.push(i)
            }
            return hits
        }
        readonly property int position: matches.indexOf(items.currentIndex)
        function navigate(step: int) {
            if (!matches.length) return
            const pos = position < 0 ? (step < 0 ? matches.length - 1 : 0) : (position + step + matches.length) % matches.length
            const index = matches[pos]
            items.currentIndex = index
            items.positionViewAtIndex(index, ListView.Center)
            if (tab.currentIndex === 0) matrix.column = index
            else matrix.highlight(index)
        }
        SearchField {
            id: findName
            Layout.fillWidth: true
            Layout.minimumWidth: 80
            placeholderText: tab.currentIndex === 0 ? qsTr("Find variable") : qsTr("Find constraint")
            Accessible.name: placeholderText
            onAccepted: lookup.navigate(1)
            Connections {
                target: source
                function onCurrentTextChanged() { findName.clear() }
            }
            Connections {
                target: tab
                function onCurrentIndexChanged() { findName.clear() }
            }
        }
        Caption {
            visible: !!findName.text.trim()
            text: lookup.position < 0 ? qsTr("%1 matches").arg(lookup.matches.length) : qsTr("%1 of %2").arg(lookup.position + 1).arg(lookup.matches.length)
        }
        StudioButton { text: qsTr("Previous"); enabled: lookup.matches.length > 0; onClicked: lookup.navigate(-1) }
        StudioButton { text: qsTr("Next"); enabled: lookup.matches.length > 0; onClicked: lookup.navigate(1) }
    }
    ListView {
        id: items
        visible: tab.currentIndex !== -1 && tab.currentIndex !== 3
        currentIndex: -1
        highlightMoveDuration: 0
        highlightResizeDuration: 0
        highlight: Rectangle {
            color: Theme.raised
            Rectangle { width: 3; height: parent.height; color: Theme.mint }
        }
        activeFocusOnTab: true
        keyNavigationEnabled: true
        Layout.fillWidth: true
        Layout.fillHeight: true
        clip: true
        spacing: Theme.space(2)
        ScrollBar.vertical: ScrollBar {}
        model: tab.currentIndex === 0 ? view.columns : tab.currentIndex === 1 ? view.report?.rows ?? [] : view.report?.hessian ?? []
        delegate: GridLayout {
            id: row
            columns: variableRow ? 4 : 2
            rowSpacing: 0
            required property var modelData
            required property int index
            readonly property bool variableRow: tab.currentIndex === 0
            HoverHandler { id: rowHover }
            TapHandler { onTapped: { items.currentIndex = row.index; if (row.variableRow) matrix.column = row.index; else if (tab.currentIndex === 1) matrix.reveal(row.index) } }
            width: items.width - Theme.space(5)
            Caption {
                Layout.columnSpan: row.columns
                Layout.leftMargin: Theme.space(2)
                Layout.fillWidth: true
                Layout.preferredWidth: 0
                wrapMode: Text.WrapAnywhere
                elide: Text.ElideNone
                color: row.ListView.isCurrentItem ? Theme.mint : Theme.text
                font.family: tab.currentIndex === 1 ? view.app.bodyFamily : view.app.monoFamily
                text: row.variableRow ? view.variable(row.index) : tab.currentIndex === 1 ? row.modelData.name ?? ("r[" + row.index + "]") : "Q[" + row.modelData[0] + ", " + row.modelData[1] + "]"
            }
            Caption { visible: tab.currentIndex !== 1; Layout.leftMargin: Theme.space(2); Layout.preferredWidth: 76; elide: Text.ElideRight; color: Theme.muted; font.family: view.app.monoFamily; text: tab.currentIndex === 2 ? String(row.modelData[2]) : view.bounds(row.modelData) }
            EquationText {
                Layout.fillWidth: true
                Layout.preferredWidth: 0
                Layout.leftMargin: Theme.space(2)
                visible: tab.currentIndex === 1
                font.pixelSize: Theme.sizeTitle
                wrapMode: Text.Wrap
                expression: visible ? constraint(row.modelData, i => view.variable(i)) : ""
            }
            Caption {
                visible: tab.currentIndex !== 1
                Layout.fillWidth: true
                wrapMode: Text.WrapAnywhere
                color: Theme.faint
                font.pixelSize: Theme.sizeMeta
                text: row.variableRow ? (row.modelData.integer ? qsTr("Integer") : qsTr("Continuous")) + qsTr("  ·  cost %1").arg(row.modelData.cost)
                                      : tab.currentIndex === 2 ? view.variable(row.modelData[0]) + " × " + view.variable(row.modelData[1]) : ""
            }
            Caption {
                visible: row.variableRow
                Layout.preferredWidth: 64
                elide: Text.ElideRight
                font.family: view.app.monoFamily
                readonly property var value: view.report?.values?.[row.index]
                color: value === undefined ? Theme.faint : Theme.mint
                text: value === undefined ? "—" : String(value)
            }
            // A pin is an edit, not a column of empty boxes: the field shows
            // on the row in hand, or once it holds a value.
            TextField {
                id: pin
                visible: row.variableRow
                opacity: activeFocus || length > 0 || rowHover.hovered || row.ListView.isCurrentItem ? 1 : 0
                Behavior on opacity { NumberAnimation { duration: Theme.motion; easing.type: Easing.OutCubic } }
                font.family: view.app.monoFamily
                enabled: !view.app.inspecting && !view.choices.length
                Layout.preferredWidth: 86
                onActiveFocusChanged: if (activeFocus) {
                    matrix.column = row.index
                    if (items.currentIndex !== row.index) {
                        // ListView moves focus to the delegate when selection changes.
                        items.currentIndex = row.index
                        forceActiveFocus()
                    }
                }
                Accessible.name: qsTr("Fix %1").arg(view.variable(row.index))
                placeholderText: qsTr("Free")
                text: String(view.pins[row.index] ?? "")
                validator: DoubleValidator { locale: "C" }
                onTextEdited: {
                    const updated = Object.assign({}, view.pins)
                    if (!text.trim()) delete updated[row.index]
                    else updated[row.index] = text
                    view.pins = updated
                }
            }
        }
    }
    }
    Meta { Layout.fillWidth: true; visible: outputTab.currentIndex === 2; text: view.record ? "HiGHS " + view.record.report.highs + "   ·   SHA-256  " + view.record.digest : "" }
    }
    }
}
