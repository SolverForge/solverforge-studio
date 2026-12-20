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
        Caption { Layout.preferredWidth: 74; text: cells.plan ? cells.plan.loads.join(" / ") : qsTr("V2 / V3"); color: cells.ink }
        Caption { Layout.preferredWidth: 86; text: cells.plan ? cells.plan.report.original_feasibility : qsTr("Original"); color: cells.ink }
        Caption { Layout.preferredWidth: 84; text: cells.plan ? cells.plan.report.domain_feasibility : qsTr("Recount"); color: cells.ink }
        Caption { Layout.preferredWidth: 58; text: cells.plan ? String(cells.plan.score.hard) : qsTr("Hard"); color: cells.ink }
    }
    Cells {
        Layout.fillWidth: true
        Layout.leftMargin: 10
        Layout.rightMargin: 10
        label: qsTr("Load check")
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
            Accessible.name: qsTr("Open %1: Van 2 %2, Van 3 %3. Original formulation: %4. Independent count: %5. SolverForge hard score: %6.")
                .arg(cells.label).arg(modelData.loads[0]).arg(modelData.loads[1]).arg(modelData.report.original_feasibility).arg(modelData.report.domain_feasibility).arg(modelData.score.hard)
            background: Rectangle {
                color: row.hovered ? Theme.hover : Theme.surface
                border.color: row.visualFocus ? Theme.mint : Theme.separator
            }
            contentItem: Cells {
                id: cells
                plan: row.modelData
                label: row.index ? qsTr("Child · +%1 min").arg(plan.minutes) : qsTr("Van 3 · %1 > 100").arg(plan.loads[1])
            }
            onClicked: check.open(index === 0)
        }
    }
    signal open(bool originalPlan)
}
