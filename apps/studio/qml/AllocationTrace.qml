pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import ai.solverforge.studio

// A projection of the selected assignment; never fill an unassigned decision.
Rectangle {
    id: trace
    required property var mapping
    required property var counts
    required property bool reducedMotion
    required property int selectedRow
    signal inspectColumn(int row, int column)
    signal revealNode(real top, real bottom)
    readonly property var decisions: mapping?.decisions ?? []
    readonly property var capacityResources: mapping?.capacity?.resources ?? []
    readonly property real rightX: width * 0.70
    readonly property real leftX: width * 0.27
    property string hoveredId: ""
    clip: true
    color: Theme.canvas
    function position(i: int, n: int): real { return 32 + (height - 44) * (i + 0.5) / Math.max(1, n) }
    function loadFor(id: string): var { return counts?.resources?.find(r => r.id === id) }
    function tint(id: string): color {
        const r = loadFor(id)
        return r && r.load > r.capacity ? Theme.coral : Theme.mint
    }
    component Legend: Text {
        y: 12
        color: Theme.muted
        font.pixelSize: Theme.sizeUi
        font.weight: Font.Medium
        textFormat: Text.PlainText
    }
    Legend { x: trace.leftX - 160; text: qsTr("Decisions") }
    Legend { x: trace.rightX + 22; text: (trace.counts?.resources ? qsTr("Checked load") : qsTr("Starting load")) + "  /  " + trace.mapping.capacity.unit }
    Canvas {
        id: loom
        anchors.fill: parent
        onWidthChanged: requestPaint()
        onHeightChanged: requestPaint()
        Connections {
            target: trace
            function onMappingChanged() { loom.requestPaint() }
            function onCountsChanged() { loom.requestPaint() }
            function onHoveredIdChanged() { loom.requestPaint() }
            function onSelectedRowChanged() { loom.requestPaint() }
        }
        onPaint: {
            const ctx = getContext("2d")
            ctx.reset()

            const a = trace.leftX, b = trace.rightX, mid = (a+b)/2
            trace.decisions.forEach((d,i) => {
                const y = trace.position(i, trace.decisions.length)
                trace.capacityResources.forEach((r,j) => {
                    const picked = d.decoded === r.id
                    if (!d.choices.some(c => c.value === r.id)) return
                    const lit = trace.hoveredId ? trace.hoveredId === d.id || trace.hoveredId === r.id : trace.selectedRow === d.row
                    const end = trace.position(j, trace.capacityResources.length)
                    if (d.decoded && !picked && !lit) return
                    ctx.beginPath()
                    ctx.moveTo(a,y)
                    ctx.bezierCurveTo(mid,y,mid,end,b,end)
                    ctx.strokeStyle = picked ? trace.tint(r.id) : Theme.muted
                    ctx.globalAlpha = lit ? 1 : picked ? (trace.hoveredId ? 0.35 : 1) : 0.4
                    ctx.lineWidth = picked ? (lit ? 4 : 2) : 1
                    ctx.stroke()
                    ctx.globalAlpha = 1
                })
            })
        }
    }
    Repeater {
        model: trace.decisions
        AbstractButton {
            id: node
            required property var modelData
            required property int index
            x: trace.leftX - 160; width: 166; height: 42
            y: trace.position(index, trace.decisions.length) - height / 2
            hoverEnabled: true
            onActiveFocusChanged: if (activeFocus) trace.revealNode(y, y + height)
            onHoveredChanged: trace.hoveredId = hovered ? modelData.id : ""
            Accessible.name: modelData.id + " · " + (modelData.decoded ?? qsTr("Unassigned"))
            onClicked: {
                const choice = modelData.choices.find(c => c.value === modelData.decoded) ?? modelData.choices[0]
                trace.inspectColumn(modelData.row, choice.index)
            }
            Text {
                anchors.verticalCenter: parent.verticalCenter
                width: parent.width - 22
                text: node.modelData.id
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: node.hovered || node.visualFocus || trace.selectedRow === node.modelData.row ? Theme.mint : Theme.text
                font.pixelSize: Theme.sizeHero; font.weight: Font.DemiBold
            }
            Rectangle { anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter; width: 12; height: 12; radius: 6; color: Theme.canvas; border.width: 2; border.color: node.modelData.decoded ? trace.tint(node.modelData.decoded) : Theme.muted }
        }
    }
    Repeater {
        model: trace.capacityResources
        Item {
            id: resource
            required property var modelData
            required property int index
            readonly property var checkedLoad: trace.loadFor(modelData.id)

            readonly property real amount: checkedLoad?.load ?? modelData.initial
            readonly property color ink: trace.tint(modelData.id)
            x: trace.rightX; width: Math.min(290, trace.width - x - 12); height: 44
            y: trace.position(index, trace.capacityResources.length) - 22
            HoverHandler { onHoveredChanged: trace.hoveredId = hovered ? resource.modelData.id : "" }
            Rectangle { x: -5; y: 17; width: 10; height: 10; radius: 5; color: resource.ink }
            Text { x: 22; width: parent.width - total.width - 30; elide: Text.ElideRight; textFormat: Text.PlainText; text: resource.modelData.id; color: Theme.text; font.weight: Font.DemiBold; font.pixelSize: Theme.sizeTitle }
            Text { id: total; anchors.right: parent.right; text: resource.amount + " / " + resource.modelData.capacity; color: resource.ink; font.family: "JetBrains Mono"; font.pixelSize: Theme.sizeBody }
            Rectangle {
                x: 22; y: 34; height: 4; width: parent.width - 22; color: Theme.separator
                Rectangle {
                    height: parent.height; color: resource.ink
                    width: parent.width * Math.min(1, resource.amount / Math.max(1, resource.modelData.capacity))
                    Behavior on width { enabled: !trace.reducedMotion; NumberAnimation { duration: Theme.motion; easing.type: Easing.OutCubic } }
                }

            }
        }
    }
}
