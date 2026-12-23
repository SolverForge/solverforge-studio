pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

ColumnLayout {
    id: maps
    required property AppController app
    property var inventory: null
    property var preview: null
    property var area: null
    property var job: null
    property string checking: ""
    Timer {
        interval: 600
        running: maps.visible && !!maps.job?.active && !maps.pending
        onTriggered: maps.call("map_progress", {})
    }
    property string notice: ""
    property string pending: ""
    property int serial: 0
    property var validation: ({})
    Layout.fillWidth: true
    spacing: Theme.space(3)

    function bytes(n: real): string {
        if (n >= 1073741824) return qsTr("%1 GiB").arg((n / 1073741824).toFixed(1))
        return n >= 1048576 ? qsTr("%1 MiB").arg((n / 1048576).toFixed(1)) : qsTr("%1 B").arg(n.toLocaleString(Qt.locale(), 'f', 0))
    }
    function call(op: string, args: var) {
        if (op === "map_validate") checking = args.dataset
        notice = ""
        preview = null
        pending = "maps:" + (++serial) + ":" + op
        app.workbench(pending, "settings." + op, JSON.stringify(args))
    }
    function refresh() {
        area = null
        validation = ({})
        call("maps", {})
    }
    onVisibleChanged: if (visible && app) refresh()
    Component.onCompleted: if (visible) refresh()
    Connections {
        target: maps.app
        function onWorkbenchReply(tag: string, text: string) {
            if (!maps.pending || tag !== maps.pending) return
            maps.pending = ""
            const reply = JSON.parse(text)
            if (!reply.ok) {
                if (tag.endsWith(":map_validate")) {
                    const failed = Object.assign({}, maps.validation)
                    failed[maps.checking] = reply.error
                    maps.validation = failed
                }
                maps.notice = reply.error ?? qsTr("Could not read the map cache")
                return
            }
            if (tag.endsWith(":maps")) {
                maps.inventory = reply
                maps.job = reply.job
            } else if (tag.endsWith(":map_progress")) {
                maps.job = reply.job
                if (!reply.job?.active) maps.refresh()
            } else if (tag.endsWith(":map_area")) maps.area = reply
            else if (tag.endsWith(":map_preview")) {
                maps.preview = reply
                Qt.callLater(() => { if (maps.preview) cancelRemoval.forceActiveFocus() })
            }
            else if (tag.endsWith(":map_validate")) {
                const next = Object.assign({}, maps.validation)
                next[reply.dataset] = true
                maps.validation = next
            } else maps.refresh()
        }
    }
    SettingRow {
        title: qsTr("Maps")
        detail: maps.inventory ? maps.inventory.path + " · " + maps.bytes(maps.inventory.bytes) + qsTr(" used · %1 reclaimable").arg(maps.bytes(maps.inventory.reclaimable))
            + (maps.inventory.free === null ? "" : qsTr(" · %1 free").arg(maps.bytes(maps.inventory.free))) : ""
        StudioButton {
            text: maps.pending ? qsTr("Working…") : qsTr("Rescan")
            enabled: !maps.pending
            onClicked: maps.refresh()
        }
    }
    SettingRow {
        visible: !!maps.job
        title: maps.job?.active && maps.job?.cancel ? qsTr("Cancelling…") : maps.job?.phase ?? ""
        StudioButton {
            visible: !!maps.job?.active
            enabled: !maps.pending && !maps.job?.cancel
            text: qsTr("Cancel download")
            onClicked: maps.call("map_cancel", {id: maps.job.id})
        }
    }
    Caption { Layout.fillWidth: true; visible: !!maps.notice; color: Theme.amber; wrapMode: Text.Wrap; text: maps.notice }
    SettingRow {
        visible: !!maps.preview
        title: maps.preview?.count === 1 ? qsTr("Remove one file (%1)?").arg(maps.bytes(maps.preview.bytes))
              : qsTr("Remove %1 files (%2)?").arg(maps.preview?.count ?? 0).arg(maps.bytes(maps.preview?.bytes ?? 0))
        detail: maps.preview?.name === "tiles" ? qsTr("Street images will need to be loaded again. Roads and plans stay on disk.")
              : qsTr("Roads may need downloading again for: %1. Saved plans and travel times stay on disk.").arg(maps.preview?.datasets.join(", ") || qsTr("no current datasets"))
        GridLayout {
            columns: maps.width < 600 ? 1 : 2
            StudioButton { id: cancelRemoval; text: qsTr("Cancel"); onClicked: maps.preview = null }
            StudioButton { text: qsTr("Confirm removal"); onClicked: maps.call("roads_clear", {name: maps.preview.name, confirm: maps.preview.token}) }
        }
    }
    ColumnLayout {
        visible: !!maps.inventory
        Layout.fillWidth: true
        enabled: !maps.pending && !maps.preview && !maps.job?.active
        SettingRow {
            title: qsTr("Street tiles · %1").arg(maps.bytes(maps.inventory?.tiles ?? 0))
            detail: qsTr("Only visible tiles are loaded on request. After seven days an online request refreshes them.")
            StudioButton { text: qsTr("Clear tiles…"); enabled: (maps.inventory?.tiles ?? 0) > 0; onClicked: maps.call("map_preview", {name: "tiles"}) }
        }
        SettingRow {
            title: qsTr("Routing networks · %1").arg(maps.bytes(maps.inventory?.networks ?? 0))
            detail: qsTr("Other files: %1. Cleanup skips these files and networks kept offline.").arg(maps.bytes(maps.inventory?.leftovers ?? 0))
        }
        Repeater {
            model: maps.inventory?.areas ?? []
            delegate: ColumnLayout {
                id: region
                required property var modelData
                Layout.fillWidth: true
                readonly property bool opened: maps.area?.name === modelData.name
                SettingRow {
                    title: (region.modelData.datasets.join(", ") || region.modelData.name) + " · " + region.modelData.mode + " · " + maps.bytes(region.modelData.bytes)
                    detail: Qt.formatDateTime(new Date(region.modelData.modified), "yyyy-MM-dd hh:mm") + " · " + region.modelData.bbox.join(", ") + " · " + (region.modelData.source ? qsTr("SolverForge demo area") : qsTr("Local network"))
                    GridLayout {
                        columns: region.width < 630 ? 1 : 3
                        StudioButton {
                            text: region.opened ? qsTr("Hide map") : qsTr("Show map")
                            onClicked: region.opened ? maps.area = null : maps.call("map_area", {name: region.modelData.name})
                        }
                        StudioButton {
                            text: region.modelData.kept ? qsTr("Unpin") : qsTr("Keep offline")
                            onClicked: maps.call("map_keep", {name: region.modelData.name, keep: !region.modelData.kept})
                        }
                        StudioButton { text: qsTr("Remove…"); enabled: !region.modelData.kept; onClicked: maps.call("map_preview", {name: region.modelData.name}) }
                    }
                }
                Image {
                    visible: region.opened
                    Layout.fillWidth: true
                    Layout.preferredHeight: 280
                    fillMode: Image.PreserveAspectFit
                    source: region.opened ? maps.area.image : ""
                }
                Caption { visible: region.opened; text: qsTr("© OpenStreetMap contributors") }
            }
        }
        SettingRow {
            title: qsTr("Storage limit (MiB)")
            detail: qsTr("0 means unlimited. Review cleanup to remove the oldest unpinned files first. Nothing is deleted automatically.")
            RowLayout {
                SpinBox {
                    from: 0; to: 1048576; editable: true
                    Accessible.name: qsTr("Map storage limit in MiB")
                    value: (maps.inventory?.limit ?? 0) / 1048576
                    onValueModified: maps.call("map_limit", {bytes: value * 1048576})
                }
                StudioButton {
                    text: qsTr("Review cleanup…")
                    enabled: (maps.inventory?.limit ?? 0) > 0 && maps.inventory.bytes > maps.inventory.limit
                    onClicked: maps.call("map_preview", {name: "limit"})
                }
            }
        }
        Repeater {
            model: maps.inventory?.datasets ?? []
            delegate: SettingRow {
                id: route
                required property var modelData
                readonly property var checked: maps.validation[modelData.id]
                readonly property bool missing: modelData.missing.length > 0
                title: modelData.name + " · " + modelData.modes.join(", ")
                detail: (modelData.saved ? qsTr("Solve from saved times") : qsTr("Measure before solving")) + " · "
                    + (checked === true ? qsTr("Measured offline · roads available for drawing") : missing ? qsTr("Missing roads: %1").arg(modelData.missing.join(", ")) : qsTr("Measurement and drawing not verified"))
                    + "\n" + (modelData.source ? qsTr("SolverForge · %1 transfer").arg(maps.bytes(modelData.source.bytes)) : qsTr("OpenStreetMap · transfer size unknown"))
                    + (modelData.source && modelData.modes.length > 1 ? qsTr(" + OpenStreetMap for other modes") : "")
                    + (maps.inventory.online ? "" : qsTr(" · Downloads off"))
                problem: typeof checked === "string" ? checked : ""
                GridLayout {
                    columns: route.width < 600 ? 1 : 2
                    StudioButton { text: qsTr("Check offline"); onClicked: maps.call("map_validate", {dataset: route.modelData.id}) }
                    StudioButton {
                        text: typeof route.checked === "string" ? qsTr("Repair") : route.missing ? qsTr("Download") : qsTr("Refresh roads")
                        enabled: !!maps.inventory?.online
                        onClicked: maps.call("map_download", {dataset: route.modelData.id})
                    }
                }
            }
        }
    }
}
