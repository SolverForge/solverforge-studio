import QtQuick

// Keep the originating view mounted: Back restores the same model, scroll and selection.
Item {
    property var current: null
    anchors.fill: parent
    visible: current !== null
    clip: true
    function leave() {
        if (current) current.close()
    }
}
