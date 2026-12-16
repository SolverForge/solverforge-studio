import QtQuick
import QtTest
import "../qml" as Studio

Item {
    width: 400
    height: 300
    ListModel { id: first; property var readingPosition: null }
    ListModel { id: second; property var readingPosition: null }
    Studio.TranscriptView {
        id: view
        anchors.fill: parent
        spacing: 16
        bottomMargin: 16
        visible: count > 0
        model: first
        delegate: Item {
            required property int index
            width: view.width
            height: 40 + (index % 3) * 20
        }
    }
    TestCase {
        name: "Transcript"
        when: windowShown
        function test_switchWhileStreaming() {
            for (let i = 0; i < 80; ++i) {
                first.append({number: i})
                second.append({number: i})
            }
            tryVerify(() => view.contentY > 0 && view.atYEnd)
            mouseWheel(view, 100, 100, 0, 480)
            tryCompare(view, "atYEnd", false)
            tryCompare(view, "moving", false)
            verify(!view.following)
            view.remember()
            const anchor = first.readingPosition
            verify(anchor !== null)
            view.model = second
            tryCompare(view, "atYEnd", true)
            first.append({number: 80})
            second.append({number: 80})
            tryCompare(view, "atYEnd", true)
            view.remember()
            view.model = first
            tryCompare(view, "restoring", false)
            verify(!view.following)
            compare(view.contentY - view.itemAtIndex(anchor.row).y, anchor.offset)
            first.append({number: 81})
            view.forceLayout()
            wait(0)
            compare(view.contentY - view.itemAtIndex(anchor.row).y, anchor.offset)
            view.remember()
            view.model = second
            tryCompare(view, "atYEnd", true)
        }
    }
}
