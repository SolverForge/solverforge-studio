pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import ai.solverforge.studio

// A projection of the selected assignment; never fill an unassigned decision.
Rectangle {
    id: trace
    required property var mapping
    required property var counts
    signal inspectColumn(int index)
    readonly property var decisions: mapping?.decisions ?? []
    readonly property var resources: mapping?.capacity?.resources ?? []
    readonly property real rightX: width - 260
    readonly property real leftX: 164
    property string hoveredId: ""
    clip: true
    gradient: Gradient {
        orientation: Gradient.Horizontal
        GradientStop { position: 0; color: "#171e24" }
        GradientStop { position: 0.62; color: "#14191f" }
        GradientStop { position: 1; color: "#192224" }
    }
    function position(i: int, n: int): real { return 32 + (height - 44) * (i + 0.5) / Math.max(1, n) }
    function loadFor(id: string): var { return counts?.resources?.find(r => r.id === id) }
    function tint(id: string): color {
        const r = loadFor(id)
        return r && r.load > r.capacity ? Theme.coral : r ? Theme.mint : Theme.blue
    }
    component Legend: Text {
        y: 12
        color: Theme.muted
        font.pixelSize: 11
        font.weight: Font.DemiBold
        font.letterSpacing: 1.6
        textFormat: Text.PlainText
    }
    Legend { x: 22; text: qsTr("DECISIONS") }
    Legend { x: trace.rightX + 18; text: trace.counts?.resources ? qsTr("CHECKED LOAD") : qsTr("STARTING LOAD") }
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
        }
        onPaint: {
            const ctx = getContext("2d")
            ctx.reset()
            ctx.fillStyle = "#303840"
            for (let x = trace.leftX + 16; x < trace.rightX - 10; x += 16)
                for (let y = 16; y < height; y += 16) ctx.fillRect(x, y, 1, 1)
            const a = trace.leftX, b = trace.rightX, mid = (a+b)/2
            trace.decisions.forEach((d,i) => {
                const y = trace.position(i, trace.decisions.length)
                trace.resources.forEach((r,j) => {
                    const picked = d.decoded === r.id
                    if (!d.choices.some(c => c.value === r.id)) return
                    const lit = trace.hoveredId === d.id || trace.hoveredId === r.id
                    const end = trace.position(j, trace.resources.length)
                    const gradient = ctx.createLinearGradient(a,0,b,0)
                    gradient.addColorStop(0, "#82baff")
                    gradient.addColorStop(1, String(trace.tint(r.id)))
                    ctx.beginPath()
                    ctx.moveTo(a,y)
                    ctx.bezierCurveTo(mid,y,mid,end,b,end)
                    ctx.strokeStyle = gradient
                    ctx.globalAlpha = picked ? 0.12 : 0.04
                    ctx.lineWidth = picked ? 12 : 4
                    ctx.stroke()
                    ctx.globalAlpha = lit ? 1 : picked ? (trace.hoveredId ? 0.35 : 0.9) : 0.2
                    ctx.lineWidth = picked ? 2.5 : 1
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
            x: 20; width: trace.leftX - 14; height: 34
            y: trace.position(index, trace.decisions.length) - height / 2
            hoverEnabled: true
            onHoveredChanged: trace.hoveredId = hovered ? modelData.id : ""
            Accessible.name: modelData.id + " · " + (modelData.decoded ?? qsTr("Unassigned"))
            onClicked: {
                const choice = modelData.choices.find(c => c.value === modelData.decoded) ?? modelData.choices[0]
                trace.inspectColumn(choice.index)
            }
            Text {
                anchors.verticalCenter: parent.verticalCenter
                width: parent.width - 22
                text: node.modelData.id
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: node.hovered || node.visualFocus ? Theme.blue : Theme.text
                font.pixelSize: 16; font.weight: Font.DemiBold
            }
            Rectangle { anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter; width: 12; height: 12; rotation: 45; color: Theme.blue }
        }
    }
    Repeater {
        model: trace.resources
        Item {
            id: resource
            required property var modelData
            required property int index
            readonly property var checkedLoad: trace.loadFor(modelData.id)

            readonly property real amount: checkedLoad?.load ?? modelData.initial
            readonly property color ink: trace.tint(modelData.id)
            x: trace.rightX; width: 236; height: 44
            y: trace.position(index, trace.resources.length) - 22
            HoverHandler { onHoveredChanged: trace.hoveredId = hovered ? resource.modelData.id : "" }
            Rectangle { x: -5; y: 17; width: 10; height: 10; radius: 5; color: resource.ink }
            Text { x: 18; width: 102; elide: Text.ElideRight; textFormat: Text.PlainText; text: resource.modelData.id; color: Theme.text; font.weight: Font.DemiBold; font.pixelSize: 16 }
            Text { anchors.right: parent.right; text: resource.amount + " / " + resource.modelData.capacity; color: resource.ink; font.family: "JetBrains Mono"; font.pixelSize: 14 }
            Rectangle {
                x: 18; y: 29; height: 5; width: 218; color: Theme.separator
                Rectangle {
                    height: parent.height; color: resource.ink
                    width: parent.width * Math.min(1, resource.amount / Math.max(1, resource.modelData.capacity))
                    Behavior on width { NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }
                }
                Repeater { model: 19; Rectangle { required property int index; x: (index + 1) * 10.9; width: 2; height: 5; color: "#192224" } }
            }
        }
    }
}
