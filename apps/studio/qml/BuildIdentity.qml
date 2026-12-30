pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

ColumnLayout {
    id: details
    required property var identity
    required property string monoFamily
    spacing: Theme.space(1)
    visible: !!identity
    Rule {}
    Repeater {
        model: details.identity ? [
            [qsTr("Binary"), details.identity.binary_sha256, true],
            [qsTr("Source"), details.identity.source_tree, true],
            ["Cargo.lock", details.identity.cargo_lock_sha256, true],
            ["solver.toml", details.identity.solver_toml_sha256, true],
            [qsTr("Compiler"), details.identity.rustc, false],
            [qsTr("Target"), details.identity.target, false],
            [qsTr("Profile"), details.identity.profile, false]
        ] : []
        delegate: RowLayout {
            id: field
            required property var modelData
            readonly property string value: modelData[1] ?? "—"
            Layout.fillWidth: true
            Meta { Layout.preferredWidth: 112; text: field.modelData[0]; color: Theme.muted }
            Caption {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                font.family: details.monoFamily
                color: Theme.text
                text: field.modelData[2] ? field.value.slice(0, 12) : field.value.split("\n")[0].trim()
                Accessible.description: field.value
                HoverHandler { id: hover }
                ToolTip.visible: hover.hovered && (truncated || text !== field.value)
                ToolTip.text: field.value
                ContextArea { actions: () => [{text: qsTr("Copy %1").arg(field.modelData[0]), icon: "copy", applies: !!field.modelData[1], run: () => Theme.desktop.copyText(field.value)}] }
            }
        }
    }
}
