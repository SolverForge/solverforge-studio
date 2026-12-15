pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

ColumnLayout {
    id: view
    required property AppController app
    property var record: null
    property var pins: ({})
    readonly property bool invalidPins: Object.values(pins).some(v => !Number.isFinite(Number(v)))
    property string failure: ""
    readonly property var report: record?.report
    readonly property var columns: report?.columns ?? []
    readonly property bool ready: !!report && report.supported && !app.inspecting
    spacing: Theme.space(3)

    function run(mode: string) {
        if (!source.currentText || app.inspecting) return
        failure = ""
        const args = {file: source.currentText, mode: mode}
        if (mode === "completion") {
            if (invalidPins) return
            args.pins = {}
            for (const key of Object.keys(pins)) args.pins[key] = Number(pins[key])
        }
        app.investigate("formulation.review", JSON.stringify(args))
    }
    function initial() {
        if (visible && !record && !failure && !app.inspecting) run("inspect")
    }
    function variable(i: int): string { return columns[i]?.name ?? ("x[" + i + "]") }
    function conflictText(): string {
        const conflict = report?.conflict
        if (!conflict) return ""
        const rows = conflict.rows.map(t => (report.rows[t[0]].name ?? ("r[" + t[0] + "]")) + " (" + t[1] + ")")
        const variables = conflict.columns.map(t => variable(t[0]) + " (" + t[1] + ")")
        return qsTr("Conflicting bounds: %1").arg(rows.concat(variables).join("  ·  "))
    }
    function bounds(item: var): string { return (item.lower ?? "−∞") + "  …  " + (item.upper ?? "+∞") }
    onVisibleChanged: Qt.callLater(initial)
    Component.onCompleted: Qt.callLater(initial)
    Connections {
        target: view.app
        function onInspectingChanged() { Qt.callLater(view.initial) }
        function onReviewChanged() {
            if (!view.app.review) return
            const result = JSON.parse(view.app.review)
            if (!result.ok) view.failure = result.error
            else if (result.file === source.currentText) view.record = result
        }
    }
    RowLayout {
        Heading { text: qsTr("Formulation") }
        ComboBox {
            id: source
            Layout.fillWidth: true
            enabled: !view.app.inspecting
            Accessible.name: qsTr("Snapshot file")
            model: JSON.parse(view.app.formulations || "[]")
            onActivated: { view.record = null; view.pins = {}; view.run("inspect") }
        }
        StudioButton { text: qsTr("Solve original"); enabled: view.ready; onClicked: view.run("original") }
        StudioButton { text: qsTr("Relax integers"); enabled: view.ready && view.columns.some(c => c.integer); onClicked: view.run("relaxation") }
    }
    RowLayout {
        visible: !!view.failure
        Caption { Layout.fillWidth: true; color: Theme.coral; text: view.failure; wrapMode: Text.Wrap }
        StudioButton { text: qsTr("Inspect again"); enabled: !view.app.inspecting; onClicked: view.run("inspect") }
    }
    Caption {
        Layout.fillWidth: true
        text: !view.report ? (view.failure ? "" : qsTr("Reading snapshot…")) : qsTr("%1   ·   offset %2   ·   Variables: %3   ·   Constraints: %4   ·   Nonzeros: %5   ·   |coefficient| %6").arg(view.report.sense).arg(view.report.offset).arg(view.columns.length).arg(view.report.rows.length).arg(view.report.nonzeros).arg(view.report.coefficient_range?.join(" … ") ?? "—")
    }
    Heading {
        Layout.fillWidth: true
        visible: !!view.report
        text: !view.report ? "" : !view.report.supported ? qsTr("Cannot certify quadratic curvature") : view.report.mode === "inspect" ? qsTr("Source model") : qsTr("%1  ·  %2").arg(view.report.mode).arg(view.report.status) + (view.report.objective !== undefined ? qsTr("   ·   objective %1").arg(view.report.objective) : "") + (view.report.bound != null ? qsTr("   ·   bound %1").arg(view.report.bound) : "")
    }
    Caption {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        color: Theme.amber
        text: (view.report?.mode === "relaxation" ? qsTr("Continuous bound only. Fractional: %1. ").arg(view.report.check?.fractional.map(i => view.variable(i)).join(", ") || "—") : view.report?.mode === "completion" ? qsTr("Restricted to %1. ").arg(Object.keys(view.report.pins).map(i => view.variable(Number(i)) + " = " + view.report.pins[i]).join(", ")) : "") + qsTr("Business rules unchecked. No mapping assumed.")
    }
    Caption {
        Layout.fillWidth: true
        visible: !!view.report?.conflict || view.report?.absolute_gap != null
        wrapMode: Text.Wrap
        color: view.report?.conflict ? Theme.coral : Theme.muted
        text: view.report?.conflict ? view.conflictText() : qsTr("Absolute gap: %1").arg(view.report?.absolute_gap ?? "—") + (view.report?.relative_gap != null ? qsTr("   ·   Relative gap: %1%").arg(100 * view.report.relative_gap) : "")
    }
    RowLayout {
        ComboBox { id: tab; model: [qsTr("Variables"), qsTr("Constraints"), qsTr("Quadratic terms")]; Accessible.name: qsTr("Show model details") }
        Item { Layout.fillWidth: true }
        StudioButton { text: qsTr("Clear pins"); kind: "quiet"; enabled: Object.keys(view.pins).length > 0 && !view.app.inspecting; onClicked: view.pins = {} }
        StudioButton { text: view.invalidPins ? qsTr("Check fixed values") : qsTr("Complete with %1 fixed").arg(Object.keys(view.pins).length); enabled: view.ready && !view.invalidPins && Object.keys(view.pins).length > 0; onClicked: view.run("completion") }
    }
    Rule {}
    ListView {
        id: items
        Layout.fillWidth: true
        Layout.fillHeight: true
        clip: true
        spacing: Theme.space(2)
        ScrollBar.vertical: ScrollBar {}
        model: tab.currentIndex === 0 ? view.columns : tab.currentIndex === 1 ? view.report?.rows ?? [] : view.report?.hessian ?? []
        delegate: RowLayout {
            id: row
            required property var modelData
            required property int index
            readonly property bool variableRow: tab.currentIndex === 0
            width: items.width - Theme.space(5)
            Caption { Layout.preferredWidth: 160; color: Theme.text; text: row.variableRow ? view.variable(row.index) : tab.currentIndex === 1 ? row.modelData.name ?? ("r[" + row.index + "]") : "Q[" + row.modelData[0] + ", " + row.modelData[1] + "]" }
            Caption { Layout.preferredWidth: 160; text: tab.currentIndex === 2 ? String(row.modelData[2]) : view.bounds(row.modelData) }
            Caption {
                Layout.fillWidth: true
                wrapMode: Text.WrapAnywhere
                text: row.variableRow ? (row.modelData.integer ? qsTr("Integer") : qsTr("Continuous")) + qsTr("  ·  cost %1").arg(row.modelData.cost) : tab.currentIndex === 1 ? (row.modelData.terms ?? []).map(t => t[1] + " × " + view.variable(t[0])).join(" + ") : view.variable(row.modelData[0]) + " × " + view.variable(row.modelData[1])
            }
            Caption { visible: row.variableRow; Layout.preferredWidth: 120; color: Theme.mint; text: String(view.report?.values?.[row.index] ?? "—") }
            TextField {
                visible: row.variableRow
                enabled: !view.app.inspecting
                Layout.preferredWidth: 120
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
    Meta { Layout.fillWidth: true; text: view.record ? "HiGHS " + view.record.report.highs + "   ·   SHA-256  " + view.record.digest : "" }
}
