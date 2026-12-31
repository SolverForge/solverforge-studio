pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import ai.solverforge.studio

// What a record offers, as a menu. A page describes each action once, as
// {text, icon, sequence, run}, and its toolbar and menus share it. An action
// with `applies: false` is left out here and dimmed in a toolbar; one with
// `enabled: false` is dimmed in both. "-" parts two groups.
Menu {
    id: sheet

    property var shown: []
    property var chosen: null
    /// What has the keyboard again when the menu closes.
    property Item home: null
    property bool byKeyboard: false

    function applies(action: var): bool { return !!action && (action === "-" || action.applies !== false) }
    /// Without what does not apply, and without a rule that parts nothing.
    function tidy(actions: var): var {
        const kept = []
        let parted = false
        for (const action of (actions ?? []).filter(applies)) {
            if (action === "-") { parted = kept.length > 0; continue }
            kept.push({action, parted})
            parted = false
        }
        return kept
    }
    /// Open at a point of `at`. From the keyboard the first action is current.
    function show(actions: var, at: Item, x: real, y: real, keyboard = false) {
        const rows = tidy(actions)
        if (!rows.length) return
        chosen = null
        // From the keyboard it is wherever the keyboard is, such as a search field.
        home = (keyboard ? at.Window.activeFocusItem : null) ?? at
        byKeyboard = keyboard
        shown = rows
        let widest = 0
        for (let i = 0; i < count; ++i) widest = Math.max(widest, itemAt(i).implicitWidth)
        contentWidth = Math.ceil(widest)
        popup(at, x, y)
        currentIndex = keyboard ? 0 : -1
    }

    // Opening under a resting pointer must not move the keyboard's place.
    onOpened: if (byKeyboard && (itemAt(currentIndex) as ActionItem)?.hovered) currentIndex = 0

    // Qt gives the keyboard to whatever had it before the first popup, and a
    // tooltip counts as one. A click elsewhere takes it only after this.
    onClosed: {
        home?.forceActiveFocus(Qt.PopupFocusReason)
        Qt.callLater(sheet.finish)
    }
    // An action runs once the menu has gone and the record has the keyboard
    // again, so what it opens can take the focus.
    function finish() {
        const action = chosen
        chosen = null
        action?.run()
    }

    Repeater {
        model: sheet.shown
        delegate: ActionItem {
            required property var modelData
            act: modelData.action
            parted: modelData.parted
            onTriggered: { sheet.chosen = act; if (!sheet.visible) Qt.callLater(sheet.finish) }
        }
    }
}
