import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// Appearance: the interface face. The bundled face is listed first, then
// every family installed on this machine.
Popup {
    id: popup

    required property var controller

    focus: true
    modal: true
    padding: Theme.space(5)
    width: 360

    background: Rectangle {
        border.color: Theme.separator
        border.width: 1
        color: Theme.surface
        radius: Theme.radius
    }

    Overlay.modal: Rectangle {
        color: "#99000000"
    }

    contentItem: ColumnLayout {
        spacing: Theme.space(3)

        Text {
            Accessible.role: Accessible.Heading
            color: Theme.text
            font.pixelSize: Theme.sizeTitle
            font.weight: Font.DemiBold
            text: qsTr("Appearance")
        }

        Text {
            Layout.fillWidth: true
            color: Theme.muted
            font.pixelSize: Theme.sizeUi
            text: qsTr("Interface font. Source and numbers stay in JetBrains Mono.")
            wrapMode: Text.WordWrap
        }

        ComboBox {
            id: picker

            Layout.fillWidth: true
            Accessible.name: qsTr("Interface font")
            currentIndex: popup.controller.fontChoice === ""
                          ? 0 : 1 + popup.controller.fontFamilies.indexOf(popup.controller.fontChoice)
            model: [qsTr("Mona Sans (bundled)")].concat(popup.controller.fontFamilies)
            onActivated: index => popup.controller.chooseFont(index === 0 ? "" : currentText)
        }

        CheckBox {
            Accessible.name: text
            checked: popup.controller.reduceMotion
            text: qsTr("Reduce motion: changes swap in place instead of sliding")
            onToggled: popup.controller.chooseReduceMotion(checked)
        }

        StudioButton {
            Layout.alignment: Qt.AlignRight
            kind: "secondary"
            text: qsTr("Done")
            onClicked: popup.close()
        }
    }
}
