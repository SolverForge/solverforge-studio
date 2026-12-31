pragma ComponentBehavior: Bound
import QtQuick
import ai.solverforge.studio

// Lies over one record and opens its actions on a right-click. The record's
// own item sends it the keyboard with `Keys.forwardTo`, so Menu and Shift+F10
// open the same menu beside it. The innermost record under the pointer answers.
Item {
    id: area

    /// The record's actions for a point of it; see ActionMenu.
    required property var actions
    /// The keyboard opened it: there is no point to ask about.
    readonly property point nowhere: Qt.point(-1, -1)
    /// The record is about to show its menu: select it, and nothing else.
    signal opening()
    /// While its menu is open the record is tinted, so it is plain what the
    /// menu is about. Off where the area holds many things.
    property bool marks: true
    /// What has the keyboard again when the menu closes.
    property Item home: parent
    property ActionMenu current: null

    anchors.fill: parent
    function open(at: point) {
        opening()
        const keyboard = at.x < 0
        const list = actions.call(area, at)
        // Made for this opening alone: a page can hold thousands of records.
        const menu = made.createObject(area) as ActionMenu
        menu.show(list, area, keyboard ? Theme.space(3) : at.x, keyboard ? Math.min(height, Theme.space(8)) : at.y, keyboard)
        if (!keyboard) menu.home = home
        if (menu.visible) current = menu
        else menu.destroy()
    }
    Keys.onPressed: event => {
        event.accepted = Theme.asksForMenu(event)
        if (event.accepted) open(nowhere)
    }
    TapHandler {
        acceptedButtons: Qt.RightButton
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: point => area.open(Qt.point(point.position.x, point.position.y))
    }
    Rectangle {
        anchors.fill: parent
        radius: 3
        color: Theme.mint
        opacity: area.marks && area.current?.visible ? 0.08 : 0
        Behavior on opacity { NumberAnimation { duration: Theme.motion } }
    }
    Component {
        id: made
        ActionMenu { id: once; onVisibleChanged: if (!visible) once.destroy(1000) }
    }
}
