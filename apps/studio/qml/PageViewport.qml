pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls

// Keep nested lists virtualized. Scroll the page itself only when its controls
// and the usable portion of its lists no longer fit together.
Flickable {
    id: viewport
    property real minimumWidth: 0
    property real minimumHeight: 0
    contentWidth: Math.max(width, minimumWidth)
    contentHeight: Math.max(height, minimumHeight)
    clip: true
    boundsBehavior: Flickable.StopAtBounds
    ScrollBar.horizontal: ScrollBar {}
    ScrollBar.vertical: ScrollBar {}

    function revealFocus() {
        const field = viewport.Window.window?.activeFocusItem
        if (!field || !viewport.visible) return
        let ancestor = field.parent
        while (ancestor && ancestor !== viewport.contentItem) ancestor = ancestor.parent
        if (!ancestor) return
        const p = field.mapToItem(viewport.contentItem, 0, 0)
        if (field.width < width && contentWidth > width)
            contentX = Math.max(0, Math.min(contentWidth - width, Math.min(p.x, Math.max(contentX, p.x + field.width - width + 14))))
        if (field.height < height && contentHeight > height)
            contentY = Math.max(0, Math.min(contentHeight - height, Math.min(p.y, Math.max(contentY, p.y + field.height - height + 14))))
    }
    Connections {
        target: viewport.Window.window
        function onActiveFocusItemChanged() { viewport.revealFocus() }
    }
}
