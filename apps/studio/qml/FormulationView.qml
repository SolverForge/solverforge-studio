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
    readonly property var saved: record?.regressions ?? []
    readonly property bool captured: saved.some(r => r.artifact === record?.artifact)
    readonly property bool ready: !!report && report.supported && !app.inspecting
    spacing: Theme.space(3)

    function run(mode: string) {
        if (!source.currentText || app.inspecting) return
        failure = ""
        const args = {file: source.currentText, mode: mode}
        if (mode === "check") {
            args.values = columns.map((col,i) => Number(pins[i]))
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
        app.investigate("formulation." + action, JSON.stringify({file: source.currentText, artifact: artifact}))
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
            else if (result.file === source.currentText) {
                if (result.captured) {
                    if (result.captured === view.record?.artifact)
                        view.record = Object.assign({}, view.record, {regressions: result.regressions})
                } else {
                    view.record = result
                    if (result.replay) {
                        view.pins = {}
                        claim.clear()
                        tab.currentIndex = 0
                    }
                }
            }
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
            onActivated: { view.record = null; view.pins = {}; claim.clear(); view.run("inspect") }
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
        text: {
            const r = view.report
            if (!r) return ""
            if (r.mode === "inspect") return r.supported ? qsTr("Source model") : qsTr("Cannot certify quadratic curvature")
            const status = r.status === "objective_mismatch" ? qsTr("Feasible assignment, incorrect objective") : r.status.replace(/_/g, " ")
            return qsTr("%1  ·  %2").arg(r.mode).arg(status) + (r.objective !== undefined ? qsTr("   ·   objective %1").arg(r.objective) : "") + (r.bound != null ? qsTr("   ·   bound %1").arg(r.bound) : "")
        }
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
        visible: !!view.report
        StudioButton {
            text: qsTr("Use result values")
            enabled: !!view.report?.values && !view.app.inspecting
            onClicked: {
                const next = {}
                view.report.values.forEach((v,i) => next[i] = String(v))
                view.pins = next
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
            text: qsTr("Check assignment")
            enabled: !view.app.inspecting && !view.invalidPins && view.columns.length > 0 && Object.keys(view.pins).length === view.columns.length && (!claim.text.trim() || (claim.acceptableInput && Number.isFinite(Number(claim.text))))
            onClicked: view.run("check")
        }
        Caption {
            Layout.fillWidth: true
            text: qsTr("Enter every variable to check without solving.")
        }
    }
    RowLayout {
        visible: !!view.report?.reduced || view.saved.length > 0
        StudioButton {
            visible: !!view.report?.reduced && !view.record?.replay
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
            model: view.saved.map(r => (r.severity === "infeasible" ? qsTr("Infeasible") : qsTr("Objective mismatch")) + "  ·  " + r.artifact.slice(0, 10))
            onModelChanged: currentIndex = Math.max(0, view.saved.findIndex(r => r.artifact === (view.record?.replay?.artifact ?? view.record?.artifact)))
        }
        StudioButton {
            visible: regressionPicker.visible
            text: qsTr("Replay regression")
            enabled: !view.app.inspecting && !!view.saved[regressionPicker.currentIndex]
            onClicked: view.regression("replay", view.saved[regressionPicker.currentIndex].artifact)
        }
        Caption {
            Layout.fillWidth: true
            visible: !!view.record?.replay
            text: view.record?.replay?.reproduced ? qsTr("Original and reduced checks reproduced") : qsTr("Results differ from saved evidence")
        }
    }
    Caption {
        Layout.fillWidth: true
        visible: !!view.report?.reduced
        color: Theme.coral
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
        visible: count > 0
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
                if (v.row !== undefined) return qsTr("%1: activity %2 outside %3 by %4").arg(view.report.rows[v.row].name ?? ("r[" + v.row + "]")).arg(v.activity).arg(view.bounds(view.report.rows[v.row])).arg(v.residual)
                if (v.column !== undefined) return v.fractional !== undefined ? qsTr("%1 must be an integer, got %2").arg(view.variable(v.column)).arg(v.fractional) : qsTr("%1 outside bounds by %2").arg(view.variable(v.column)).arg(v.bound_residual)
                return qsTr("Objective mismatch: claimed %1, calculated %2").arg(v.reported).arg(v.reconstructed)
            }
            onClicked: {
                tab.currentIndex = modelData.row !== undefined ? 1 : 0
                items.currentIndex = modelData.row ?? modelData.column ?? 0
                items.positionViewAtIndex(items.currentIndex, ListView.Beginning)
            }
        }
    }
    RowLayout {
        ComboBox { id: tab; model: [qsTr("Variables"), qsTr("Constraints"), qsTr("Quadratic terms")]; Accessible.name: qsTr("Show model details") }
        Item { Layout.fillWidth: true }
        StudioButton { text: qsTr("Clear pins"); kind: "quiet"; enabled: Object.keys(view.pins).length > 0 && !view.app.inspecting; onClicked: { view.pins = {}; claim.clear() } }
        StudioButton { text: view.invalidPins ? qsTr("Check fixed values") : qsTr("Complete with %1 fixed").arg(Object.keys(view.pins).length); enabled: view.ready && !view.invalidPins && Object.keys(view.pins).length > 0; onClicked: view.run("completion") }
    }
    Rule {}
    ListView {
        id: items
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
        delegate: RowLayout {
            id: row
            required property var modelData
            required property int index
            readonly property bool variableRow: tab.currentIndex === 0
            TapHandler { onTapped: items.currentIndex = row.index }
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
