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
        QtObject {
            id: desktop
            property bool reduceMotion: true
            property string copied: ""
            function copyText(text: string) { copied = text }
        }
        // The open menu's rows, top to bottom.
        function offered(item: Item): var {
            const found = []
            for (const child of item.children) {
                if (!child.visible) continue
                if (child.act?.run) found.push(child)
                found.push(...offered(child))
            }
            return found
        }
        function test_copy() {
            Theme.desktop = desktop
            let root = message.parent
            while (root.parent) root = root.parent
            message.streaming = false
            message.written = "See **the guide**"
            message.blocks = [{kind: "prose", text: "<p><a href='https://solverforge.org'>the guide</a></p>"}, {kind: "code", text: "make check"}]
            const prose = findChild(message, "message-0")
            const code = findChild(message, "message-1")
            verify(prose && code)
            waitForRendering(message)
            const choose = (from, x, name) => {
                mouseClick(from, x, 8, Qt.RightButton)
                tryVerify(() => offered(root).some(r => r.text === name))
                // Laid out and still, so the click lands on the row it names.
                wait(100)
                const rows = offered(root), names = rows.map(r => r.text)
                mouseClick(rows.find(r => r.text === name))
                tryVerify(() => !offered(root).length)
                return names
            }
            // A link offers itself, elsewhere only the message does.
            compare(choose(prose, 12, "Copy link"), ["Open link", "Copy link", "Copy message"])
            tryCompare(desktop, "copied", "https://solverforge.org")
            compare(choose(prose, prose.width - 4, "Copy message"), ["Copy message"])
            tryCompare(desktop, "copied", "See **the guide**")
            compare(choose(code, 12, "Copy code"), ["Copy code", "Copy message"])
            tryCompare(desktop, "copied", "make check")
            Theme.desktop = null
        }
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
