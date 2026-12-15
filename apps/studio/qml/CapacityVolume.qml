pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// Each bin carries id, load, capacity and ordered {id, quantity} contributions.
// Anonymous units precede the contributions. Slot order has no physical meaning.
ColumnLayout {
    id: scene
    required property var bins
    required property string unit
    property string lengthUnit: ""
    readonly property bool physical: lengthUnit.length > 0
    readonly property var selectedBox: bins.find(b => b.geometry?.boxes.some(item => item.id === selection))?.geometry.boxes.find(item => item.id === selection)
    property string selection: ""
    signal picked(string bin, string entity)
    property real yaw: 0.53
    property real pitch: 0.44
    property real zoom: 1
    property point pan: Qt.point(0, 0)
    property bool exploded: false
    property bool isolated: false
    property bool tabular: false
    property real section: 1
    readonly property bool hasSelection: bins.some(b => b.items.some(i => i.id === selection))
    readonly property bool overflow: bins.some(b => b.load > b.capacity)
    onHasSelectionChanged: if (!hasSelection) isolated = false
    function fit() {
        yaw = 0.53; pitch = 0.44; zoom = 1; pan = Qt.point(0, 0)
        section = 1; isolated = false; exploded = false
    }
    onBinsChanged: fit()
    spacing: 0
    RowLayout {
        Layout.fillWidth: true
        Caption {
            Layout.fillWidth: true
            elide: Text.ElideRight
            textFormat: Text.PlainText
            text: {
                if (!scene.physical) return qsTr("Schematic · %1").arg(scene.unit)
                const item = scene.selectedBox
                const mode = scene.exploded ? qsTr("Exploded") : qsTr("Fixed placements")
                return mode + " · " + scene.lengthUnit + (item ? "    " + item.extent.join(" × ") + "   @ (" + item.origin.join(", ") + ")   " + item.orientation : "")
            }
        }
        Caption { visible: scene.width > 860; text: scene.hasSelection ? scene.selection : scene.tabular ? qsTr("Select a row to inspect its assignment") : qsTr("Drag to orbit · Right-drag to pan · Scroll to zoom"); textFormat: Text.PlainText; color: scene.hasSelection ? Theme.mint : Theme.muted; Layout.maximumWidth: scene.width * 0.4; elide: Text.ElideRight }
        StudioButton { visible: !scene.tabular; kind: "quiet"; text: qsTr("Fit"); onClicked: scene.fit() }
        StudioButton { visible: !scene.tabular; kind: "quiet"; text: scene.exploded ? qsTr("Assemble") : qsTr("Explode"); onClicked: scene.exploded = !scene.exploded }
        StudioButton { visible: !scene.tabular; kind: "quiet"; enabled: scene.hasSelection; text: scene.isolated ? qsTr("Show all") : qsTr("Isolate"); onClicked: scene.isolated = !scene.isolated }
        Caption { visible: !scene.tabular; text: qsTr("Section") }
        Slider { visible: !scene.tabular; Layout.preferredWidth: 105; from: 0.01; to: 1; value: scene.section; onMoved: scene.section = value; Accessible.name: qsTr("Section height") }
        StudioButton { kind: "quiet"; text: scene.tabular ? qsTr("Back to 3D") : qsTr("Table"); onClicked: scene.tabular = !scene.tabular }
    }
    Loader {
        Layout.fillWidth: true
        Layout.fillHeight: true
        active: scene.tabular
        visible: active
        sourceComponent: LoadTable {
            bins: scene.bins
            selection: scene.selection
            unit: scene.unit
            lengthUnit: scene.lengthUnit
            onPicked: (bin,entity) => {
                scene.fit()
                scene.picked(bin,entity)
            }
        }
    }
    ListView {
        id: strip
        visible: !scene.tabular
        onVisibleChanged: if (visible) {
            const i = scene.bins.findIndex(b => b.items.some(item => item.id === scene.selection))
            if (i >= 0) positionViewAtIndex(i, ListView.Contain)
        }
        Layout.fillWidth: true
        Layout.fillHeight: true
        clip: true
        orientation: ListView.Horizontal
        interactive: false
        ScrollBar.horizontal: ScrollBar { policy: strip.contentWidth > strip.width ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff }
        model: scene.bins
        delegate: Item {
            id: bin
            required property var modelData
            width: strip.width / Math.max(1, Math.min(strip.count, Math.floor(strip.width / 360)))
            height: strip.height - (strip.contentWidth > strip.width ? 14 : 0)
            readonly property bool over: modelData.load > modelData.capacity
            readonly property var geometry: modelData.geometry
            readonly property int slots: geometry ? 0 : Math.min(1001, Math.max(modelData.load, modelData.capacity))
            readonly property int nx: Math.max(1, Math.round(Math.cbrt(Math.min(1000, modelData.capacity) * 10)))
            readonly property int ny: Math.max(1, Math.round(nx/2))
            readonly property int plane: nx * ny
            readonly property int shellHeight: Math.ceil(Math.min(1000, modelData.capacity) / plane)
            readonly property int layers: Math.max(1, shellHeight + Math.max(scene.overflow ? 1 : 0, Math.ceil((slots-modelData.capacity)/plane)))
            readonly property var owners: {
                if (geometry || slots > 1000) return []
                const ids = []
                let end = modelData.load
                for (let j = modelData.items.length - 1; j >= 0; --j) {
                    const item = modelData.items[j]
                    for (let k = 0; k < item.quantity && end > 0; ++k) ids[--end] = item.id
                }
                return ids
            }
            Canvas {
                id: surface
                anchors.fill: parent
                anchors.bottomMargin: 36
                clip: true
                // Index the painted polygons, preserving draw order inside each tile.
                property var tiles: []
                readonly property int stride: Math.max(1, Math.ceil(width / 64))
                onVisibleChanged: if (visible) requestPaint()
                readonly property var camera: [scene.yaw, scene.pitch, scene.zoom, scene.pan, scene.exploded, scene.section, scene.isolated, scene.selection, bin.owners, bin.modelData, bin.layers]
                onCameraChanged: requestPaint()
                onPaint: {
                    const ctx = getContext("2d")
                    ctx.reset()
                    const index = []
                    surface.tiles = index
                    if (bin.slots > 1000 || width < 2 || height < 2) return
                    const c = Math.cos(scene.yaw), s = Math.sin(scene.yaw)
                    const t = Math.sin(scene.pitch), u = Math.cos(scene.pitch)
                    const geo = bin.geometry
                    const [l,w,h] = geo ? geo.size : [bin.nx,bin.ny,bin.layers]
                    const low = [0,0,0], high = [l,w,h]
                    if (geo) for (const item of geo.boxes) {
                        for (let k=0; k<3; ++k) {
                            low[k] = Math.min(low[k],item.origin[k])
                            high[k] = Math.max(high[k],item.origin[k]+item.extent[k])
                        }
                    }
                    const dx = high[0]-low[0], dy = high[1]-low[1], dz = high[2]-low[2]
                    const span = Math.abs(s)*dx + Math.abs(c)*dy
                    const scale = scene.zoom * 0.91 * Math.min(width / (Math.abs(c)*dx + Math.abs(s)*dy), height / (span*t + dz*u))
                    const gap = scene.exploded ? 0.28 : 0.035
                    function project(x,y,z) {
                        x -= low[0]+dx/2; y -= low[1]+dy/2; z -= low[2]+dz/2
                        return [width/2 + scene.pan.x + scale*(c*x-s*y), height/2 + scene.pan.y + scale*((s*x+c*y)*t-u*z)]
                    }
                    function box(x,y,z,a,b,d) {
                        const p = []
                        for (let i=0; i<8; ++i) p.push(project(x+(i&1 ? a : 0),y+(i&2 ? b : 0),z+(i&4 ? d : 0)))
                        return p
                    }
                    function face(p, indices, fill, edge, line, id) {
                        const path = indices.map(i => p[i])
                        ctx.beginPath(); ctx.moveTo(path[0][0],path[0][1])
                        for (let j=1; j<4; ++j) ctx.lineTo(path[j][0],path[j][1])
                        ctx.closePath(); ctx.fillStyle = fill; ctx.fill()
                        ctx.strokeStyle = edge; ctx.lineWidth = line; ctx.stroke()
                        if (id === null) return
                        const hit = {path, id}
                        const xs = path.map(v => v[0]), ys = path.map(v => v[1])
                        const x0 = Math.max(0, Math.floor(Math.min(...xs)/64))
                        const x1 = Math.min(surface.stride-1, Math.floor(Math.max(...xs)/64))
                        const y0 = Math.max(0, Math.floor(Math.min(...ys)/64))
                        const y1 = Math.min(Math.ceil(surface.height/64)-1, Math.floor(Math.max(...ys)/64))
                        for (let y=y0; y<=y1; ++y) for (let x=x0; x<=x1; ++x) {
                            const key = y*surface.stride+x
                            if (!index[key]) index[key] = []
                            index[key].push(hit)
                        }
                    }
                    const shell = box(0,0,0,l,w,geo ? h : bin.shellHeight)
                    const front = c >= 0 ? [2,3,7,6] : [0,1,5,4]
                    const side = s >= 0 ? [1,3,7,5] : [0,2,6,4]
                    const roof = [4,5,7,6]
                    face(shell,[0,1,3,2],Theme.surface,Theme.separator,1,null)
                    const cells = []
                    if (geo) for (const item of geo.boxes) {
                        if (scene.isolated && item.id !== scene.selection) continue
                        const [x,y,z] = item.origin
                        const a = item.extent[0], b = item.extent[1], d = item.extent[2]
                        const cut = scene.section === 1 ? d : Math.min(d,scene.section*h-z)
                        if (cut <= 0) continue
                        const inset = scene.exploded ? 0.14 : 0
                        const p = box(x+a*inset,y+b*inset,z+cut*inset,a*(1-2*inset),b*(1-2*inset),cut*(1-2*inset))
                        cells.push({id:item.id,failed:item.failed,p,depth:(s*(x+a/2)+c*(y+b/2))*u+(z+cut/2)*t})
                    }
                    for (let i=0; i<bin.slots; ++i) {
                        const id = bin.owners[i] ?? ""
                        if (scene.isolated && id !== scene.selection) continue
                        const slot = i < bin.modelData.capacity ? i : bin.shellHeight*bin.plane + i-bin.modelData.capacity
                        const x = slot%l, y = Math.floor(slot/l)%w, z = Math.floor(slot/bin.plane)
                        if (z >= Math.ceil(scene.section*h)) continue
                        cells.push({x,y,z,id,i,depth:(s*x+c*y)*u+z*t})
                    }
                    cells.sort((a,b) => a.depth-b.depth)
                    for (const cell of cells) {
                        const {x,y,z,id,i} = cell
                        const selected = !!id && id === scene.selection
                        const ink = (geo ? cell.failed : i >= bin.modelData.capacity) ? Theme.coral : id ? Theme.mint : Theme.muted
                        const edge = selected ? Theme.text : Theme.canvas
                        const p = geo ? cell.p : box(x+gap/2,y+gap/2,z+gap/2,1-gap,1-gap,1-gap)
                        const alpha = !geo && i >= bin.modelData.load ? 0.06 : 1
                        const paint = (indices,light) => face(p,indices,Qt.rgba(ink.r*light,ink.g*light,ink.b*light,alpha),edge,selected ? 2 : 0.8,id)
                        paint(side,0.44); paint(front,0.69); paint(roof,1)
                    }
                    const glass = Qt.rgba(0.7,0.8,0.9,0.035)
                    for (const f of [front,side,roof]) face(shell,f,glass,Theme.faint,1,null)
                }
                function pick(x: real, y: real) {
                    const faces = tiles[Math.floor(y/64)*stride + Math.floor(x/64)] ?? []
                    for (let i=faces.length-1; i>=0; --i) {
                        const f = faces[i], p = f.path
                        let inside = false
                        for (let j=0,k=3; j<4; k=j++) {
                            const a = p[j], b = p[k]
                            if ((a[1]>y) !== (b[1]>y) && x < (b[0]-a[0])*(y-a[1])/(b[1]-a[1])+a[0]) inside = !inside
                        }
                        if (inside) { scene.picked(bin.modelData.id,f.id); return }
                    }
                }
                MouseArea {
                    anchors.fill: parent
                    acceptedButtons: Qt.LeftButton | Qt.RightButton
                    preventStealing: true
                    cursorShape: pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor
                    property point start
                    property point previous
                    onPressed: m => { start = previous = Qt.point(m.x,m.y) }
                    onPositionChanged: m => {
                        const dx = m.x-previous.x, dy = m.y-previous.y
                        if (m.buttons & Qt.RightButton) scene.pan = Qt.point(scene.pan.x+dx,scene.pan.y+dy)
                        else { scene.yaw += dx/140; scene.pitch = Math.max(0.04,Math.min(1.56,scene.pitch+dy/140)) }
                        previous = Qt.point(m.x,m.y)
                    }
                    onReleased: m => { if (Math.hypot(m.x-start.x,m.y-start.y)<4) surface.pick(m.x,m.y) }
                    onWheel: e => scene.zoom = Math.max(0.4,Math.min(6,scene.zoom*Math.pow(1.001,e.angleDelta.y)))
                }
            }
            Caption { anchors.centerIn: surface; visible: bin.slots > 1000; text: qsTr("Over 1,000 units · totals only") }
            RowLayout {
                anchors.bottom: parent.bottom
                anchors.horizontalCenter: parent.horizontalCenter
                height: 34
                spacing: 12
                StudioButton { text: bin.modelData.id; kind: "quiet"; onClicked: scene.picked(bin.modelData.id,"") }
                Caption { visible: !!bin.geometry; text: bin.geometry ? bin.geometry.size.join(" × ") + " " + scene.lengthUnit : "" }
                Caption { font.family: "JetBrains Mono"; color: bin.over ? Theme.coral : Theme.text; text: bin.modelData.load + " / " + bin.modelData.capacity + (bin.over ? qsTr("  over by %1").arg(bin.modelData.load-bin.modelData.capacity) : "") }
            }
        }
    }
}
