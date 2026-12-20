pragma ComponentBehavior: Bound
import QtQuick
import ai.solverforge.studio

// World coordinates are normalized Web Mercator. Fetch only visible tiles,
// after motion settles, with at most two simultaneous requests.
Item {
    id: tiles
    property string style: "original"
    onStyleChanged: {
        if (!["original", "schematic", "hacker", "grid"].includes(style)) {
            console.warn("Unknown map style:", style)
            style = "original"
        }
    }
    visible: style !== "schematic"
    required property AppController app
    required property real world
    required property real centerX
    required property real centerY
    required property bool online
    property var cells: []
    property var pending: ({})
    property int serial: 0
    property int generation: 0
    property int missing: 0
    property int remaining: 0
    readonly property int zoom: Math.min(19, Math.max(0, Math.round(Math.log(world / 256) / Math.LN2)))
    readonly property real side: world / Math.pow(2, zoom)
    function updateView() {
        cells = []
        missing = 0
        remaining = 0
        if (!visible || !app || width <= 0 || height <= 0) return
        const count = Math.pow(2, zoom)
        const left = centerX * count - width / side / 2
        const top = centerY * count - height / side / 2
        const next = []
        for (let x = Math.max(0, Math.floor(left)); x < Math.min(count, left + width / side); x++) {
            for (let y = Math.max(0, Math.floor(top)); y < Math.min(count, top + height / side); y++)
                next.push({x: x, y: y, z: zoom})
        }
        cells = next
        remaining = next.length
        pump()
    }
    function pump() {
        if (!visible || debounce.running) return
        while (Object.keys(pending).length < 2 && remaining > 0) {
            const index = cells.length - remaining--
            const tile = cells[index]
            const tag = "street:" + (++serial)
            pending[tag] = {generation: generation, index: index}
            app.workbench(tag, "workbench.tile", JSON.stringify({x: tile.x, y: tile.y, z: tile.z, allow_download: online}))
        }
    }
    function invalidate() {
        ++generation
        remaining = 0
        debounce.restart()
    }
    onVisibleChanged: invalidate()
    onOnlineChanged: invalidate()
    onWorldChanged: invalidate()
    onCenterXChanged: invalidate()
    onCenterYChanged: invalidate()
    onWidthChanged: invalidate()
    onHeightChanged: invalidate()
    Timer { id: debounce; interval: 220; onTriggered: tiles.updateView() }
    Connections {
        target: tiles.app
        function onWorkbenchReply(tag: string, text: string) {
            const request = tiles.pending[tag]
            if (!request) return
            delete tiles.pending[tag]
            if (request.generation === tiles.generation) {
                const result = JSON.parse(text)
                const item = grid.itemAt(request.index) as Image
                if (item && result.ok) item.source = result.image
                else tiles.missing++
            }
            tiles.pump()
        }
    }
    Repeater {
        id: grid
        model: tiles.cells
        delegate: Image {
            required property var modelData
            readonly property real span: tiles.world / Math.pow(2, modelData.z)
            x: Math.round(tiles.width / 2 + modelData.x * span - tiles.centerX * tiles.world)
            y: Math.round(tiles.height / 2 + modelData.y * span - tiles.centerY * tiles.world)
            width: Math.ceil(span) + 1
            height: width
            cache: false
        }
    }
}
