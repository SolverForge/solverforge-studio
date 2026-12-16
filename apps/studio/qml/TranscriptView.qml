import QtQuick

ListView {
    id: transcript

    // Keep a row and offset, not a global scroll fraction: background turns
    // can append rows while another conversation is on screen.
    property bool following: true
    property bool restoring: false
    function remember() {
        if (!model || restoring) return
        if (following) {
            model.readingPosition = null
            return
        }
        let row = indexAt(width / 2, contentY)
        if (row < 0) row = indexAt(width / 2, contentY + spacing + 1)
        const item = itemAtIndex(row)
        if (item) model.readingPosition = {row, offset: contentY - item.y}
    }
    function restore() {
        following = !model?.readingPosition
        restoring = !following
        Qt.callLater(settle)
    }
    function settle() {
        if (!count || !visible || !height || moving) return
        if (following) {
            positionViewAtEnd()
            // ListView stops at the last delegate, before the bottom margin.
            contentY = originY + Math.max(0, contentHeight + bottomMargin - height)
        } else if (restoring) {
            const anchor = model.readingPosition
            const row = Math.min(anchor.row, count - 1)
            positionViewAtIndex(row, ListView.Beginning)
            const item = itemAtIndex(row)
            if (item) {
                const end = originY + contentHeight - height + bottomMargin
                contentY = Math.max(originY, Math.min(end, item.y + Math.min(anchor.offset, item.height - 1)))
            }
        }
        restoring = false
    }
    onMovementStarted: { following = false; restoring = false }
    onMovementEnded: { following = atYEnd; remember() }
    onModelChanged: restore()
    onCountChanged: if (following || restoring) Qt.callLater(settle)
    // Variable-height delegates can shift the origin without changing the estimate.
    onOriginYChanged: if (following && !atYEnd) Qt.callLater(settle)
    onContentHeightChanged: if (following || restoring) Qt.callLater(settle)
    onVisibleChanged: if (visible) Qt.callLater(settle)
    onHeightChanged: if (following || restoring) Qt.callLater(settle)
    Connections {
        target: transcript.model
        function onModelAboutToBeReset() { transcript.remember() }
        function onModelReset() { transcript.restore() }
    }
}
