pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// Every profile in one table; below it, everything the selected one sets.
SplitView {
    id: pane
    required property AppController app
    property var records: []
    property alias selected: table.selected
    readonly property var row: table.row
    signal openProfile(var record)
    signal compose(var args)
    signal change(string tag, string op, var args)
    signal exportTo(string title, string op, var args)
    signal remove(var record)
    readonly property var act: {
        const r = row, which = {model: r?.model_id, profile: r?.id}
        return {
            open: {text: qsTr("Open"), icon: "maximize-2", sequence: "Return", applies: !!r, run: () => openProfile(r)},
            begin: {text: qsTr("New run"), icon: "play", applies: !!r, run: () => begin(r)},
            prefer: {text: qsTr("Make default"), icon: "star", applies: !r?.is_default, run: () => change("catalog", "workbench.profile_default", which)},
            save: {text: qsTr("Export…"), icon: "download", run: () => exportTo(qsTr("Export profile"), "workbench.profile_export", which)},
            copy: {text: qsTr("Copy ID"), icon: "copy", sequence: "Ctrl+C", run: () => app.copyText(r.id)},
            remove: {text: qsTr("Delete…"), icon: "trash-2", sequence: "Del", danger: true, applies: !!r && !r.read_only, run: () => remove(r)}
        }
    }

    orientation: Qt.Vertical
    function grab() { table.grab() }
    function begin(record: var) { compose({model: record.model_id, profile: record.id}) }
    function size(of: var): int { return Object.keys(of ?? {}).length }
    function words(value: var): string { return typeof value === "object" ? JSON.stringify(value) : String(value) }

    RecordTable {
        id: table
        SplitView.preferredHeight: Math.min(pane.height * 0.5, table.wanted)
        SplitView.minimumHeight: 28 + 3 * line
        name: qsTr("Profiles")
        columns: [
            {key: "name", title: qsTr("Profile"), width: 200, fill: true},
            {key: "model_name", title: qsTr("Model"), width: 210, quiet: true},
            {key: "seconds", title: qsTr("Limit"), width: 90, end: true, mono: true, sort: r => r.settings?.solve?.seconds ?? 0},
            {key: "idle", title: qsTr("No improvement"), width: 140, end: true, mono: true, above: 820, sort: r => r.settings?.solve?.unimproved_seconds ?? 0},
            {key: "weights", title: qsTr("Weights"), width: 90, end: true, mono: true, sort: r => pane.size(r.settings?.weights)},
            {key: "params", title: qsTr("Parameters"), width: 110, end: true, mono: true, above: 960, sort: r => pane.size(r.settings?.params)},
            {key: "problem", title: qsTr("Problem"), width: 180, quiet: true, above: 1240},
            {key: "runs", title: qsTr("Runs"), width: 70, end: true, mono: true},
            {key: "saved", title: qsTr("Saved"), width: 120, end: true, quiet: true, above: 1060, sort: r => Number(r.time ?? 0)}
        ]
        rows: pane.records.map(r => Object.assign({}, r, {
            seconds: r.settings?.solve?.seconds ? r.settings.solve.seconds + " s" : "—",
            idle: r.settings?.solve?.unimproved_seconds ? r.settings.solve.unimproved_seconds + " s" : "—",
            weights: pane.size(r.settings?.weights) || "—",
            params: pane.size(r.settings?.params) || "—",
            problem: (r.problems ?? []).map(p => p.name + (p.revision !== r.revision ? "  v" + p.revision : "")).join(", "),
            saved: Theme.when(r.time),
            tails: {name: ["v" + r.revision, r.is_default ? qsTr("Default") : ""].filter(Boolean).join("  ")}
        }))
        onActivated: record => pane.openProfile(record)
        actions: [pane.act.open, pane.act.begin, "-", pane.act.prefer, pane.act.save, pane.act.copy, "-", pane.act.remove]
    }
    Rectangle {
        SplitView.fillHeight: true
        SplitView.minimumHeight: 120
        color: Theme.canvas
        ListView {
            anchors.fill: parent
            clip: true
            activeFocusOnTab: true
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar {}
            Accessible.role: Accessible.List
            Accessible.name: qsTr("Settings")
            model: ["solve", "weights", "params"].reduce((all, section) => all.concat(
                Object.keys(pane.row?.settings?.[section] ?? {}).map(key => ({key, value: pane.row.settings[section][key]}))), [])
            delegate: Item {
                id: entry
                required property var modelData
                width: ListView.view?.width ?? 0
                height: table.line
                Accessible.role: Accessible.ListItem
                Accessible.name: setting.text + ", " + amount.text
                Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Theme.separator }
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: Theme.space(3)
                    anchors.rightMargin: Theme.space(4)
                    Caption {
                        id: setting
                        Layout.preferredWidth: 340
                        text: ({seconds: qsTr("Limit (s)"), unimproved_seconds: qsTr("No improvement (s)")})[entry.modelData.key] ?? entry.modelData.key.replace(/_/g, " ")
                    }
                    Text {
                        id: amount
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        color: Theme.text
                        font.family: "JetBrains Mono"
                        font.pixelSize: Theme.sizeUi
                        elide: Text.ElideRight
                        textFormat: Text.PlainText
                        text: pane.words(entry.modelData.value)
                    }
                }
            }
        }
    }
}
