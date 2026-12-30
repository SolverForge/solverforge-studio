pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import ai.solverforge.studio

Column {
    id: message
    required property var blocks
    required property string mono
    required property string typeface
    required property string roleName
    required property bool streaming
    /// The message as it was written, for copying whole.
    property string written: blocks?.map(b => b.text).join("\n\n") ?? ""
    function copyActions(kind: string, text: string, picked: string, link: string): var {
        const copy = what => Theme.desktop?.copyText(what)
        return [{text: qsTr("Copy selection"), icon: "copy", sequence: "Ctrl+C", applies: picked !== "", run: () => copy(picked)},
                {text: qsTr("Open link"), icon: "external-link", applies: /^https?:\/\//.test(link), run: () => Qt.openUrlExternally(link)},
                {text: qsTr("Copy link"), icon: "link", applies: link !== "", run: () => copy(link)}, "-",
                {text: qsTr("Copy code"), icon: "copy", applies: kind === "code", run: () => copy(text)},
                {text: qsTr("Copy message"), icon: "messages-square", run: () => copy(written)}]
    }
    spacing: Theme.space(2)
    // Changing a numeric Repeater model recreates even unchanged delegates.
    // Patch the model in place to keep selection and horizontal scroll offsets.
    ListModel { id: parts }
    function syncParts() {
        if (!blocks) return
        if (parts.count > blocks.length) parts.remove(blocks.length, parts.count - blocks.length)
        for (let i = 0; i < blocks.length; ++i) {
            const next = blocks[i]
            if (i === parts.count) parts.append(next)
            else if (parts.get(i).kind !== next.kind || parts.get(i).text !== next.text) parts.set(i, next)
        }
    }
    onBlocksChanged: if (parts) syncParts()
    Component.onCompleted: syncParts()
    Repeater {
        model: parts
        delegate: Rectangle {
            id: block
            required property int index
            required property string kind
            required property string text
            readonly property bool wide: kind === "code" || kind === "table"
            readonly property int inset: wide || kind === "quote" ? Theme.space(3) : 0
            width: message.width
            height: viewport.height + 2 * inset
            radius: Theme.radius
            color: wide ? Theme.surface : "transparent"
            border.color: wide ? Theme.separator : "transparent"
            Rectangle {
                visible: block.kind === "quote"
                width: 3
                height: parent.height
                color: Theme.edge
            }
            Flickable {
                id: viewport
                x: block.inset
                y: block.inset
                width: Math.max(1, parent.width - 2 * x)
                height: paragraph.implicitHeight + (interactive ? Theme.space(3) : 0)
                objectName: "message-" + block.index
                contentWidth: block.wide ? Math.max(width, paragraph.implicitWidth) : width
                contentHeight: height
                interactive: contentWidth > width + 1
                flickableDirection: Flickable.HorizontalFlick
                boundsBehavior: Flickable.StopAtBounds
                clip: true
                activeFocusOnTab: interactive
                Keys.onLeftPressed: contentX = Math.max(0, contentX - 40)
                Keys.onRightPressed: contentX = Math.min(contentWidth - width, contentX + 40)
                ScrollBar.horizontal: ScrollBar { policy: viewport.interactive ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff }
                TextEdit {
                    id: paragraph
                    width: block.wide ? viewport.contentWidth : viewport.width
                    readOnly: true
                    selectByMouse: true
                    Keys.forwardTo: [offered]
                    selectedTextColor: Theme.mintInk
                    selectionColor: Theme.mint
                    color: message.roleName === "reasoning" ? Theme.faint
                         : message.roleName === "notice" || block.kind === "quote" ? Theme.muted : Theme.text
                    font.italic: message.roleName === "reasoning" || block.kind === "quote"
                    font.pixelSize: block.kind === "code" || block.kind === "table" || message.roleName === "notice" || message.roleName === "reasoning" ? Theme.sizeUi : Theme.sizeBody
                    font.family: block.kind === "code" ? message.mono : message.typeface
                    wrapMode: block.wide ? TextEdit.NoWrap : TextEdit.Wrap
                    textFormat: block.kind === "code" || block.kind === "plain" ? TextEdit.PlainText : TextEdit.RichText
                    readonly property string styleSheet: "<style>a {color:" + Theme.blue + "}"
                        + "code {font-family:'" + message.mono + "'; background-color:" + Theme.raised + "}"
                        + "th {background-color:" + Theme.raised + "} td,th {border:1px solid " + Theme.edge + "}"
                        + "p,h1,h2,h3,h4,blockquote {margin:0} li {margin-bottom:4px}</style>"
                    text: textFormat === TextEdit.RichText ? styleSheet + block.text : block.text
                    onLinkActivated: link => { if (/^https?:\/\//.test(link)) Qt.openUrlExternally(link) }
                }
                Rectangle {
                    visible: message.streaming && block.index === message.blocks.length - 1
                    x: paragraph.positionToRectangle(paragraph.length).x
                    y: paragraph.positionToRectangle(paragraph.length).y
                    width: 2
                    height: Theme.sizeUi
                    color: Theme.mint
                }
            }
            ContextArea {
                id: offered
                actions: at => {
                    const spot = mapToItem(paragraph, at.x, at.y)
                    return message.copyActions(block.kind, block.text, paragraph.selectedText, at.x < 0 ? "" : paragraph.linkAt(spot.x, spot.y))
                }
            }
        }
    }
}
