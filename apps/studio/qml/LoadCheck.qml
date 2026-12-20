pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// The project's checked plans as records, in the Check page's vocabulary:
// each authority a shape and a word, then the reading. The project service
// owns these numbers, including after a conversation resumes.
ColumnLayout {
    id: check
    required property var analysis
    readonly property var original: analysis?.dossier?.parent
    visible: !!original
    spacing: 0
    signal open(bool originalPlan)

    component Verdict: RowLayout {
        id: verdict
        required property string authority
        required property string value
        readonly property color tone: value === "pass" ? Theme.mint : value === "fail" ? Theme.coral : Theme.amber
        spacing: Theme.space(1)
        Rectangle {
            Layout.preferredWidth: 8
            Layout.preferredHeight: 8
            radius: verdict.value === "pass" ? 4 : 0
            color: verdict.value === "fail" ? verdict.tone : "transparent"
            border.width: 1.5
            border.color: verdict.tone
            rotation: verdict.value !== "pass" && verdict.value !== "fail" ? 45 : 0
        }
        Text { color: Theme.muted; font.pixelSize: Theme.sizeMeta; text: verdict.authority; textFormat: Text.PlainText }
    }

    Repeater {
        model: !check.original ? [] : check.analysis.record.child ? [check.original, check.analysis.record.child.plan] : [check.original]
        delegate: AbstractButton {
            id: row
            required property int index
            required property var modelData
            readonly property string label: index ? qsTr("Applied") : qsTr("Original")
            readonly property int issues: modelData.report.violations.length
            Layout.fillWidth: true
            implicitHeight: 40
            hoverEnabled: true
            focusPolicy: Qt.StrongFocus
            Accessible.role: Accessible.Button
            Accessible.name: qsTr("Open %1. Formulation: %2. Business rules: %3. Issues: %4. Objective: %5.")
                .arg(label).arg(modelData.report.original_feasibility).arg(modelData.report.domain_feasibility)
                .arg(issues).arg(modelData.objective)
            onClicked: check.open(index === 0)
            background: Rectangle {
                color: row.hovered ? Theme.hover : Theme.surface
                border.color: row.visualFocus ? Theme.mint : "transparent"
                Behavior on color { ColorAnimation { duration: Theme.motion; easing.type: Easing.OutCubic } }
                Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Theme.separator }
            }
            contentItem: RowLayout {
                spacing: Theme.space(4)
                Text {
                    Layout.leftMargin: Theme.space(3)
                    Layout.preferredWidth: 64
                    color: Theme.text
                    font.pixelSize: Theme.sizeUi
                    font.weight: Font.Medium
                    text: row.label
                    textFormat: Text.PlainText
                }
                Verdict { authority: qsTr("Formulation"); value: row.modelData.report.original_feasibility }
                Verdict { authority: qsTr("Business rules"); value: row.modelData.report.domain_feasibility }
                Item { Layout.fillWidth: true }
                Text {
                    visible: row.issues > 0
                    color: Theme.coral
                    font.family: "JetBrains Mono"
                    font.pixelSize: Theme.sizeUi
                    text: row.issues === 1 ? qsTr("1 issue") : qsTr("%1 issues").arg(row.issues)
                    textFormat: Text.PlainText
                }
                Text { color: Theme.faint; font.pixelSize: Theme.sizeMeta; text: qsTr("objective"); textFormat: Text.PlainText }
                Text {
                    Layout.leftMargin: -Theme.space(2)
                    Layout.rightMargin: Theme.space(3)
                    color: Theme.text
                    font.family: "JetBrains Mono"
                    font.pixelSize: Theme.sizeUi
                    text: String(row.modelData.objective)
                    textFormat: Text.PlainText
                }
            }
        }
    }
}
