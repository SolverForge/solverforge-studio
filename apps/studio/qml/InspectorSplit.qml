pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// Keep both subtrees alive: hiding the inspector must not reset selection or drafts.
Item {
    id: split
    property alias primary: canvas.contentItem
    property alias details: side.contentItem
    property bool available: true
    property int minimumSide: 320
    property int minimumCanvas: 560
    property int inset: Theme.space(4)
    // When stacking leaves too little room for either surface, switch between
    // them without destroying the editor or changing the desktop preference.
    property int minimumStackHeight: 0
    readonly property bool compact: stacked && height < minimumStackHeight
    property bool inspecting: false
    readonly property bool expanded: available && (compact ? inspecting : !Theme.desktop?.inspectorCollapsed)
    readonly property bool stacked: width < minimumCanvas + minimumSide + 16
    readonly property real maximumSide: Math.min(800, width - minimumCanvas - 16)
    readonly property real extent: Math.min(maximumSide, Math.max(minimumSide, handle.pressed ? handle.preview : Theme.desktop?.inspectorWidth || 420))
    Layout.fillHeight: true
    Layout.fillWidth: true
    Layout.minimumWidth: 0
    Layout.minimumHeight: 0
    Control {
        id: canvas
        visible: !split.compact || !split.expanded
        padding: 0
        background: Rectangle { color: Theme.surface }
        clip: true
        width: split.expanded && !split.stacked ? handle.x : split.width
        height: split.expanded && split.stacked ? handle.y : split.height
    }
    Control {
        id: side
        visible: split.expanded
        clip: true
        width: split.stacked ? split.width : Math.max(0, split.extent)
        height: split.stacked && !split.compact ? Math.round(split.height * 0.44) : split.height
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        padding: split.inset
        background: Rectangle { color: Theme.surface }
    }
    MouseArea {
        id: handle
        visible: split.expanded && !split.compact
        width: split.stacked ? split.width : 16
        height: split.stacked ? 12 : split.height
        x: split.stacked ? 0 : side.x - width
        y: split.stacked ? side.y - height : 0
        hoverEnabled: true
        preventStealing: true
        enabled: !split.stacked
        activeFocusOnTab: true
        onEnabledChanged: if (!enabled) focus = false
        cursorShape: split.stacked ? Qt.ArrowCursor : Qt.SplitHCursor
        Accessible.role: Accessible.Separator
        Accessible.name: qsTr("Inspector width. Use left and right arrows to resize, or double-click to reset.")
        property real originX
        property real initial
        property real preview: 420
        property bool reset: false
        function resize(value: real) {
            if (!split.stacked) Theme.desktop.resizeInspector(Math.round(Math.min(split.maximumSide, Math.max(split.minimumSide, value))))
        }
        Keys.onLeftPressed: resize(side.width + 24)
        Keys.onRightPressed: resize(side.width - 24)
        Keys.onReturnPressed: Theme.desktop.resizeInspector(420)
        onPressed: mouse => {
            if (!split.stacked) forceActiveFocus()
            reset = false
            originX = mapToItem(null, mouse.x, 0).x
            initial = Math.min(split.maximumSide, Math.max(split.minimumSide, Theme.desktop.inspectorWidth))
            preview = initial
        }
        onPositionChanged: mouse => {
            if (pressed) preview = initial + originX - mapToItem(null, mouse.x, 0).x
        }
        onReleased: if (!reset && Math.abs(preview - initial) > 1) resize(preview)
        onDoubleClicked: {
            if (split.stacked) return
            reset = true
            Theme.desktop.resizeInspector(420)
        }
        Rectangle {
            anchors.centerIn: parent
            width: split.stacked ? parent.width : 1
            height: split.stacked ? 1 : parent.height
            color: Theme.separator
        }
        Rectangle {
            anchors.centerIn: parent
            visible: !split.stacked
            width: 3
            height: 36
            radius: 1.5
            color: handle.containsMouse || handle.pressed || handle.activeFocus ? Theme.mint : Theme.faint
        }
    }
}
