import QtQuick
import QtTest
import ai.solverforge.studio

Item {
    width: 640
    height: 400
    PageViewport {
        id: page
        width: 320
        height: 180
        minimumWidth: 600
        minimumHeight: 360
        Item {
            anchors.fill: parent
            Item { id: first; width: 40; height: 30; activeFocusOnTab: true }
            Item { id: last; anchors.right: parent.right; anchors.bottom: parent.bottom; width: 40; height: 30; activeFocusOnTab: true }
        }
    }
    TestCase {
        name: "PageScroll"
        when: windowShown
        function test_reach_controls() {
            first.forceActiveFocus()
            compare(page.contentY, 0)
            mouseWheel(page, 100, 100, 0, -120)
            tryVerify(() => page.contentY > 0)
            tryCompare(page, "moving", false)
            keyClick(Qt.Key_Tab)
            tryCompare(last, "activeFocus", true)
            tryCompare(page, "contentY", 180)
            tryCompare(page, "contentX", 280)
            keyClick(Qt.Key_Backtab, Qt.ShiftModifier)
            tryCompare(page, "contentY", 0)
            tryCompare(page, "contentX", 0)
            last.forceActiveFocus()
            tryCompare(page, "contentY", 180)
            page.width = 640
            page.height = 400
            tryCompare(page, "contentY", 0)
            tryCompare(page, "contentX", 0)
        }
    }
}
