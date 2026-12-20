import QtQuick

// Plate 1 · Check. A record, not a headline: the constraint by its mapped
// name, the reading in mono, three authorities kept apart, the load as an
// instrument and the inequality typeset. Theme colours and sizes only.
Window {
    width: 1920; height: 1048; visible: true; color: "black"
    title: "Direction · Check"

    component Heading: Label { font.pixelSize: Kit.sizeTitle; font.weight: Font.DemiBold }
    component Meta: Label { font.pixelSize: Kit.sizeMeta; color: Kit.faint }
    component Num: Label { font.family: Kit.mono }

    // One authority's answer. Shape and word carry the verdict with the colour.
    component Witness: Item {
        id: w
        property string verdict
        property color tone
        property bool pass: false
        property string who
        property string detail
        width: 372; height: 84
        Rectangle { anchors.fill: parent; color: Kit.surface }
        Rectangle { width: 2; height: parent.height; color: w.tone }
        Rectangle { x: 20; y: 21; width: 10; height: 10; radius: w.pass ? 5 : 0; color: w.pass ? "transparent" : w.tone; border.color: w.tone; border.width: 2 }
        Label { x: 40; y: 17; text: w.verdict; color: w.tone; font.weight: Font.DemiBold }
        Label { x: 20; y: 46; text: w.who; color: Kit.text }
        Num { anchors.right: parent.right; anchors.rightMargin: 18; y: 46; text: w.detail; color: Kit.muted }
    }

    // A bin drawn as its slots: every crate is one tick, the wall is the
    // capacity, and a total past the wall shows as the band it crosses.
    component Comb: Item {
        id: comb
        property string name
        property int base
        property var assigned: []     // [{ id, tone }]
        property int capacity: 100
        readonly property int load: base + assigned.length
        readonly property int slots: Math.max(capacity, load)
        function xOf(i) { return i * 10 + Math.floor(i / 10) * 4 }
        width: 1167; height: 124
        Label { id: nameLabel; text: comb.name; font.pixelSize: Kit.sizeBody; font.weight: Font.DemiBold }
        Num { x: 80; anchors.baseline: nameLabel.baseline; text: comb.load + " / " + comb.capacity; font.pixelSize: Kit.sizeBody; color: comb.load > comb.capacity ? Kit.coral : Kit.text }
        Meta { x: 180; anchors.baseline: nameLabel.baseline; text: comb.load > comb.capacity ? "over by " + (comb.load - comb.capacity) : (comb.capacity - comb.load) + " free"; color: comb.load > comb.capacity ? Kit.coral : Kit.muted }
        Item {
            y: 40; width: parent.width; height: 80
            // The band spans every crate assigned on top of the start load, so
            // the wall cuts through contributors instead of blaming the last.
            Rectangle {
                visible: comb.load > comb.capacity
                x: comb.xOf(comb.base) - 4; y: -5; height: 50
                width: comb.xOf(comb.load) - comb.xOf(comb.base) + 6
                color: "transparent"; border.color: Kit.coral; border.width: 1
            }
            Repeater {
                model: comb.slots
                Rectangle {
                    required property int index
                    readonly property var mark: index >= comb.base ? comb.assigned[index - comb.base] : null
                    readonly property bool free: index >= comb.load
                    x: comb.xOf(index); width: 8; height: 40
                    color: free ? "transparent" : mark ? mark.tone : Kit.separator
                    border.color: Kit.separator; border.width: free ? 1 : 0
                }
            }
            Rectangle { x: comb.xOf(comb.capacity) - 3; y: -26; width: 2; height: 78; color: Kit.text }
            Meta { x: comb.xOf(comb.capacity) - 3 - width - 8; y: -30; text: "capacity " + comb.capacity }
            Repeater {
                model: [0, 50]
                Num { required property int modelData; x: comb.xOf(modelData); y: 48; text: modelData; font.pixelSize: Kit.sizeMeta; color: Kit.faint }
            }
            Repeater {
                model: comb.assigned
                Item {
                    required property int index
                    required property var modelData
                    readonly property real cx: comb.xOf(comb.base + index) + 4
                    Rectangle { x: parent.cx; y: 44; width: 1; height: 10 + index * 18; color: modelData.tone }
                    Rectangle { x: parent.cx; y: 54 + index * 18; width: 26 - index * 10; height: 1; color: modelData.tone }
                    Num { x: parent.cx + 30 - index * 10; y: 46 + index * 18; text: modelData.id; font.pixelSize: Kit.sizeMeta; color: modelData.tone }
                }
            }
        }
    }

    Shell {
        section: "Check"; place: "Capacity check"
        headerRight: [
            Row {
                spacing: 18
                Repeater {
                    model: [["HiGHS", "1.12.0"], ["SolverForge", "0.32.2"], ["Judge", "independent count"]]
                    Row {
                        required property var modelData
                        spacing: 6
                        Meta { text: modelData[0]; color: Kit.muted }
                        Num { text: modelData[1]; font.pixelSize: Kit.sizeMeta; color: Kit.faint }
                    }
                }
            }
        ]

        // The record ------------------------------------------------------
        Item {
            x: 32; y: 28; width: 1167; height: 120
            Row {
                spacing: 8
                Sigil { anchors.verticalCenter: parent.verticalCenter; digest: "cbc7eb6729c47f06"; ink: Kit.muted }
                Num { text: "plan cbc7eb67"; font.pixelSize: Kit.sizeMeta; color: Kit.faint }
                Meta { text: "·  load.lp:7" }
            }
            Label { id: title; y: 26; text: "Van 3 capacity"; font.pixelSize: Kit.sizeHero; font.weight: Font.DemiBold }
            Num { x: title.width + 20; anchors.baseline: title.baseline; text: "101 > 100"; font.pixelSize: Kit.sizeHero; color: Kit.coral }
            Row {
                anchors.right: parent.right; y: 34; spacing: 8
                Rectangle { width: 10; height: 10; color: Kit.coral; anchors.verticalCenter: parent.verticalCenter }
                Label { text: "Over capacity"; color: Kit.coral; font.weight: Font.DemiBold }
            }
        }

        Row {
            x: 32; y: 84; spacing: 25
            Witness { verdict: "Fail"; tone: Kit.coral; who: "Original formulation"; detail: "a3 + b3 = 2 > 1" }
            Witness { verdict: "Fail"; tone: Kit.coral; who: "Business rules"; detail: "99 + 1 + 1 > 100" }
            Witness { verdict: "Pass"; tone: Kit.mint; pass: true; who: "Implementation agreement"; detail: "SolverForge" }
        }

        // The instrument ----------------------------------------------------
        Item {
            x: 32; y: 210; width: 1167; height: 330
            Heading { text: "Load" }
            Meta { x: 60; y: 4; text: "schematic" }
            Rectangle { y: 34; width: parent.width; height: 1; color: Kit.separator }
            Comb { y: 56; name: "Van 2"; base: 98 }
            Comb {
                y: 196; name: "Van 3"; base: 99
                assigned: [{ id: "C-100", tone: Kit.blue }, { id: "C-101", tone: Kit.amber }]
            }
        }

        // The inequality ----------------------------------------------------
        Item {
            x: 32; y: 580; width: 1167; height: 240
            Rectangle { anchors.fill: parent; color: Kit.surface }
            Heading { x: 28; y: 24; text: "Van 3 capacity" }
            Meta { x: 28; y: 52; text: "load.lp:7" }
            Text {
                x: 28; y: 92
                textFormat: Text.RichText
                text: "𝑎<sub>3</sub> + 𝑏<sub>3</sub> ≤ 1"
                color: Kit.text; font.family: Kit.math; font.pixelSize: Kit.sizeHero + 8
            }
            Label {
                x: 28; y: 158; width: 470; wrapMode: Text.Wrap
                text: "start load 99 + assigned crates <= 100"
                color: Kit.muted; font.pixelSize: Kit.sizeBody
            }
            Num { x: 28; y: 214; text: "7   van3: a3 + b3 <= 1"; font.pixelSize: Kit.sizeMeta; color: Kit.faint }

            Rectangle { x: 560; y: 24; width: 1; height: 212; color: Kit.separator }
            Heading { x: 600; y: 24; text: "With this plan" }
                        Row {
                x: 600; y: 96; spacing: 16
                Repeater {
                    model: [["99", Kit.muted, "start"], ["+", Kit.faint, ""], ["1", Kit.blue, "C-100"], ["+", Kit.faint, ""],
                            ["1", Kit.amber, "C-101"], ["=", Kit.faint, ""], ["101", Kit.coral, "load"], [">", Kit.faint, ""], ["100", Kit.text, "capacity"]]
                    Column {
                        required property var modelData
                        spacing: 8
                        Num { anchors.horizontalCenter: parent.horizontalCenter; text: modelData[0]; font.pixelSize: Kit.sizeHero; color: modelData[1] }
                        Num { anchors.horizontalCenter: parent.horizontalCenter; text: modelData[2]; font.pixelSize: Kit.sizeMeta; color: modelData[2].startsWith("C-") ? modelData[1] : Kit.faint }
                    }
                }
            }
        }

        // Inspector ---------------------------------------------------------
        Item {
            x: parent.width - 440; width: 440; height: parent.height
            Rectangle { anchors.fill: parent; color: Kit.surface }
            Rectangle { width: 1; height: parent.height; color: Kit.separator }
            Heading { x: 28; y: 28; text: "Repairs" }

            Column {
                x: 28; y: 68; width: 384
                Repeater {
                    model: [
                        { id: "C-101", tone: Kit.amber, cost: "+6 min", v3: "101 → 100", v2: "98 → 99", locked: false },
                        { id: "C-100", tone: Kit.blue, cost: "+9 min", v3: "101 → 100", v2: "98 → 99", locked: true }
                    ]
                    Item {
                        id: repair
                        required property var modelData
                        width: 384; height: 132
                        Rectangle { width: parent.width; height: 1; color: Kit.separator }
                        Row {
                            y: 20; spacing: 6
                            Label { id: mv; text: "Move"; color: Kit.muted; font.pixelSize: Kit.sizeBody }
                            Num { anchors.baseline: mv.baseline; text: repair.modelData.id; font.pixelSize: Kit.sizeBody; color: repair.modelData.tone }
                            Label { anchors.baseline: mv.baseline; text: "to Van 2"; font.pixelSize: Kit.sizeBody; font.weight: Font.Medium }
                        }
                        Num { anchors.right: parent.right; y: 18; text: repair.modelData.cost; font.pixelSize: Kit.sizeTitle; color: repair.modelData.locked ? Kit.faint : Kit.amber }
                        Grid {
                            y: 54; columns: 2; columnSpacing: 16; rowSpacing: 6
                            Meta { text: "Van 3" } Num { text: repair.modelData.v3; font.pixelSize: Kit.sizeMeta; color: Kit.muted }
                            Meta { text: "Van 2" } Num { text: repair.modelData.v2; font.pixelSize: Kit.sizeMeta; color: Kit.muted }
                        }
                        Row {
                            visible: repair.modelData.locked
                            y: 104; spacing: 6
                            Rectangle { width: 8; height: 8; color: Kit.blue; anchors.verticalCenter: parent.verticalCenter }
                            Meta { text: "Pinned by you"; color: Kit.blue }
                        }
                        Rectangle {
                            anchors.right: parent.right; y: 78; width: 88; height: 32; radius: 5
                            color: repair.modelData.locked ? "transparent" : Kit.raised
                            border.color: Kit.separator; border.width: 1
                            Label { anchors.centerIn: parent; text: repair.modelData.locked ? "Unlock" : "Preview"; font.weight: Font.Medium }
                        }
                    }
                }
            }

            Heading { x: 28; y: 368; text: "Provenance" }
            Column {
                x: 28; y: 408; width: 384; spacing: 14
                Repeater {
                    model: [["Plan", "cbc7eb6729c47f06", true], ["Revision", "3e607f70", true], ["Formulation", "load.lp", false],
                            ["Original", "HiGHS 1.12.0", false], ["Business rules", "independent count", false]]
                    Item {
                        required property var modelData
                        width: 384; height: 18
                        Label { id: k; text: modelData[0]; color: Kit.muted }
                        Row {
                            id: v; anchors.right: parent.right; spacing: 8
                            Sigil { visible: modelData[2]; digest: modelData[1]; ink: Kit.muted; anchors.verticalCenter: parent.verticalCenter }
                            Num { text: modelData[2] ? modelData[1].slice(0, 8) : modelData[1]; font.pixelSize: Kit.sizeUi }
                        }
                        // Leader: a dotted hairline carries the eye to the value.
                        Row {
                            x: k.width + 10; y: 12; spacing: 4; clip: true
                            width: parent.width - k.width - v.width - 20
                            Repeater { model: 60; Rectangle { width: 1; height: 1; color: Kit.separator } }
                        }
                    }
                }
            }

            Rectangle { x: 28; y: 600; width: 384; height: 1; color: Kit.separator }
                        Flow {
                x: 28; y: 620; width: 384; spacing: 6
                Repeater {
                    model: [["vehicle", "Van 3"], ["row", "van3"], ["plan", "cbc7eb67"]]
                    Rectangle {
                        required property var modelData
                        width: tagRow.width + 16; height: 26; radius: 5; color: Kit.raised; border.color: Kit.separator; border.width: 1
                        Row {
                            id: tagRow; anchors.centerIn: parent; spacing: 6
                            Meta { text: modelData[0] }
                            Num { text: modelData[1]; font.pixelSize: Kit.sizeMeta }
                        }
                    }
                }
            }
            Rectangle {
                x: 28; y: 656; width: 384; height: 44; radius: 5; color: Kit.rail; border.color: Kit.separator; border.width: 1
                Label { x: 14; anchors.verticalCenter: parent.verticalCenter; text: "Ask about Van 3 capacity"; color: Kit.faint }
            }
            Rectangle {
                x: 28; anchors.bottom: parent.bottom; anchors.bottomMargin: 28; width: 384; height: 38; radius: 5; color: Kit.mint
                Label { anchors.centerIn: parent; text: "Save regression"; color: Kit.mintInk; font.weight: Font.DemiBold }
            }
        }
    }
}
