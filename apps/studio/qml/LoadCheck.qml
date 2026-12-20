pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// The project service owns these numbers, including after a conversation resumes.
ColumnLayout {
    id: check
    required property var analysis
    readonly property var original: analysis?.dossier?.parent
    visible: !!original
    spacing: 2
    component Cells: RowLayout {
        id: cells
        required property string label
        property var plan: null
        readonly property color ink: !plan ? Theme.muted : plan.report.domain_feasibility === "fail" ? Theme.coral : Theme.text
        spacing: 6
        Caption { Layout.fillWidth: true; text: cells.label; color: cells.ink }
        Caption { Layout.preferredWidth: 74; text: cells.plan ? String(cells.plan.report.violations.length) : qsTr("Issues"); color: cells.ink }
        Caption { Layout.preferredWidth: 86; text: cells.plan ? cells.plan.report.original_feasibility : qsTr("Original"); color: cells.ink }
        Caption { Layout.preferredWidth: 84; text: cells.plan ? cells.plan.report.domain_feasibility : qsTr("Recount"); color: cells.ink }
        Caption { Layout.preferredWidth: 84; text: cells.plan ? String(cells.plan.objective) : qsTr("Objective"); color: cells.ink }
    }
    Cells {
        Layout.fillWidth: true
        Layout.leftMargin: 10
        Layout.rightMargin: 10
        label: qsTr("Check")
    }
    Repeater {
        model: !check.original ? [] : check.analysis.record.child ? [check.original, check.analysis.record.child.plan] : [check.original]
        delegate: AbstractButton {
            id: row
            required property int index
            required property var modelData
            Layout.fillWidth: true
            implicitHeight: 34
            horizontalPadding: 10
            hoverEnabled: true
            Accessible.name: qsTr("Open %1. Original formulation: %2. Independent count: %3. Objective: %4.")
                .arg(cells.label).arg(modelData.report.original_feasibility).arg(modelData.report.domain_feasibility).arg(modelData.objective)
            background: Rectangle {
                color: row.hovered ? Theme.hover : Theme.surface
                border.color: row.visualFocus ? Theme.mint : Theme.separator
            }
            contentItem: Cells {
                id: cells
                plan: row.modelData
                label: row.index ? qsTr("Applied") : qsTr("Original")
            }
            onClicked: check.open(index === 0)
        }
    }
    signal open(bool originalPlan)
}
