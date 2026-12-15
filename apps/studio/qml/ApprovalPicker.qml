pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

Popup {
    id: picker
    required property Conversation chat
    property bool saving: false
    property string problem: ""
    property string original: ""
    property string choice: ""
    parent: Overlay.overlay
    width: Math.min(440, parent.width - 24)
    padding: 16
    modal: true
    focus: true
    closePolicy: saving ? Popup.NoAutoClose : Popup.CloseOnEscape | Popup.CloseOnPressOutside
    background: Rectangle { color: Theme.surface; border.color: Theme.separator; radius: Theme.radius }

    function showAt(anchor: Item) {
        const point = anchor.mapToItem(parent, 0, 0)
        x = Math.max(12, Math.min(point.x, parent.width - width - 12))
        y = Math.max(12, Math.min(point.y - implicitHeight - 8, parent.height - implicitHeight - 12))
        original = chat.approvalMode
        choice = original
        problem = ""
        saving = false
        open()
    }
    onChatChanged: if (visible) close()
    Connections {
        target: picker.chat
        enabled: picker.visible
        function onBackendStateChanged() {
            if (picker.chat.backendState !== "ready") picker.close()
        }
        function onApprovalSaved(error: string) {
            picker.saving = false
            if (!error) picker.close()
            else picker.problem = error
        }
    }
    contentItem: ColumnLayout {
        spacing: 8
        Heading { text: qsTr("Command approvals") }
        Text {
            Layout.fillWidth: true
            text: qsTr("All chats on %1").arg(picker.chat.backendDetail)
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            font.pixelSize: Theme.sizeMeta
            color: Theme.muted
        }
        Repeater {
            model: [
                {mode: "manual", title: qsTr("Manual"), detail: qsTr("Ask before running flagged commands.")},
                {mode: "smart", title: qsTr("Smart"), detail: qsTr("Let Hermes decide and ask when unsure.")},
                {mode: "off", title: qsTr("Off"), detail: qsTr("Run without approval prompts.")}
            ]
            delegate: AbstractButton {
                id: option
                required property var modelData
                readonly property bool selected: picker.choice === modelData.mode
                Layout.fillWidth: true
                enabled: !picker.saving
                hoverEnabled: true
                padding: 10
                Accessible.role: Accessible.RadioButton
                Accessible.checked: selected
                Accessible.name: modelData.title + ". " + modelData.detail
                onClicked: picker.choice = modelData.mode
                Keys.onReturnPressed: click()
                background: Rectangle {
                    color: option.selected || option.hovered ? Theme.hover : "transparent"
                    border.color: option.visualFocus ? Theme.mint : "transparent"
                    Rectangle { width: 3; height: parent.height; visible: option.selected; color: Theme.mint }
                }
                contentItem: RowLayout {
                    Text { text: option.modelData.title; color: option.selected ? Theme.mint : Theme.text; font.pixelSize: Theme.sizeUi; Layout.preferredWidth: 68 }
                    Text { text: option.modelData.detail; color: Theme.muted; font.pixelSize: Theme.sizeMeta; Layout.fillWidth: true; wrapMode: Text.WordWrap }
                }
            }
        }
        Text {
            Layout.fillWidth: true
            visible: text !== ""
            text: picker.problem || (!picker.saving && picker.original !== picker.chat.approvalMode ? qsTr("Mode changed elsewhere. Reopen to review.") : "")
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Theme.coral
            font.pixelSize: Theme.sizeMeta
        }
        RowLayout {
            Layout.alignment: Qt.AlignRight
            StudioButton { text: qsTr("Cancel"); kind: "quiet"; enabled: !picker.saving; onClicked: picker.close() }
            StudioButton {
                text: picker.saving ? qsTr("Saving…") : qsTr("Apply to profile")
                kind: "primary"
                enabled: !picker.saving && picker.choice !== picker.original && picker.original === picker.chat.approvalMode
                onClicked: {
                    picker.problem = ""
                    picker.saving = picker.chat.chooseApproval(picker.original, picker.choice)
                    if (!picker.saving) picker.problem = qsTr("Reconnect to Hermes and try again.")
                }
            }
        }
    }
}
