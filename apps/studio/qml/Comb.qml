pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import ai.solverforge.studio

// A bin drawn as its slots: one tick per unit, a gap every ten, the capacity
// as a wall. Identified items carry their colour; items named in the
// violation are amber. A total past the wall is a coral band around every
// contributor, so no single item is blamed for the overflow.
Item {
    id: comb

    /// { id, load, capacity, items: [{ id, quantity }] }; anonymous units first.
    required property var bin
    property var contributors: []
    property string selection: ""
    property string unit: ""

    signal picked(string id)

    readonly property int load: bin?.load ?? 0
    readonly property int capacity: bin?.capacity ?? 0
    readonly property bool over: load > capacity
    readonly property int slots: Math.max(load, capacity)
    readonly property bool countable: slots > 0 && slots <= 400
    readonly property var owners: {
        const ids = []
        let end = load
        const items = bin?.items ?? []
        for (let j = items.length - 1; j >= 0; --j)
            for (let k = 0; k < items[j].quantity && end > 0; ++k) ids[--end] = items[j].id
        return ids
    }
    readonly property int base: {
        const first = owners.findIndex(id => !!id)
        return first < 0 ? load : first
    }
    readonly property real pitch: countable ? Math.max(3, Math.min(10, (width - 120) / (slots * 1.04))) : 0
    function xOf(i: int): real { return i * pitch + Math.floor(i / 10) * Math.max(1, pitch * 0.4) }

    implicitHeight: heading.height + 26 + 40 + 12 + Math.max(1, contributors.filter(id => owners.includes(id)).length) * 18
    Accessible.role: Accessible.StaticText
    Accessible.name: qsTr("%1: %2 of %3 %4").arg(bin?.id ?? "").arg(load).arg(capacity).arg(unit)

    RowLayout {
        id: heading
        width: parent.width
        spacing: Theme.space(3)
        Text {
            color: Theme.text
            font.pixelSize: Theme.sizeBody
            font.weight: Font.DemiBold
            text: comb.bin?.id ?? ""
            textFormat: Text.PlainText
        }
        Text {
            color: comb.over ? Theme.coral : Theme.text
            font.family: "JetBrains Mono"
            font.pixelSize: Theme.sizeBody
            text: comb.load + " / " + comb.capacity
        }
        Text {
            color: comb.over ? Theme.coral : Theme.muted
            font.pixelSize: Theme.sizeMeta
            text: comb.over ? qsTr("over by %1").arg(comb.load - comb.capacity)
                            : comb.capacity > comb.load ? qsTr("%1 free").arg(comb.capacity - comb.load) : qsTr("full")
        }
        Item { Layout.fillWidth: true }
    }

    Item {
        id: track
        y: heading.height + 26
        width: parent.width
        height: 40
        visible: comb.countable

        Rectangle {
            visible: comb.over
            x: comb.xOf(comb.base) - 4
            y: -5
            width: comb.xOf(comb.load - 1) + comb.pitch - comb.xOf(comb.base) + 6
            height: track.height + 10
            color: "transparent"
            border.color: Theme.coral
            border.width: 1
        }
        Repeater {
            model: comb.countable ? comb.slots : 0
            Rectangle {
                id: tick
                required property int index
                readonly property string owner: comb.owners[index] ?? ""
                readonly property bool free: index >= comb.load
                x: comb.xOf(index)
                width: Math.max(1, comb.pitch - 2)
                height: track.height
                color: free ? "transparent"
                     : owner && owner === comb.selection ? Theme.mint
                     : owner && comb.contributors.includes(owner) ? Theme.amber
                     : owner ? Theme.blue : Theme.separator
                border.color: Theme.separator
                border.width: free ? 1 : 0
                TapHandler { enabled: !!tick.owner; onTapped: comb.picked(tick.owner) }
            }
        }
        Rectangle {
            x: comb.xOf(comb.capacity) - Math.max(1, comb.pitch * 0.2) - 1
            y: -14
            width: 2
            height: track.height + 28
            color: Theme.text
        }
        Text {
            x: comb.xOf(comb.capacity) - width - 8
            y: -22
            color: Theme.faint
            font.pixelSize: Theme.sizeMeta
            text: qsTr("capacity %1").arg(comb.capacity)
        }
        Repeater {
            model: comb.contributors.filter(id => comb.owners.includes(id))
            Item {
                id: mark
                required property string modelData
                required property int index
                readonly property real cx: comb.xOf(comb.owners.lastIndexOf(modelData)) + comb.pitch / 2
                Rectangle { x: mark.cx; y: track.height + 4; width: 1; height: 8 + mark.index * 18; color: Theme.amber }
                Rectangle { x: mark.cx; y: track.height + 12 + mark.index * 18; width: 12; height: 1; color: Theme.amber }
                Text {
                    x: mark.cx + 16
                    y: track.height + 4 + mark.index * 18
                    color: Theme.amber
                    font.family: "JetBrains Mono"
                    font.pixelSize: Theme.sizeMeta
                    text: mark.modelData
                }
            }
        }
    }

    // Too many units to count: the same reading as one bar against the wall.
    Item {
        y: heading.height + 26
        width: parent.width - 80
        height: 12
        visible: !comb.countable && comb.capacity > 0
        Rectangle { width: parent.width; height: parent.height; color: Theme.separator }
        Rectangle {
            width: parent.width * Math.min(1, comb.load / Math.max(comb.load, comb.capacity))
            height: parent.height
            color: comb.over ? Theme.coral : Theme.blue
        }
        Rectangle {
            x: parent.width * comb.capacity / Math.max(comb.load, comb.capacity) - 1
            y: -8
            width: 2
            height: parent.height + 16
            color: Theme.text
        }
    }
}
