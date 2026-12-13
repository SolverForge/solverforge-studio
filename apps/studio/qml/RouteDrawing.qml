pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// Draw only road geometry supplied by the engine. No tile requests.
ColumnLayout {
    id: map
    required property var routes
    signal rank(string item)
    property int focusRoute: -1
    readonly property var vehicles: routes?.vehicles ?? []
    readonly property var selected: vehicles[focusRoute] ?? null
    readonly property var unplanned: routes?.unassigned ?? []
    readonly property var paths: vehicles.map(v => decode(v.path ?? ""))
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
            line.push({lat: lat / 100000, lon: lon / 100000})
        }
        return line
    }
    onRoutesChanged: { focusRoute = -1; surface.requestPaint() }
    onFocusRouteChanged: surface.requestPaint()
    RowLayout {
        Layout.fillWidth: true
        ComboBox {
            Layout.preferredWidth: 280
            Accessible.name: qsTr("Focus route")
            model: [qsTr("All routes")].concat(map.vehicles.map(v => v.label))
            currentIndex: map.focusRoute + 1
            onActivated: index => map.focusRoute = index - 1
        }
        Caption { Layout.fillWidth: true; text: map.selected ? map.selected.stats.join("   ·   ") : qsTr("%1 routes").arg(map.vehicles.length) }
        Meta { text: qsTr("%1 unplanned").arg(map.unplanned.length); color: Theme.amber }
    }
    Canvas {
        id: surface
        Layout.fillWidth: true
        Layout.fillHeight: true
        onWidthChanged: requestPaint()
        onHeightChanged: requestPaint()
        onVisibleChanged: if (visible) requestPaint()
        onPaint: {
            if (!map.routes || width < 60 || height < 60) return
            const ctx = getContext("2d")
            ctx.reset()
            ctx.fillStyle = Theme.canvas
            ctx.fillRect(0, 0, width, height)
            let north = -90, south = 90, west = 180, east = -180
            function include(p) {
                north = Math.max(north, p.lat); south = Math.min(south, p.lat)
                west = Math.min(west, p.lon); east = Math.max(east, p.lon)
            }
            for (let i = 0; i < map.vehicles.length; ++i) {
                if (map.focusRoute >= 0 && i !== map.focusRoute) continue
                const v = map.vehicles[i]
                include(v.start); include(v.end); v.stops.forEach(include)
                map.paths[i].forEach(include)
            }
            if (!map.selected) map.unplanned.forEach(include)
            const cos = Math.cos((north + south) * Math.PI / 360)
            const scale = Math.min((width - 56) / Math.max(0.0001, (east - west) * cos), (height - 56) / Math.max(0.0001, north - south))
            const px = p => width / 2 + (p.lon - (east + west) / 2) * scale * cos
            const py = p => height / 2 - (p.lat - (north + south) / 2) * scale
            ctx.textAlign = "center"
            ctx.textBaseline = "middle"
            ctx.font = "bold 11px sans-serif"
            function marker(p, label, ink) {
                ctx.beginPath(); ctx.arc(px(p), py(p), 10, 0, Math.PI * 2)
                ctx.fillStyle = Theme.surface; ctx.fill()
                ctx.strokeStyle = ink; ctx.lineWidth = 2; ctx.stroke()
                ctx.fillStyle = Theme.text; ctx.fillText(label, px(p), py(p))
            }
            for (let i = 0; i < map.vehicles.length; ++i) {
                if (map.focusRoute >= 0 && i !== map.focusRoute) continue
                const v = map.vehicles[i], line = map.paths[i]
                ctx.beginPath(); ctx.strokeStyle = v.color; ctx.lineWidth = 2.5
                for (let k = 0; k < line.length; ++k) {
                    const point = line[k]
                    if (k === 0) ctx.moveTo(px(point), py(point))
                    else ctx.lineTo(px(point), py(point))
                }
                ctx.stroke()
                marker(v.start, "S", v.color)
                v.stops.forEach((p, n) => marker(p, String(n + 1), v.color))
            }
            if (!map.selected) map.unplanned.forEach(p => marker(p, "!", Theme.coral))
        }
    }
    Meta { text: qsTr("Roads © OpenStreetMap contributors") }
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
            Caption { Layout.fillWidth: true; text: row.modelData.label }
            Meta { text: row.modelData.arrival ?? "" }
            StudioButton { visible: !map.selected; text: qsTr("Find a place"); onClicked: map.rank(String(row.modelData.id)) }
        }
    }
}
