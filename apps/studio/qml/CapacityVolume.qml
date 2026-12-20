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
    property var contributors: []
    property var previewMove: null
    onPreviewMoveChanged: Qt.callLater(function() {
        const i = scene.bins.findIndex(b => b.id === scene.previewMove?.destination)
        if (i >= 0) strip.positionViewAtIndex(i, ListView.Contain)
    })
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
                if (!scene.physical) return qsTr("Schematic")
                const item = scene.selectedBox
                const mode = scene.exploded ? qsTr("Exploded") : qsTr("Fixed placements")
                return mode + " · " + scene.lengthUnit + (item ? "    " + item.extent.join(" × ") + "   @ (" + item.origin.join(", ") + ")   " + item.orientation : "")
            }
        }
        Caption { visible: scene.width > 860 && scene.hasSelection; text: scene.selection; textFormat: Text.PlainText; color: Theme.mint; font.family: "JetBrains Mono"; Layout.maximumWidth: scene.width * 0.4; elide: Text.ElideRight }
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
                scene.picked(bin,entity)
                scene.fit()
            }
        }
    }
    ListView {
        id: strip
        objectName: "loadVolume"
        readonly property var choices: {
            const result = []
            scene.bins.forEach((bin, index) => {
                for (const item of bin.items) result.push({index, bin: bin.id, id: item.id})
            })
            return result
        }
        readonly property int selected: choices.findIndex(item => item.id === scene.selection)
        activeFocusOnTab: choices.length > 0
        Accessible.role: Accessible.List
        Accessible.name: qsTr("3D load")
        Accessible.description: selected < 0 ? qsTr("Use Left and Right to select a load item")
            : qsTr("%1 in %2, item %3 of %4").arg(scene.selection).arg(choices[selected].bin).arg(selected + 1).arg(choices.length)
        function step(direction: int) {
            if (!choices.length) return
            const next = selected < 0 ? (direction > 0 ? 0 : choices.length - 1)
                                      : Math.max(0, Math.min(choices.length - 1, selected + direction))
            const item = choices[next]
            positionViewAtIndex(item.index, ListView.Contain)
            scene.picked(item.bin, item.id)
        }
        Keys.onLeftPressed: step(-1)
        Keys.onRightPressed: step(1)
        onSelectedChanged: if (visible && selected >= 0) positionViewAtIndex(choices[selected].index, ListView.Contain)
        Rectangle {
            anchors.fill: parent
            z: 1
            visible: strip.activeFocus
            color: "transparent"
            border.color: Theme.mint
            Caption {
                anchors.horizontalCenter: parent.horizontalCenter
                text: qsTr("Left / Right · %1").arg(scene.hasSelection ? scene.selection : qsTr("Select load item"))
                textFormat: Text.PlainText
                color: Theme.mint
            }
        }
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
            LoadSurface {
                id: surface
                anchors.fill: parent
                anchors.bottomMargin: 36
                clip: true
                colors: ({surface: Theme.surface, separator: Theme.separator, canvas: Theme.canvas,
                          mint: Theme.mint, muted: Theme.muted, coral: Theme.coral, amber: Theme.amber,
                          text: Theme.text, faint: Theme.faint})
                camera: ({yaw: scene.yaw, pitch: scene.pitch, zoom: scene.zoom, pan: scene.pan,
                          exploded: scene.exploded, section: scene.section, isolated: scene.isolated,
                          selection: scene.selection, contributors: scene.contributors,
                          physical: !!bin.geometry, layers: bin.geometry ? bin.geometry.size[2] : bin.layers})
                // The first instance is the shell. Only rebuild the instance list on data changes.
                boxes: {
                    if (bin.slots > 1000) return []
                    const size = bin.geometry?.size ?? [bin.nx, bin.ny, bin.shellHeight]
                    const result = [[0, 0, 0, ...size, "", 0, false]]
                    if (bin.geometry) {
                        for (const item of bin.geometry.boxes)
                            result.push([...item.origin, ...item.extent, item.id, item.failed ? 2 : 1, false])
                    } else {
                        for (let i = 0; i < bin.slots; ++i) {
                            const id = bin.owners[i] ?? ""
                            const over = i >= bin.modelData.capacity
                            const slot = over ? bin.shellHeight * bin.plane + i - bin.modelData.capacity : i
                            result.push([slot % bin.nx, Math.floor(slot / bin.nx) % bin.ny, Math.floor(slot / bin.plane),
                                         1, 1, 1, id, over ? 2 : id ? 1 : 0, i >= bin.modelData.load])
                        }
                    }
                    return result
                }
                onPicked: id => scene.picked(bin.modelData.id, id)
                MouseArea {
                    anchors.fill: parent
                    acceptedButtons: Qt.LeftButton | Qt.RightButton
                    preventStealing: true
                    cursorShape: pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor
                    property point start
                    property point previous
                    onPressed: m => {
                        if (strip.activeFocusOnTab) strip.forceActiveFocus(Qt.MouseFocusReason)
                        start = previous = Qt.point(m.x,m.y)
                    }
                    onPositionChanged: m => {
                        const dx = m.x-previous.x, dy = m.y-previous.y
                        if (m.buttons & Qt.RightButton) scene.pan = Qt.point(scene.pan.x+dx,scene.pan.y+dy)
                        else { scene.yaw += dx/140; scene.pitch = Math.max(0.04,Math.min(1.56,scene.pitch+dy/140)) }
                        previous = Qt.point(m.x,m.y)
                    }
                    onReleased: m => { if (Math.hypot(m.x-start.x,m.y-start.y)<4) surface.pick(m.x,m.y) }
                    onWheel: e => {
                        e.accepted = !!(e.modifiers & Qt.ControlModifier)
                        if (e.accepted) scene.zoom = Math.max(0.4,Math.min(6,scene.zoom*Math.pow(1.001,e.angleDelta.y)))
                    }
                }
            }
            Rectangle {
                anchors.fill: surface
                anchors.margins: 4
                color: "transparent"
                border.color: Theme.mint
                border.width: 2
                visible: bin.modelData.id === scene.previewMove?.destination
                Caption {
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: 8
                    text: qsTr("Preview · %1 → %2").arg(scene.previewMove?.item ?? "").arg(bin.modelData.id)
                    color: Theme.mint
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
