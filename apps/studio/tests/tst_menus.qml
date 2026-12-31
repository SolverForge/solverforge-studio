import QtQuick
import QtQuick.Controls
import QtTest
import ai.solverforge.studio

Item {
    id: page
    width: 400
    height: 200
    TextInput { id: before; text: "before" }
    Digest { id: tag; y: 40; digest: "0123456789abcdef"; copyable: true }
    TextInput { id: after; y: 150; width: 200; height: 20; text: "after" }
    QtObject {
        id: desktop
        property string copied: ""
        function copyText(text: string) { copied = text }
    }
    TestCase {
        name: "Menus"
        when: windowShown
        function init() {
            Theme.desktop = desktop
            desktop.copied = ""
            before.forceActiveFocus()
            mouseMove(page, 390, 190)
            tryVerify(() => !tag.ToolTip.toolTip?.visible)
            // Its tooltip is already up when the menu opens over it.
            mouseMove(tag, 30, 5)
            tryVerify(() => tag.ToolTip.toolTip.visible)
            mouseClick(tag, 30, 5, Qt.RightButton)
            tryVerify(() => String(page.Window.activeFocusItem).startsWith("QQuickPopupItem"))
        }
        function cleanup() { Theme.desktop = null }
        function test_theRecordHasTheKeyboardAgain() {
            keyClick(Qt.Key_Escape)
            tryVerify(() => tag.activeFocus)
            keyClick(Qt.Key_C, Qt.ControlModifier)
            compare(desktop.copied, tag.digest)
        }
        function test_aClickElsewhereKeepsItsPlace() {
            mouseClick(after, 5, 5)
            tryVerify(() => after.activeFocus)
            wait(50)
            verify(after.activeFocus)
        }
    }
}
