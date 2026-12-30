pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Effects
import QtQuick.Layouts
import ai.solverforge.studio

// Route geometry always comes from the engine, independent of the basemap.
ColumnLayout {
    id: map
    signal manageMaps()
    required property var routes
    required property bool canRank
    signal rank(string item)
    property string routeId: ""
    readonly property int focusRoute: routeId ? vehicles.findIndex(v => v.id === routeId) : -1
    function selectRoute(index: int) {
        stopId = ""
        routeId = vehicles[index]?.id ?? ""
        needsFit = true
        Qt.callLater(refit)
    }
    property int firstMinute: -1
    readonly property var dayItems: {
        const items = new Map()
        if (firstMinute >= 0) {
            for (const lane of routes?.timeline?.model?.lanes ?? []) {
                for (const item of lane.items ?? []) {
                    const overlaps = item.endMinute > firstMinute && item.startMinute < firstMinute + 1440
                    items.set(item.id, overlaps || !!items.get(item.id))
                }
            }
        }
        return items
    }
    function onDay(stop: var): bool { return dayItems.get(stop.id) !== false }
    // Keep overnight shifts intact when they have work on the selected day.
    readonly property var vehicles: (routes?.vehicles ?? []).filter(v => !v.stops.length || v.stops.some(p => onDay(p)))
    readonly property var selected: vehicles[focusRoute] ?? null
    readonly property var unplanned: (routes?.unassigned ?? []).filter(p => onDay(p))
    readonly property var paths: vehicles.map(v => (v.spans ?? []).map(span => decode(span)))
    readonly property var gaps: {
        const result = []
        for (let i = 0; i < vehicles.length; ++i) {
            if (selected && i !== focusRoute) continue
            for (const gap of vehicles[i].gaps ?? [])
                result.push({route: i, gap: gap})
        }
        return result
    }
    function endpoint(p: var): string {
        if (p.kind === "start") return qsTr("Start: %1").arg(p.label)
        if (p.kind === "end") return qsTr("End: %1").arg(p.label)
        return p.label || String(p.id)
    }
    function decode(text: string): var {
        let at = 0
        function delta() {
            let n = 0, shift = 0, c = 0
            do {
                c = text.charCodeAt(at++) - 63
                n |= (c & 31) << shift
                shift += 5
            } while (c >= 32 && at < text.length)
            return (n & 1) ? ~(n >>> 1) : n >>> 1
        }
        const line = []
        let lat = 0, lon = 0
        while (at < text.length) {
            lat += delta()
            lon += delta()
            line.push({lat: lat / 100000, lon: lon / 100000, wx: mx(lon / 100000), wy: my(lat / 100000)})
        }
        return line
    }
    required property AppController app
    readonly property var styles: ["original", "schematic", "hacker", "grid"]
    property int styleIndex: 0
    readonly property string styleProject: app ? (app.projectId || "catalog") : ""
    property int styleGeneration: 0
    property string styleTag: ""
    property string styleError: ""
    property bool initialized: false
    onStyleProjectChanged: if (initialized) loadStyle()
    Component.onCompleted: { initialized = true; loadStyle() }
    function loadStyle() {
        styleIndex = 0
        styleError = ""
        styleTag = ""
        if (!styleProject) return
        styleTag = "map-read:" + styleProject + ":" + (++styleGeneration)
        app.workbench(styleTag, "settings.map_style", JSON.stringify({project: styleProject}))
    }
    function chooseStyle(index: int) {
        if (styleTag || index === styleIndex || !styles[index]) return
        styleError = ""
        if (!styleProject) { styleIndex = index; return }
        styleTag = "map-write:" + styleProject + ":" + (++styleGeneration)
        app.workbench(styleTag, "settings.set_map_style",
                      JSON.stringify({project: styleProject, style: styles[index]}))
    }
    Keys.onPressed: event => {
        if (event.key === Qt.Key_M && event.modifiers === Qt.NoModifier) {
            chooseStyle((styleIndex + 1) % styles.length)
            event.accepted = true
        }
    }
    Connections {
        target: map.app
        function onWorkbenchReply(tag: string, text: string) {
            if (!map.styleTag || tag !== map.styleTag) return
            map.styleTag = ""
            const reply = JSON.parse(text)
            if (!reply.ok) { map.styleError = reply.error; return }
            if (reply.project !== map.styleProject) return
            const index = map.styles.indexOf(reply.style)
            map.styleIndex = index < 0 ? 0 : index
        }
    }
    property bool online: false
    property string stopId: ""
    readonly property int activeStop: stopId ? stops.model.findIndex(p => p.id === stopId) : -1
    function revealStop(key: string) {
        const route = vehicles.find(v => v.stops.some(p => String(p.id) === key))
        routeId = route?.id ?? ""
        const index = stops.model.findIndex(p => String(p.id) === key)
        stopId = ""
        if (index >= 0) locate(index)
    }
    function locate(index: int) {
        const p = stops.model[index]
        if (!p) return
        stopId = p.id
        stops.positionViewAtIndex(index, ListView.Contain)
        cx = mx(p.lon); cy = my(p.lat)
        surface.requestPaint()
    }
    /// The stop under a point of the map, or null.
    function stopAt(x: real, y: real): var {
        let best = 144, route = -1, index = -1
        function test(p, i, j) {
            const dx = map.px(p.lon) - x, dy = map.py(p.lat) - y
            const distance = dx * dx + dy * dy
            if (distance < best) { best = distance; route = i; index = j }
        }
        if (!selected) unplanned.forEach((p, j) => test(p, -1, j))
        if (index < 0) {
            for (let i = 0; i < vehicles.length; ++i) {
                if (!selected || focusRoute === i) vehicles[i].stops.forEach((p, j) => test(p, i, j))
            }
        }
        if (index < 0) return null
        return {route, index, stop: route < 0 ? unplanned[index] : vehicles[route].stops[index]}
    }
    function pick(x: real, y: real) {
        const hit = stopAt(x, y)
        if (!hit) return
        const {route, index} = hit
        if (focusRoute !== route) selectRoute(route)
        stopId = stops.model[index]?.id ?? ""
        stops.positionViewAtIndex(index, ListView.Contain)
        surface.requestPaint()
    }
    /// What a stop offers on the map and in the list under it.
    function stopActions(stop: var, route: int): var {
        const vehicle = vehicles[route]
        return [{text: qsTr("Find a place"), icon: "search", applies: !vehicle && canRank, run: () => rank(String(stop.id))},
                {text: qsTr("Show %1").arg(stop.label), icon: "map-pin", run: () => revealStop(String(stop.id))},
                {text: qsTr("Focus %1").arg(vehicle?.label ?? ""), icon: "maximize-2", applies: !!vehicle && focusRoute !== route, run: () => selectRoute(route)}, "-",
                {text: qsTr("Copy details"), icon: "copy", run: () => Theme.desktop?.copyText(
                    [stop.label, vehicle?.label, stop.late ? qsTr("Late · %1").arg(stop.arrival ?? "") : stop.arrival].filter(Boolean).join("   "))}]
    }
    readonly property bool original: styleIndex === 0
    readonly property bool mono: styleIndex === 2
    readonly property bool synth: styleIndex === 3
    readonly property var streets: routes?.streets ?? null
    property real world: 1024
    property real cx: 0.5
    property real cy: 0.5
    property int outside: 0
    property bool localFit: false
    readonly property real metersPerPixel: 40075016.69 / world / Math.cosh((cy - 0.5) * 2 * Math.PI)
    function mx(lon: real): real { return (lon + 180) / 360 }
    function my(lat: real): real {
        const rad = Math.max(-85.051129, Math.min(85.051129, lat)) * Math.PI / 180
        return 0.5 - Math.log(Math.tan(Math.PI / 4 + rad / 2)) / (2 * Math.PI)
    }
    function px(lon: real): real { return viewport.width / 2 + (mx(lon) - cx) * world }
    function py(lat: real): real { return viewport.height / 2 + (my(lat) - cy) * world }
    function zoomBy(factor: real, x: real, y: real) {
        const next = Math.max(256, Math.min(134217728, world * factor))
        cx += (x - viewport.width / 2) * (1 / world - 1 / next)
        cy += (y - viewport.height / 2) * (1 / world - 1 / next)
        world = next
    }
    function fit(local: bool) {
        if (!routes || viewport.width < 80 || viewport.height < 80) return
        const xs = [], ys = []
        let west = 1, east = 0, north = 1, south = 0
        function include(p) {
            const x = map.mx(p.lon), y = map.my(p.lat)
            west = Math.min(west, x); east = Math.max(east, x)
            north = Math.min(north, y); south = Math.max(south, y)
        }
        function stop(p) { include(p); xs.push(map.mx(p.lon)); ys.push(map.my(p.lat)) }
        for (let i = 0; i < vehicles.length; ++i) {
            if (selected && i !== focusRoute) continue
            const v = vehicles[i]
            include(v.start); include(v.end); v.stops.forEach(stop); paths[i].forEach(span => span.forEach(include))
        }
        if (!selected) unplanned.forEach(stop)
        if (east < west) return
        localFit = false
        if (!selected && xs.length >= 20) {
            xs.sort((a,b) => a-b); ys.sort((a,b) => a-b)
            const k = Math.floor(xs.length * 0.05), j = xs.length - 1 - k
            const dx = Math.max(0.00001, xs[j] - xs[k]), dy = Math.max(0.00001, ys[j] - ys[k])
            localFit = east - west > 3 * dx || south - north > 3 * dy
            if (local && localFit) {
                west = Math.max(west, xs[k] - dx * 0.16); east = Math.min(east, xs[j] + dx * 0.16)
                north = Math.max(north, ys[k] - dy * 0.16); south = Math.min(south, ys[j] + dy * 0.16)
            }
        }
        cx = (east + west) / 2; cy = (south + north) / 2
        world = Math.min(33554432, (viewport.width - 64) / Math.max(1e-8, east - west), (viewport.height - 64) / Math.max(1e-8, south - north))
        surface.requestPaint()
    }
    property bool needsFit: true
    function refit() {
        if (!needsFit || !routes || !visible || viewport.width < 80 || viewport.height < 80) return
        needsFit = false
        fit(true)
    }
    onFirstMinuteChanged: selectRoute(-1)
    onRoutesChanged: {
        if (!routes) {
            online = false
            selectRoute(-1)
        } else Qt.callLater(syncDrawing)
    }
    function syncDrawing() {
        if (!routes) return
        if (routeId && !selected) selectRoute(-1)
        if (activeStop < 0) stopId = ""
        else stops.positionViewAtIndex(activeStop, ListView.Contain)
        refit()
        surface.requestPaint()
    }
    onVisibleChanged: if (visible) Qt.callLater(syncDrawing)
    onWorldChanged: surface.requestPaint()
    onCxChanged: surface.requestPaint()
    onCyChanged: surface.requestPaint()
    onStyleIndexChanged: surface.requestPaint()
    RowLayout {
        Layout.fillWidth: true
        ComboBox {
            Layout.preferredWidth: 250
            Accessible.name: qsTr("Focus route")
            model: [qsTr("All routes")].concat(map.vehicles.map(v => v.label))
            // Qt resets the index when a new snapshot replaces the model.
            currentIndex: model.length ? map.focusRoute + 1 : -1
            onActivated: index => map.selectRoute(index - 1)
        }
        Caption { Layout.fillWidth: true; text: map.selected ? map.selected.stats.join("   ·   ") : qsTr("%1 routes").arg(map.vehicles.length) }
        ComboBox {
            Layout.preferredWidth: 154
            enabled: !map.styleTag
            Accessible.name: qsTr("Map style (M)")
            model: [qsTr("Original"), qsTr("Schematic"), qsTr("Mono"), qsTr("Synthwave")]
            currentIndex: map.styleIndex
            onActivated: index => map.chooseStyle(index)
        }
        StudioButton { text: "−"; Accessible.name: qsTr("Zoom out"); onClicked: map.zoomBy(0.5, viewport.width / 2, viewport.height / 2) }
        StudioButton { text: "+"; Accessible.name: qsTr("Zoom in"); onClicked: map.zoomBy(2, viewport.width / 2, viewport.height / 2) }
        StudioButton { visible: map.localFit; text: qsTr("Cluster"); onClicked: map.fit(true) }
        StudioButton { text: map.selected ? qsTr("Fit route") : qsTr("Fit all"); onClicked: map.fit(false) }
    }
    Caption { visible: !!map.styleError; text: map.styleError; color: Theme.amber }
    RowLayout {
        Caption { visible: tiles.visible && !map.online; Layout.fillWidth: true; wrapMode: Text.Wrap; text: qsTr("Cached tiles only. Loading sends the visible area and zoom to tile.openstreetmap.org.") }
        StudioButton { visible: tiles.visible && !map.online; text: qsTr("Load visible tiles"); onClicked: map.online = true }
        StudioButton { text: qsTr("Maps"); onClicked: map.manageMaps() }
    }
    ListView {
        id: warnings
        Layout.fillWidth: true
        Layout.preferredHeight: Math.min(count, 2) * 32
        visible: count > 0
        clip: true
        model: map.gaps
        ScrollBar.vertical: ScrollBar {}
        delegate: AbstractButton {
            id: warningRow
            required property var modelData
            readonly property var gap: modelData.gap
            width: warnings.width - 14
            height: 32
            text: (gap.reason === "unreachable" ? qsTr("Unreachable") : qsTr("Geometry unavailable"))
                  + "   ·   " + map.vehicles[modelData.route].label + "   ·   " + map.endpoint(gap.from) + " → " + map.endpoint(gap.to)
            contentItem: Caption {
                text: warningRow.text
                color: warningRow.visualFocus || warningRow.hovered ? Theme.text : Theme.coral
                verticalAlignment: Text.AlignVCenter
            }
            ToolTip.visible: hovered || visualFocus
            ToolTip.text: text
            onClicked: {
                map.selectRoute(modelData.route)
            }
        }
    }
    Rectangle {
        id: viewport
        Layout.fillWidth: true
        Layout.fillHeight: true
        clip: true
        color: map.synth || map.mono ? Theme.rail : Theme.canvas
        onWidthChanged: { if (map.needsFit) Qt.callLater(map.refit); surface.requestPaint() }
        onHeightChanged: { if (map.needsFit) Qt.callLater(map.refit); surface.requestPaint() }
        // Clip the effect to the viewport: the cached road image can be
        // many screens wide when zoomed into a single street.
        Item {
            id: basemap
            objectName: "basemap"
            anchors.fill: parent
            readonly property bool styled: map.mono || map.synth
            readonly property bool software: GraphicsInfo.api === GraphicsInfo.Software
            layer.enabled: styled && !software
            layer.effect: MultiEffect {
                saturation: -1
                contrast: 0.35
                brightness: -0.08
            }
            Image {
                id: streetLayer
                objectName: "streetLayer"
                visible: map.styleIndex !== 1
                source: map.streets?.image ?? ""
                x: map.px(map.streets?.west ?? 0)
                y: map.py(map.streets?.north ?? 0)
                width: map.px(map.streets?.east ?? 0) - x
                height: map.py(map.streets?.south ?? 0) - y
                opacity: map.synth ? 0.86 : 1
                cache: false
            }
            StreetTiles {
                id: tiles
                objectName: "streetTiles"
                anchors.fill: parent
                style: map.styles[map.styleIndex] ?? "original"
                app: map.app
                world: map.world
                centerX: map.cx
                centerY: map.cy
                online: map.online
                opacity: basemap.styled ? 0.18 : 1
            }
        }
        // Decorative perspective only. Map data and picking stay in Mercator.
        Item {
            id: perspective
            objectName: "perspectiveGrid"
            anchors.fill: parent
            visible: map.synth
            readonly property real horizon: height * 0.16
            readonly property real depth: height - horizon
            Repeater {
                model: perspective.visible ? 33 : 0
                delegate: Rectangle {
                    required property int index
                    readonly property real dx: (index - 16) * perspective.width / 16
                    x: perspective.width / 2
                    y: perspective.horizon
                    width: 1
                    height: Math.sqrt(dx * dx + perspective.depth * perspective.depth)
                    transformOrigin: Item.TopLeft
                    rotation: -Math.atan2(dx, perspective.depth) * 180 / Math.PI
                    color: Theme.blue
                    opacity: 0.22
                }
            }
            Repeater {
                model: perspective.visible ? 13 : 0
                delegate: Rectangle {
                    required property int index
                    readonly property real distance: index / 13
                    y: perspective.horizon + perspective.depth * distance * distance
                    width: perspective.width
                    height: 1
                    color: Theme.coral
                    opacity: 0.12 + distance * 0.21
                }
            }
        }
        Canvas {
            id: surface
            anchors.fill: parent
            onVisibleChanged: if (visible) requestPaint()
            onPaint: {
                if (!map.routes || width < 60 || height < 60) return
                const ctx = getContext("2d")
                ctx.reset()
                ctx.clearRect(0, 0, width, height)
                // Routes turn back on themselves at dead ends; miter joins
                // would spike there, and the wider casing's spike outruns the
                // route colour as a dark tail.
                ctx.lineJoin = "round"; ctx.lineCap = "round"
                ctx.textAlign = "center"; ctx.textBaseline = "middle"; ctx.font = "600 " + Theme.sizeMeta + "px 'Mona Sans'"
                let missing = 0
                function marker(p, label, ink, small) {
                    const x = map.px(p.lon), y = map.py(p.lat)
                    if (x < 0 || y < 0 || x > width || y > height) { if (label === "!" || Number(label) > 0) ++missing; return }
                    // Each stop wears its route's colour, so the map shows
                    // which vehicle serves it without following the line.
                    const r = small ? 3.5 : 10
                    const half = small ? r : Math.max(r, ctx.measureText(label).width / 2 + 6)
                    ctx.beginPath(); ctx.roundedRect(x - half, y - r, half * 2, r * 2, r, r)
                    ctx.fillStyle = ink; ctx.fill()
                    ctx.strokeStyle = Theme.rail; ctx.lineWidth = small ? 1 : 2; ctx.stroke()
                    if (!small) { ctx.fillStyle = Theme.rail; ctx.fillText(label, x, y) }
                }
                function tone(i) {
                    // Routes take the categorical series derived from the
                    // Theme hues; monochrome steps the mint itself.
                    if (map.mono) return [Qt.darker(Theme.mint, 1.5), Qt.darker(Theme.mint, 1.15), Theme.mint][i % 3]
                    return Theme.seriesColor(i)
                }
                const dense = !map.selected && map.vehicles.length > 8
                for (let i = 0; i < map.vehicles.length; ++i) {
                    if (map.selected && i !== map.focusRoute) continue
                    ctx.beginPath()
                    for (const line of map.paths[i]) {
                        for (let k = 0; k < line.length; ++k) {
                            const p = line[k], x = (p.wx - map.cx) * map.world + width / 2, y = (p.wy - map.cy) * map.world + height / 2
                            if (k === 0) ctx.moveTo(x, y)
                            else ctx.lineTo(x, y)
                        }
                    }
                    if (!dense) { ctx.strokeStyle = Theme.rail; ctx.lineWidth = 5; ctx.stroke() }
                    ctx.globalAlpha = dense ? 0.67 : 1
                    ctx.strokeStyle = tone(i); ctx.lineWidth = dense ? 1.6 : 3; ctx.stroke()
                    ctx.globalAlpha = 1
                }
                function accessPoint(p, road) {
                    if (!road) return
                    const x = map.px(road.lon), y = map.py(road.lat)
                    if (Math.hypot(map.px(p.lon) - x, map.py(p.lat) - y) < 10) return
                    ctx.beginPath(); ctx.arc(x, y, 3, 0, Math.PI * 2)
                    ctx.fillStyle = Theme.amber; ctx.fill()
                }
                for (let i = 0; i < map.vehicles.length; ++i) {
                    if (map.selected && i !== map.focusRoute) continue
                    const v = map.vehicles[i]
                    if (map.selected && v.access) {
                        accessPoint(v.start, v.access[0])
                        v.stops.forEach((p, n) => accessPoint(p, v.access[n + 1]))
                        accessPoint(v.end, v.access[v.stops.length + 1])
                    }
                    const loop = v.start.lat === v.end.lat && v.start.lon === v.end.lon
                    marker(v.start, loop ? "S/E" : "S", tone(i), dense)
                    if (!loop) marker(v.end, "E", tone(i), dense)
                    v.stops.forEach((p, n) => marker(p, String(n + 1), tone(i), dense))
                    // A late stop keeps its route colour inside an amber ring.
                    for (const p of v.stops) {
                        if (!p.late) continue
                        const x = map.px(p.lon), y = map.py(p.lat)
                        if (x < 0 || y < 0 || x > width || y > height) continue
                        ctx.beginPath(); ctx.arc(x, y, dense ? 6 : 13, 0, Math.PI * 2)
                        ctx.strokeStyle = Theme.amber; ctx.lineWidth = 2; ctx.stroke()
                    }
                }
                if (!map.selected) map.unplanned.forEach(p => marker(p, "!", Theme.coral, false))
                for (const issue of map.gaps) {
                    for (const p of [issue.gap.from, issue.gap.to]) {
                        ctx.beginPath(); ctx.arc(map.px(p.lon), map.py(p.lat), dense ? 7 : 13, 0, Math.PI * 2)
                        ctx.strokeStyle = Theme.coral; ctx.lineWidth = 2; ctx.stroke()
                    }
                }
                const chosen = stops.model[map.activeStop]
                if (chosen) {
                    ctx.beginPath(); ctx.arc(map.px(chosen.lon), map.py(chosen.lat), 15, 0, Math.PI * 2)
                    ctx.strokeStyle = map.mono ? Theme.mint : map.synth ? Theme.coral : Theme.amber; ctx.lineWidth = 3; ctx.stroke()
                }
                map.outside = missing
            }
        }
        MouseArea {
            anchors.fill: parent
            cursorShape: pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor
            property point origin
            property point down
            onPressed: mouse => { down = Qt.point(mouse.x, mouse.y); origin = down }
            onClicked: mouse => {
                if (Math.abs(down.x - mouse.x) + Math.abs(down.y - mouse.y) < 4) map.pick(mouse.x, mouse.y)
            }
            onPositionChanged: mouse => {
                if (!pressed) return
                map.cx -= (mouse.x - origin.x) / map.world
                map.cy = Math.max(0, Math.min(1, map.cy - (mouse.y - origin.y) / map.world))
                origin = Qt.point(mouse.x, mouse.y)
            }
            onWheel: wheel => {
                wheel.accepted = !!(wheel.modifiers & Qt.ControlModifier)
                if (wheel.accepted) map.zoomBy(Math.pow(2, wheel.angleDelta.y / 480), wheel.x, wheel.y)
            }
            onDoubleClicked: mouse => map.zoomBy(2, mouse.x, mouse.y)
        }
        // The map stays where it is: a menu never moves what it is about.
        ContextArea {
            marks: false
            actions: at => {
                const hit = at.x < 0 ? null : map.stopAt(at.x, at.y)
                return hit ? map.stopActions(hit.stop, hit.route) : []
            }
        }
    }
    RowLayout {
        Layout.fillWidth: true
        Meta { text: qsTr("© OpenStreetMap contributors · ODbL") }
        Meta { text: tiles.visible && tiles.missing ? qsTr("Some tiles unavailable") : streetLayer.visible && streetLayer.status !== Image.Ready && !map.original ? qsTr("Street layer unavailable") : ""; color: Theme.amber }
        Meta { visible: basemap.styled && basemap.software; text: qsTr("Software map · effects limited"); color: Theme.amber }
        Item { Layout.fillWidth: true }
        Meta { visible: map.outside > 0; text: qsTr("%1 stops outside view").arg(map.outside); color: Theme.amber }
        Meta { text: qsTr("%1 unplanned").arg(map.unplanned.length); color: Theme.amber }
        Meta { text: qsTr("%1 m/px").arg(map.metersPerPixel.toFixed(1)) }
    }
    ListView {
        id: stops
        Layout.fillWidth: true
        Layout.preferredHeight: Math.min(154, count * 38)
        clip: true
        model: map.selected ? map.selected.stops : map.unplanned
        ScrollBar.vertical: ScrollBar {}
        delegate: RowLayout {
            id: row
            required property var modelData
            required property int index
            width: stops.width - 12; height: 38
            Meta { text: map.selected ? String(row.index + 1) : qsTr("Open") }
            AbstractButton {
                id: locateStop
                Layout.fillWidth: true
                Layout.fillHeight: true
                text: row.modelData.label
                Accessible.name: qsTr("Locate %1 on map").arg(text)
                contentItem: Caption {
                    text: locateStop.text
                    verticalAlignment: Text.AlignVCenter
                    color: map.activeStop === row.index ? Theme.amber : locateStop.visualFocus || locateStop.hovered ? Theme.mint : Theme.text
                }
                onClicked: map.locate(row.index)
                Keys.forwardTo: [stopMenu]
                ContextArea { id: stopMenu; actions: () => map.stopActions(row.modelData, map.focusRoute) }
            }
            Meta {
                readonly property var road: map.selected?.access?.[row.index + 1]
                visible: !!road
                text: road ? qsTr("%1 m to road").arg(Math.round(road.meters)) : ""
                color: Theme.amber
            }
            Meta {
                text: row.modelData.late ? qsTr("Late · %1").arg(row.modelData.arrival ?? "") : (row.modelData.arrival ?? "")
                color: row.modelData.late ? Theme.amber : Theme.faint
            }
            StudioButton { visible: !map.selected && map.canRank; text: qsTr("Find a place"); onClicked: map.rank(String(row.modelData.id)) }
        }
    }
}
