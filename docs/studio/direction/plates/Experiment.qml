import QtQuick

// Plate 2 · Experiments, composing a comparison. The form is the matrix it
// will run; the budget is an instrument. Sample values are illustrative.
Window {
    width: 1920; height: 1048; visible: true; color: "black"
    title: "Direction · Experiment"

    // The one functional colour Studio lacks: "held out". Derived, not picked:
    // the Theme hues sit at OKLCH 23 (coral), 72 (amber), 172 (mint) and 262
    // (blue) — two near-complementary pairs. The widest gap, 262→23, takes
    // 318 at the palette's own lightness and chroma: oklch(0.78 0.12 318).
    readonly property color heldOut: "#D79FE9"

    component Heading: Label { font.pixelSize: Kit.sizeTitle; font.weight: Font.DemiBold }
    component Meta: Label { font.pixelSize: Kit.sizeMeta; color: Kit.faint }
    component Num: Label { font.family: Kit.mono }

    component Check: Rectangle {
        property bool on: true
        property color tone: Kit.mint
        width: 16; height: 16; radius: 3
        color: on ? tone : "transparent"; border.color: on ? tone : Kit.faint; border.width: 1
        Label { anchors.centerIn: parent; text: "✓"; visible: parent.on; color: Kit.mintInk; font.pixelSize: Kit.sizeMeta; font.weight: Font.Bold }
    }
    // A number you set: the value in mono between two quiet steps.
    component Stepper: Rectangle {
        id: st
        property string value
        property string unit
        property bool focused: false
        width: 168; height: 34; radius: 5; color: Kit.rail
        border.color: focused ? Kit.mint : Kit.separator; border.width: 1
        Label { x: 12; anchors.verticalCenter: parent.verticalCenter; text: "−"; color: Kit.muted; font.pixelSize: Kit.sizeTitle }
        Row {
            anchors.centerIn: parent; spacing: 6
            Num { id: val; text: st.value; font.pixelSize: Kit.sizeUi }
            Meta { anchors.baseline: val.baseline; text: st.unit }
        }
        Label { anchors.right: parent.right; anchors.rightMargin: 12; anchors.verticalCenter: parent.verticalCenter; text: "+"; color: Kit.muted; font.pixelSize: Kit.sizeTitle }
    }
    component Setting: Item {
        id: setting
        property string name
        property alias control: slot.data
        width: 384; height: 52
        Label { anchors.verticalCenter: slot.verticalCenter; text: setting.name; color: Kit.text }
        Item { id: slot; anchors.right: parent.right; y: 0; width: 168; height: 34 }
    }

    Shell {
        section: "Experiments"; place: "New comparison"
        project: "rostering"; projectDigest: "9b41e07a2c"
        headerRight: [
            Row {
                spacing: 8
                Rectangle {
                    width: 86; height: 32; radius: 5; color: "transparent"; border.color: Kit.separator; border.width: 1
                    Label { anchors.centerIn: parent; text: "Discard"; font.weight: Font.Medium }
                }
            }
        ]

        Item {
            x: 32; y: 28; width: 1167; height: 900

            Label { text: "New comparison"; font.pixelSize: Kit.sizeHero; font.weight: Font.DemiBold }

            // Versions ------------------------------------------------------
            Heading { y: 64; text: "Versions" }
                        Column {
                y: 100; width: parent.width
                Repeater {
                    model: [
                        { name: "Employee scheduling", build: "4f2a19c0e1", profile: "Standard", tag: "parent" },
                        { name: "Removal move v2", build: "9c03be7d55", profile: "Standard", tag: "variant" }
                    ]
                    Item {
                        id: ver
                        required property var modelData
                        required property int index
                        width: parent.width; height: 48
                        Rectangle { width: parent.width; height: 1; color: Kit.separator }
                        Label { x: 0; anchors.verticalCenter: parent.verticalCenter; text: ver.index === 0 ? "A" : "B"; font.family: Kit.mono; color: Kit.faint }
                        Label { x: 28; anchors.verticalCenter: parent.verticalCenter; text: ver.modelData.name; font.weight: Font.Medium }
                        Meta { x: 220; anchors.verticalCenter: parent.verticalCenter; text: ver.modelData.tag }
                        Row {
                            x: 330; anchors.verticalCenter: parent.verticalCenter; spacing: 8
                            Sigil { digest: ver.modelData.build; ink: Kit.muted; anchors.verticalCenter: parent.verticalCenter }
                            Num { text: "build " + ver.modelData.build.slice(0, 8); font.pixelSize: Kit.sizeMeta; color: Kit.muted }
                        }
                        Rectangle {
                            anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
                            width: 200; height: 32; radius: 5; color: Kit.rail; border.color: Kit.separator; border.width: 1
                            Label { x: 12; anchors.verticalCenter: parent.verticalCenter; text: ver.modelData.profile }
                            Label { anchors.right: parent.right; anchors.rightMargin: 12; anchors.verticalCenter: parent.verticalCenter; text: "⌄"; color: Kit.muted }
                        }
                    }
                }
            }

            // Matrix ------------------------------------------------------------
            Heading { y: 226; text: "Runs" }
            Num { x: 58; y: 230; text: "20"; font.pixelSize: Kit.sizeUi; color: Kit.muted }
            Item {
                id: matrix
                y: 264; width: parent.width; height: 300
                readonly property var datasets: [
                    { name: "A month of shifts", size: "50 employees · 536 shifts", held: false },
                    { name: "February roster", size: "48 employees · 502 shifts", held: false },
                    { name: "March roster", size: "52 employees · 560 shifts", held: true }
                ]
                readonly property int labelWidth: 220
                readonly property real cellWidth: (width - labelWidth) / 3
                Repeater {
                    model: matrix.datasets
                    Item {
                        id: column
                        required property var modelData
                        required property int index
                        x: matrix.labelWidth + index * matrix.cellWidth; width: matrix.cellWidth; height: matrix.height
                        Row {
                            x: 16; y: 4; spacing: 8
                            Check { on: !column.modelData.held; tone: Kit.mint; border.color: column.modelData.held ? heldOut : Kit.faint; anchors.verticalCenter: parent.verticalCenter }
                            Label { text: column.modelData.name; font.weight: Font.Medium; color: column.modelData.held ? heldOut : Kit.text }
                        }
                        Meta { x: 40; y: 28; text: column.modelData.size }
                        Repeater {
                            model: column.modelData.held ? 1 : 2
                            Rectangle {
                                id: cell
                                required property int index
                                x: 8; y: 60 + index * 100; width: column.width - 16; height: column.modelData.held ? 188 : 88
                                color: column.modelData.held ? "transparent" : Kit.surface
                                border.color: column.modelData.held ? heldOut : Kit.separator; border.width: 1
                                Row {
                                    visible: !column.modelData.held
                                    x: 16; y: 18; spacing: 6
                                    Repeater { model: 5; Rectangle { width: 14; height: 14; color: Kit.mint } }
                                }
                                Num { visible: !column.modelData.held; x: 16; y: 52; text: "5 × 30 s"; font.pixelSize: Kit.sizeMeta; color: Kit.muted }
                                Meta { visible: !column.modelData.held; anchors.right: parent.right; anchors.rightMargin: 16; y: 53; text: "seeds 1–5" }
                                Label {
                                    visible: column.modelData.held
                                    x: 16; y: 18; text: "Held out"; color: heldOut; font.weight: Font.DemiBold
                                }
                                Meta {
                                    visible: column.modelData.held
                                    x: 16; y: 46; width: parent.width - 32; wrapMode: Text.Wrap
                                    text: "Final run only · 0 runs"
                                }
                            }
                        }
                    }
                }
                Repeater {
                    model: ["A · Employee scheduling", "B · Removal move v2"]
                    Item {
                        required property int index
                        required property string modelData
                        y: 60 + index * 100; width: matrix.labelWidth; height: 88
                        Label { anchors.verticalCenter: parent.verticalCenter; text: modelData; color: Kit.muted }
                    }
                }
            }

        }

        // Inspector: the budget ---------------------------------------------
        Item {
            x: parent.width - 440; width: 440; height: parent.height
            Rectangle { anchors.fill: parent; color: Kit.surface }
            Rectangle { width: 1; height: parent.height; color: Kit.separator }
            Heading { x: 28; y: 28; text: "Budget" }

            Column {
                x: 28; y: 72
                Setting { name: "Time per run"; control: Stepper { value: "30"; unit: "s" } }
                Setting { name: "Repeats"; control: Stepper { value: "5"; unit: ""; focused: true } }
                Setting { name: "Parallel runs"; control: Stepper { value: "4"; unit: "of 4" } }
                Setting { name: "Memory per run"; control: Stepper { value: "2048"; unit: "MiB" } }
                Setting { name: "Wall deadline"; control: Stepper { value: "300"; unit: "s" } }
            }

            // The instrument: what the matrix costs against what is allowed.
            Rectangle { x: 28; y: 352; width: 384; height: 1; color: Kit.separator }
            Heading { x: 28; y: 372; text: "Cost" }
            Item {
                x: 28; y: 412; width: 384; height: 150
                Repeater {
                    model: [
                        { k: "CPU", used: 600, cap: 1200, unit: "s", text: "20 runs × 30 s" },
                        { k: "Wall", used: 150, cap: 300, unit: "s", text: "5 waves on 4 cores" }
                    ]
                    Item {
                        id: meter
                        required property var modelData
                        required property int index
                        y: index * 68; width: 384; height: 60
                        Label { text: meter.modelData.k; color: Kit.muted }
                        Num { anchors.right: parent.right; text: meter.modelData.used + " / " + meter.modelData.cap + " " + meter.modelData.unit; font.pixelSize: Kit.sizeUi }
                        // Segmented: one segment per run (or wave), so cost stays countable.
                        Row {
                            y: 26; spacing: 2
                            Repeater {
                                model: meter.index === 0 ? 40 : 10
                                Rectangle {
                                    required property int index
                                    readonly property int total: meter.index === 0 ? 40 : 10
                                    width: (384 - (total - 1) * 2) / total; height: 8
                                    color: index < total * meter.modelData.used / meter.modelData.cap ? Kit.mint : Kit.separator
                                }
                            }
                        }
                        Meta { y: 42; text: meter.modelData.text }
                    }
                }
            }
            
            Rectangle {
                x: 28; anchors.bottom: parent.bottom; anchors.bottomMargin: 28; width: 384; height: 38; radius: 5; color: Kit.mint
                Label { anchors.centerIn: parent; text: "Queue 20 runs"; color: Kit.mintInk; font.weight: Font.DemiBold }
            }
        }
    }
}
