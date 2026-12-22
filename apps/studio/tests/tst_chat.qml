import QtQuick
import QtTest
import ai.solverforge.studio

Item {
    width: 240
    height: 480
    ChatMessage {
        id: message
        width: parent.width
        roleName: "assistant"
        streaming: true
        mono: "monospace"
        typeface: "sans-serif"
        blocks: []
    }
    ToolActivity {
        id: tool
        anchors.bottom: parent.bottom
        width: parent.width
        label: "read_file " + "directory/".repeat(50)
        phase: "running"
    }
    TestCase {
        name: "Chat"
        when: windowShown
        function test_toolStates() {
            Theme.desktop = {reduceMotion: true}
            compare(Theme.motion, 0)
            const height = tool.height
            tool.phase = "failed"
            compare(tool.ink, Theme.coral)
            compare(tool.height, height)
            tool.phase = "done"
            compare(tool.height, height)
            compare(tool.ink, Theme.faint)
            Theme.desktop = null
        }
        function test_streamingOverflow() {
            const code = {kind: "code", text: "abcdef".repeat(50)}
            const table = {kind: "table", text: "<table width='100%'><tr><td>" + "distance".repeat(40) + "</td></tr></table>"}
            message.blocks = [code, table]
            const first = findChild(message, "message-0")
            const second = findChild(message, "message-1")
            tryVerify(() => first.contentWidth > first.width && second.contentWidth > second.width)
            first.contentX = 64
            message.blocks = [code, table, {kind: "prose", text: "<p>" + "distance ".repeat(60) + "</p>"}]
            message.streaming = false
            compare(findChild(message, "message-0"), first)
            compare(first.contentX, 64)
            const last = findChild(message, "message-2")
            compare(last.contentWidth, last.width)
            verify(last.height > Theme.sizeBody * 2)
        }
    }
}
