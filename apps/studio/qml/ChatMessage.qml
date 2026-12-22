pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import ai.solverforge.studio

Column {
    id: message
    required property var blocks
    required property string mono
    required property string roleName
    required property bool streaming
    spacing: Theme.space(2)
    // Use indices rather than replacing a list model on every token. Earlier
    // delegates retain selection and horizontal position as the tail grows.
    Repeater {
        model: message.blocks.length
        delegate: Rectangle {
            id: block
            required property int index
            readonly property var dataBlock: message.blocks[index] ?? ({kind: "plain", text: ""})
            readonly property string kind: dataBlock.kind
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
                    selectedTextColor: Theme.mintInk
                    selectionColor: Theme.mint
                    color: message.roleName === "reasoning" ? Theme.faint
                         : message.roleName === "notice" || block.kind === "quote" ? Theme.muted : Theme.text
                    font.italic: message.roleName === "reasoning"
                    font.pixelSize: block.kind === "code" || block.kind === "table" || message.roleName === "notice" || message.roleName === "reasoning" ? Theme.sizeUi : Theme.sizeBody
                    font.family: block.kind === "code" ? message.mono : Qt.application.font.family
                    wrapMode: block.wide ? TextEdit.NoWrap : TextEdit.Wrap
                    textFormat: block.kind === "code" || block.kind === "plain" ? TextEdit.PlainText : TextEdit.RichText
                    text: (textFormat === TextEdit.RichText ? "<style>a {color:" + Theme.blue + "} code {font-family:'" + message.mono + "'; background-color:" + Theme.raised + "} th {background-color:" + Theme.raised + "} td,th {border:1px solid " + Theme.edge + "} p,h1,h2,h3,h4 {margin:0}</style>" : "") + block.dataBlock.text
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
        }
    }
}
