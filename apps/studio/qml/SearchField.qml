import QtQuick
import QtQuick.Controls
import QtQuick.Controls.impl
import ai.solverforge.studio

// The one search field: a magnifier, the plain placeholder, and the key
// that reaches it drawn as a cap until the field is in use.
TextField {
    id: field

    /// Key sequences that focus this field; the first is shown.
    property var sequences: []
    /// The list being searched, with a `grab()`. Down moves on to it.
    property var results: null

    leftPadding: Theme.space(3) + 14 + Theme.space(2)
    rightPadding: Theme.space(3) + (cap.visible ? cap.width + Theme.space(2) : 0)
    implicitWidth: 240

    Keys.onEscapePressed: event => {
        if (text === "") { event.accepted = false; return }
        clear()
    }

    Keys.onDownPressed: event => {
        if (!results?.visible) { event.accepted = false; return }
        results.grab()
    }

    IconImage {
        x: Theme.space(3)
        anchors.verticalCenter: parent.verticalCenter
        width: 14
        height: 14
        sourceSize: Qt.size(14, 14)
        source: "../assets/icons/search.svg"
        color: field.activeFocus ? Theme.mint : Theme.faint
    }

    Keycap {
        id: cap
        anchors.right: parent.right
        anchors.rightMargin: Theme.space(2)
        anchors.verticalCenter: parent.verticalCenter
        sequence: field.sequences?.[0] ?? ""
        visible: sequence !== "" && !field.activeFocus && field.length === 0
    }
}
