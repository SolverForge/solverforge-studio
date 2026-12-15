pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// Settings (PLAN §8): every preference in one place, searchable with the
// palette's matcher. Each value says where it came from and resets on its
// own, by section or all at once; changes apply at once. The desktop keeps
// its own (appearance, keys); the service keeps network preferences.
Item {
    id: settings

    required property AppController app
    required property Conversation conversation
    required property Conversation approvalChat
    signal editApprovals(Item anchor)
    required property AppController project
    /// Agent requests waiting for the user, across every project.
    property var requests: []
    signal retryHermes()
    signal decide(string request, bool approve)

    property string current: "appearance"
    property string query: ""
    /// The service's answer to settings.get.
    property var service: null
    property var status: null
    property var grant: null
    property var choices: []
    property bool granting: false
    property bool registering: false
    property string registered: ""
    property bool accessBusy: false
    property var actions: []
    property var about: JSON.parse(app.about())
    property var problems: ({})
    property string notice: ""
    property string recording: ""
    property var strokes: []
    property bool confirmingReset: false
    property string shownText: ""

    readonly property var sections: [
        {key: "appearance", title: qsTr("Appearance"), icon: "palette"},
        {key: "keyboard", title: qsTr("Keyboard"), icon: "keyboard"},
        {key: "network", title: qsTr("Network"), icon: "globe"},
        {key: "data", title: qsTr("Data"), icon: "hard-drive"},
        {key: "connections", title: qsTr("Connections"), icon: "plug"},
        {key: "about", title: qsTr("About"), icon: "info"}
    ]
    /// Every row Settings can show, for search.
    readonly property var rows: {
        const row = (key, section, title, detail) => ({key: key, section: section, title: title, detail: detail,
                                                       group: settings.sections.find(s => s.key === section).title})
        let all = [
            row("font_family", "appearance", qsTr("Interface font"), qsTr("typeface family text")),
            row("density", "appearance", qsTr("Density"), qsTr("compact comfortable spacing")),
            row("reduce_motion", "appearance", qsTr("Reduce motion"), qsTr("animation transitions")),
            row("rail_collapsed", "appearance", qsTr("Collapsed sidebar"), qsTr("rail icons")),
            row("network.offline", "network", qsTr("Offline"), qsTr("download internet")),
            row("network.openstreetmap", "network", qsTr("OpenStreetMap roads"), qsTr("overpass map download")),
            row("road_grants", "network", qsTr("Allowed road downloads"), qsTr("permission revoke grant")),
            row("data_dir", "data", qsTr("Data folder"), qsTr("location storage disk size")),
            row("roads_cache", "data", qsTr("Road cache"), qsTr("location storage clear size")),
            row("import", "data", qsTr("Import from the Workbench plugin"), qsTr("earlier previous migrate")),
            row("hermes", "connections", qsTr("Hermes"), qsTr("backend gateway connect")),
            row("approvals", "connections", qsTr("Command approvals"), qsTr("Hermes profile manual smart off")),
            row("access", "connections", qsTr("Agent access"), qsTr("grant revoke MCP tools dataset catalog requests allow decline")),
            row("version", "about", qsTr("Version"), qsTr("build service")),
            row("license", "about", qsTr("License"), qsTr("apache notice copyright")),
            row("fonts", "about", qsTr("Fonts and icons"), qsTr("license ofl lucide"))
        ]
        for (const a of settings.actions)
            all.push(row("key:" + a.id, "keyboard", a.title, a.group + " " + a.sequences.join(" ")))
        return all
    }
    readonly property var matched: {
        if (query.trim() === "")
            return null
        return JSON.parse(app.search(query, JSON.stringify(rows))).map(r => r.item.key)
    }

    function shows(key: string): bool {
        return matched === null || matched.includes(key)
    }
    function sectionShown(section: string): bool {
        if (matched === null)
            return current === section
        return rows.some(r => r.section === section && matched.includes(r.key))
    }
    function show(section: string) {
        query = ""
        current = section
        reload()
    }
    function reload() {
        granting = false
        registering = false
        registered = ""
        grant = null
        accessBusy = !!project.projectId
        if (project.projectId) call("grant", "grant.current", {})
        actions = JSON.parse(app.keyActions())
        call("get", "settings.get", {})
        call("status", "workbench.status", {})
    }
    function call(tag: string, op: string, args: var) {
        if (op.startsWith("grant."))
            project.workbench("settings:" + tag, op, JSON.stringify(args))
        else
            app.workbench("settings:" + tag, op, JSON.stringify(args))
    }
    function value(key: string): var {
        return service?.values?.find(v => v.key === key) ?? null
    }
    function change(key: string, value: var) {
        call("set", "settings.set", {key: key, value: value})
    }
    function bytes(n: real): string {
        if (n >= 1073741824)
            return qsTr("%1 GB").arg((n / 1073741824).toFixed(1))
        if (n >= 1048576)
            return qsTr("%1 MB").arg((n / 1048576).toFixed(1))
        if (n >= 1024)
            return qsTr("%1 KB").arg(Math.round(n / 1024))
        return qsTr("%1 bytes").arg(n)
    }
    function keyProblem(id: string, problem: string) {
        const next = Object.assign({}, problems)
        next[id] = problem
        problems = next
        actions = JSON.parse(app.keyActions())
    }
    function bind(id: string, sequences: var) {
        keyProblem(id, app.bindKeys(id, JSON.stringify(sequences)))
    }
    function record(id: string) {
        strokes = []
        recording = id
        recorder.forceActiveFocus()
    }
    function resetEverything() {
        app.resetSetting("")
        app.resetSetting("connections")
        const problem = app.resetKeys("")
        problems = ({})
        actions = JSON.parse(app.keyActions())
        call("set", "settings.reset", {})
        notice = problem
        confirmingReset = false
    }

    Component.onCompleted: reload()
    onVisibleChanged: if (visible) reload()

    Connections {
        target: settings.app
        function onWorkbenchReply(tag: string, text: string) { settings.handleReply(tag, text) }
    }
    Connections {
        target: settings.project !== settings.app ? settings.project : null
        function onWorkbenchReply(tag: string, text: string) { settings.handleReply(tag, text) }
    }
    onProjectChanged: if (visible && app && project) reload()
    function handleReply(tag: string, text: string) {
        if (!tag.startsWith("settings:"))
            return
        const reply = JSON.parse(text)
        if (tag === "settings:grant" || tag === "settings:register") {
            settings.accessBusy = false
            settings.registering = false
            settings.granting = false
            if (reply.ok && tag === "settings:grant") {
                settings.grant = reply.grant
                settings.choices = reply.choices
                if (!reply.grant) settings.registered = ""
            }
            if (reply.ok && tag === "settings:register") settings.registered = reply.server
        }
        if (reply.ok !== true) {
            settings.notice = reply.error ?? qsTr("The service did not answer")
            return
        }
        settings.notice = ""
        if (tag === "settings:get" || tag === "settings:set") {
            if (reply.values)
                settings.service = reply
            if (tag === "settings:set") {
                settings.call("get", "settings.get", {})
            }
        } else if (tag === "settings:status") {
            settings.status = reply.status
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // Header: title, search and reset everything.
        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: Theme.space(6)
            Layout.preferredHeight: 56
            Layout.rightMargin: Theme.space(6)
            spacing: Theme.space(3)

            Heading {
                text: qsTr("Settings")
            }

            Item {
                Layout.fillWidth: true
            }

            TextField {
                id: search

                Layout.preferredWidth: 280
                Accessible.name: qsTr("Search settings")
                color: Theme.text
                placeholderText: qsTr("Search settings")
                placeholderTextColor: Theme.faint
                text: settings.query
                onTextEdited: settings.query = text
                Keys.onEscapePressed: settings.query = ""

                background: Rectangle {
                    border.color: search.activeFocus ? Theme.mint : Theme.separator
                    border.width: 1
                    color: Theme.surface
                    radius: Theme.radius
                }
            }

            StudioButton {
                kind: settings.confirmingReset ? "primary" : "quiet"
                text: settings.confirmingReset ? qsTr("Reset every setting") : qsTr("Reset all…")
                onClicked: settings.confirmingReset ? settings.resetEverything() : settings.confirmingReset = true
            }

            StudioButton {
                kind: "quiet"
                text: qsTr("Cancel")
                visible: settings.confirmingReset
                onClicked: settings.confirmingReset = false
            }
        }

        Rule {}

        Text {
            Layout.fillWidth: true
            Layout.leftMargin: Theme.space(6)
            Layout.topMargin: Theme.space(2)
            color: Theme.coral
            font.pixelSize: Theme.sizeUi
            text: settings.notice
            visible: text !== ""
            wrapMode: Text.WordWrap
        }

        RowLayout {
            Layout.fillHeight: true
            Layout.fillWidth: true
            spacing: 0

            // Sections.
            ColumnLayout {
                Layout.alignment: Qt.AlignTop
                Layout.fillWidth: false
                Layout.margins: Theme.space(3)
                Layout.preferredWidth: 200
                spacing: 2

                Repeater {
                    model: settings.sections

                    delegate: NavItem {
                        required property var modelData

                        Layout.fillWidth: true
                        iconName: modelData.icon
                        opacity: settings.matched === null || settings.sectionShown(modelData.key) ? 1 : 0.4
                        selected: settings.matched === null && settings.current === modelData.key
                        text: modelData.title
                        onClicked: settings.show(modelData.key)
                    }
                }
            }

            Rectangle {
                Layout.fillHeight: true
                Layout.preferredWidth: 1
                color: Theme.separator
            }

            Flickable {
                id: page

                Layout.fillHeight: true
                Layout.fillWidth: true
                boundsBehavior: Flickable.StopAtBounds
                clip: true
                contentHeight: column.implicitHeight + Theme.space(12)

                ScrollBar.vertical: ScrollBar {}

                ColumnLayout {
                    id: column

                    spacing: 0
                    width: Math.min(840, page.width - Theme.space(16))
                    x: Theme.space(8)
                    y: Theme.space(4)

                    Caption {
                        Layout.topMargin: Theme.space(4)
                        text: qsTr("Nothing matches “%1”.").arg(settings.query)
                        visible: settings.matched !== null && settings.matched.length === 0
                    }

                    // Appearance -------------------------------------------
                    SectionTitle {
                        section: "appearance"
                        onReset: settings.app.resetSetting("")
                    }

                    SettingRow {
                        detail: qsTr("Source and numbers stay in JetBrains Mono.")
                        source: settings.app.userSettings.includes("font_family") ? "user" : "default"
                        title: qsTr("Interface font")
                        visible: settings.sectionShown("appearance") && settings.shows("font_family")
                        onReset: settings.app.resetSetting("font_family")

                        ComboBox {
                            Accessible.name: qsTr("Interface font")
                            Layout.preferredWidth: 260
                            currentIndex: settings.app.fontChoice === ""
                                          ? 0 : 1 + settings.app.fontFamilies.indexOf(settings.app.fontChoice)
                            model: [qsTr("Mona Sans (bundled)")].concat(settings.app.fontFamilies)
                            onActivated: index => settings.app.chooseFont(index === 0 ? "" : currentText)
                        }
                    }

                    SettingRow {
                        detail: qsTr("Compact tightens spacing to fit more rows on screen.")
                        source: settings.app.userSettings.includes("density") ? "user" : "default"
                        title: qsTr("Density")
                        visible: settings.sectionShown("appearance") && settings.shows("density")
                        onReset: settings.app.resetSetting("density")

                        ComboBox {
                            Accessible.name: qsTr("Density")
                            Layout.preferredWidth: 160
                            currentIndex: settings.app.density === "compact" ? 1 : 0
                            model: [qsTr("Comfortable"), qsTr("Compact")]
                            onActivated: index => settings.app.chooseDensity(index === 1 ? "compact" : "comfortable")
                        }
                    }

                    SettingRow {
                        detail: qsTr("Changes swap in place instead of sliding.")
                        source: settings.app.userSettings.includes("reduce_motion") ? "user" : "default"
                        title: qsTr("Reduce motion")
                        visible: settings.sectionShown("appearance") && settings.shows("reduce_motion")
                        onReset: settings.app.resetSetting("reduce_motion")

                        Toggle {
                            Accessible.name: qsTr("Reduce motion")
                            checked: settings.app.reduceMotion
                            onToggled: settings.app.chooseReduceMotion(checked)
                        }
                    }

                    SettingRow {
                        detail: qsTr("The sidebar shows its icons only.")
                        source: settings.app.userSettings.includes("rail_collapsed") ? "user" : "default"
                        title: qsTr("Collapsed sidebar")
                        visible: settings.sectionShown("appearance") && settings.shows("rail_collapsed")
                        onReset: settings.app.resetSetting("rail_collapsed")

                        Toggle {
                            Accessible.name: qsTr("Collapsed sidebar")
                            checked: settings.app.railCollapsed
                            onToggled: settings.app.collapseRail(checked)
                        }
                    }

                    // Keyboard ---------------------------------------------
                    SectionTitle {
                        detail: qsTr("Add a sequence, then press its keys; Esc cancels. A sequence another action uses is refused.")
                        section: "keyboard"
                        onReset: settings.keyProblem("", settings.app.resetKeys(""))
                    }

                    Repeater {
                        model: settings.actions

                        delegate: SettingRow {
                            id: keyRow

                            required property var modelData

                            detail: modelData.group
                            problem: settings.problems[modelData.id] ?? ""
                            source: modelData.changed ? "user" : "default"
                            title: modelData.title
                            visible: settings.sectionShown("keyboard") && settings.shows("key:" + modelData.id)
                            onReset: settings.keyProblem(modelData.id, settings.app.resetKeys(modelData.id))

                            Repeater {
                                model: keyRow.modelData.sequences

                                delegate: Rectangle {
                                    id: chip

                                    required property string modelData
                                    required property int index

                                    implicitHeight: 26
                                    implicitWidth: chipText.implicitWidth + remove.width + Theme.space(4)
                                    border.color: Theme.separator
                                    border.width: 1
                                    color: Theme.raised
                                    radius: Theme.radius

                                    Text {
                                        id: chipText

                                        anchors.left: parent.left
                                        anchors.leftMargin: Theme.space(2)
                                        anchors.verticalCenter: parent.verticalCenter
                                        color: Theme.text
                                        font.family: settings.app.monoFamily
                                        font.pixelSize: Theme.sizeMeta
                                        text: Theme.keyText(chip.modelData)
                                    }

                                    Text {
                                        id: remove

                                        Accessible.name: qsTr("Remove %1").arg(chip.modelData)
                                        Accessible.role: Accessible.Button
                                        anchors.right: parent.right
                                        anchors.rightMargin: Theme.space(1)
                                        anchors.verticalCenter: parent.verticalCenter
                                        color: removeArea.containsMouse ? Theme.coral : Theme.faint
                                        font.pixelSize: Theme.sizeUi
                                        text: "×"
                                        width: 14

                                        MouseArea {
                                            id: removeArea

                                            anchors.fill: parent
                                            cursorShape: Qt.PointingHandCursor
                                            hoverEnabled: true
                                            onClicked: settings.bind(keyRow.modelData.id,
                                                                     keyRow.modelData.sequences.filter((_, i) => i !== chip.index))
                                        }
                                    }
                                }
                            }

                            Text {
                                color: Theme.faint
                                font.pixelSize: Theme.sizeMeta
                                text: qsTr("No keys")
                                visible: keyRow.modelData.sequences.length === 0 && settings.recording !== keyRow.modelData.id
                            }

                            StudioButton {
                                kind: "quiet"
                                text: qsTr("Add…")
                                visible: settings.recording !== keyRow.modelData.id
                                onClicked: settings.record(keyRow.modelData.id)
                            }

                            // The recorder: keys pressed here become the new
                            // sequence instead of reaching any shortcut.
                            Rectangle {
                                implicitHeight: 30
                                implicitWidth: 180
                                border.color: Theme.mint
                                border.width: 1
                                color: Theme.surface
                                radius: Theme.radius
                                visible: settings.recording === keyRow.modelData.id

                                Text {
                                    anchors.centerIn: parent
                                    color: settings.strokes.length > 0 ? Theme.text : Theme.faint
                                    font.family: settings.app.monoFamily
                                    font.pixelSize: Theme.sizeMeta
                                    text: settings.strokes.length > 0 ? Theme.keyText(settings.strokes.join(", "))
                                                                      : qsTr("Press keys…")
                                }
                            }

                            StudioButton {
                                enabled: settings.strokes.length > 0
                                kind: "primary"
                                text: qsTr("Save")
                                visible: settings.recording === keyRow.modelData.id
                                onClicked: {
                                    settings.recording = ""
                                    settings.bind(keyRow.modelData.id,
                                                  keyRow.modelData.sequences.concat([settings.strokes.join(", ")]))
                                }
                            }

                            StudioButton {
                                kind: "quiet"
                                text: qsTr("Cancel")
                                visible: settings.recording === keyRow.modelData.id
                                onClicked: settings.recording = ""
                            }
                        }
                    }

                    // Network ----------------------------------------------
                    SectionTitle {
                        detail: qsTr("Studio asks before it downloads any road network, and says from where.")
                        section: "network"
                        onReset: settings.call("set", "settings.reset", {section: "network"})
                    }

                    SettingRow {
                        detail: qsTr("No road network is downloaded; roads already on this computer still measure.")
                        source: settings.value("network.offline")?.source ?? ""
                        title: qsTr("Offline")
                        visible: settings.sectionShown("network") && settings.shows("network.offline")
                        onReset: settings.call("set", "settings.reset", {key: "network.offline"})

                        Toggle {
                            Accessible.name: qsTr("Offline")
                            checked: settings.value("network.offline")?.value === true
                            onToggled: settings.change("network.offline", checked)
                        }
                    }

                    SettingRow {
                        detail: qsTr("Datasets with places of their own, and bicycle or foot travel, read their roads from OpenStreetMap's Overpass service.")
                        source: settings.value("network.openstreetmap")?.source ?? ""
                        title: qsTr("OpenStreetMap roads")
                        visible: settings.sectionShown("network") && settings.shows("network.openstreetmap")
                        onReset: settings.call("set", "settings.reset", {key: "network.openstreetmap"})

                        Toggle {
                            Accessible.name: qsTr("OpenStreetMap roads")
                            checked: settings.value("network.openstreetmap")?.value !== false
                            onToggled: settings.change("network.openstreetmap", checked)
                        }
                    }

                    SettingRow {
                        detail: (settings.service?.road_grants ?? []).length === 0
                                ? qsTr("None yet.")
                                : qsTr("Revoking one makes Studio ask again before the next download.")
                        title: qsTr("Allowed road downloads")
                        visible: settings.sectionShown("network") && settings.shows("road_grants")
                    }

                    Repeater {
                        model: settings.service?.road_grants ?? []

                        delegate: SettingRow {
                            id: grantRow

                            required property var modelData

                            detail: (modelData.key.startsWith("demo:") ? qsTr("Pinned demo network %1").arg(modelData.key.slice(5))
                                                                       : qsTr("OpenStreetMap roads around the places"))
                                    + " · " + modelData.granted_at.slice(0, 16).replace("T", " ")
                            title: modelData.dataset_name || modelData.dataset
                            visible: settings.sectionShown("network") && settings.shows("road_grants")

                            StudioButton {
                                kind: "secondary"
                                text: qsTr("Revoke")
                                onClicked: settings.call("set", "settings.road_revoke", {key: grantRow.modelData.key})
                            }
                        }
                    }

                    // Data -------------------------------------------------
                    SectionTitle {
                        section: "data"
                    }

                    SettingRow {
                        detail: settings.app.dataDir + (settings.service
                                ? " · " + settings.bytes(settings.service.storage.data.bytes)
                                  + " · " + qsTr("database %1").arg(settings.bytes(settings.service.storage.database_bytes))
                                : "")
                        source: settings.about.data_dir_option ? qsTr("Set with --data-dir") : qsTr("Default")
                        title: qsTr("Data folder")
                        visible: settings.sectionShown("data") && settings.shows("data_dir")

                        StudioButton {
                            kind: "secondary"
                            text: qsTr("Show folder")
                            onClicked: Qt.openUrlExternally("file://" + settings.app.dataDir)
                        }
                    }

                    SettingRow {
                        detail: settings.service?.storage.roads
                                ? qsTr("%1 · %2 in %3 files").arg(settings.service.storage.roads.path)
                                  .arg(settings.bytes(settings.service.storage.roads.bytes)).arg(settings.service.storage.roads.files)
                                : ""
                        title: qsTr("Road cache")
                        visible: settings.sectionShown("data") && settings.shows("roads_cache")

                        StudioButton {
                            enabled: (settings.service?.storage.roads?.files ?? 0) > 0
                            kind: "secondary"
                            text: qsTr("Clear")
                            onClicked: settings.call("set", "settings.roads_clear", {})
                        }
                    }

                    SettingRow {
                        detail: qsTr("Bring models, datasets, profiles and runs over from the Hermes Workbench plugin's database.")
                        title: qsTr("Import from the Workbench plugin")
                        visible: settings.sectionShown("data") && settings.shows("import")

                        StudioButton {
                            kind: "secondary"
                            text: qsTr("Import…")
                            onClicked: importPopup.open()
                        }
                    }

                    // Connections ------------------------------------------
                    SectionTitle {
                        section: "connections"
                        onReset: {
                            settings.app.enableHermes(settings.project.projectId, false)
                            settings.app.chooseGateway("")
                            sshHost.text = ""
                        }
                    }

                    SettingRow {
                        title: qsTr("Execution host")
                        source: settings.app.gatewayHost ? "user" : "default"
                        visible: settings.sectionShown("connections") && settings.shows("hermes")
                        detail: sshHost.invalid ? qsTr("Enter a valid OpenSSH alias.")
                            : qsTr("New connections: %1. Use a verified OpenSSH alias or leave blank for local Hermes. Existing chats stay on their original host. Remote sessions use the remote workspace.").arg(settings.app.gatewayHost || qsTr("local"))
                        onReset: { settings.app.chooseGateway(""); sshHost.text = ""; sshHost.invalid = false }
                        TextField {
                            id: sshHost
                            property bool invalid: false
                            Accessible.name: qsTr("OpenSSH host alias")
                            placeholderText: qsTr("Local Hermes")
                            text: settings.app.gatewayHost
                            Layout.preferredWidth: 180
                            onAccepted: invalid = !settings.app.chooseGateway(text.trim())
                        }
                        StudioButton {
                            text: qsTr("Apply")
                            onClicked: sshHost.invalid = !settings.app.chooseGateway(sshHost.text.trim())
                        }
                    }

                    SettingRow {
                        id: approvalRow
                        readonly property bool connected: settings.approvalChat.backendState === "ready"
                        title: qsTr("Command approvals")
                        visible: settings.sectionShown("connections") && settings.shows("approvals")
                        detail: connected ? qsTr("All chats on %1").arg(settings.approvalChat.backendDetail)
                                          : qsTr("Open a Hermes chat to change its profile’s approval mode.")
                        StudioButton {
                            id: approvalChoice
                            enabled: approvalRow.connected
                            text: enabled ? settings.approvalChat.approvalMode + " ▾" : qsTr("Not connected")
                            onClicked: settings.editApprovals(approvalChoice)
                        }
                    }

                    SettingRow {
                        readonly property bool automatic: settings.app.userSettings.includes("hermes:" + settings.project.projectId)
                        id: hermesRow
                        source: automatic ? "user" : "default"
                        onReset: settings.app.enableHermes(settings.project.projectId, false)
                        detail: !settings.project.projectId ? qsTr("Select a project first.")
                                : qsTr("Resume the session automatically for %1.").arg(settings.project.projectName)
                                  + (automatic ? " · " + (settings.conversation.backendDetail || settings.conversation.backendState) : "")
                        title: qsTr("Hermes")
                        visible: settings.sectionShown("connections") && settings.shows("hermes")
                        StudioButton {
                            visible: hermesRow.automatic && !["ready", "connecting"].includes(settings.conversation.backendState)
                            text: qsTr("Retry")
                            onClicked: settings.retryHermes()
                        }
                        Toggle {
                            enabled: !!settings.project.projectId
                            checked: hermesRow.automatic
                            Accessible.name: qsTr("Resume Hermes automatically")
                            onClicked: settings.app.enableHermes(settings.project.projectId, !hermesRow.automatic)
                        }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        visible: settings.sectionShown("connections") && settings.shows("access")
                        Heading { text: qsTr("Agent access") }
                        Caption {
                            Layout.fillWidth: true
                            wrapMode: Text.WordWrap
                            text: !settings.project.projectId ? qsTr("Select a project first.")
                                  : settings.grant?.scope === "load" || (!settings.grant && sharedScope.currentIndex === 2)
                                  ? qsTr("Share this revision’s load.lp, assignments and checks. The agent can preview and discard transfers and save the failing case. Applying a child plan requires your confirmation in Studio.")
                                  : settings.grant?.scope === "catalog" || (!settings.grant && sharedScope.currentIndex === 1)
                                  ? qsTr("Share the whole Workbench catalog: every model, dataset, profile and run. Files are limited to %1. Building a project, removing a model or deleting anything waits for you to confirm here. Revoking stops new requests; existing jobs continue.").arg(settings.project.projectPath)
                                  : qsTr("Share one dataset and all its plans and runs. Tools can evaluate, solve locally (up to 60 seconds per solve), explain, rename and cancel runs. No file access. Revoking stops new requests; existing jobs continue.")
                        }
                        ComboBox {
                            id: sharedScope
                            Layout.fillWidth: true
                            visible: !!settings.project.projectId && !settings.grant
                            enabled: !settings.accessBusy && !settings.granting
                            Accessible.name: qsTr("What to share")
                            model: settings.project.dispatchCase ? [qsTr("One dataset"), qsTr("Workbench catalog"), qsTr("Load analysis")]
                                                                 : [qsTr("One dataset"), qsTr("Workbench catalog")]
                        }
                        ComboBox {
                            id: sharedDataset
                            Layout.fillWidth: true
                            visible: !!settings.project.projectId && !settings.grant && sharedScope.currentIndex === 0
                            enabled: !settings.accessBusy && !settings.granting
                            Accessible.name: qsTr("Dataset to share")
                            model: settings.choices.map(d => d.model + " · " + d.name + " · " + d.id)
                            displayText: count ? currentText : qsTr("Choose a stock model in Models to create a dataset first.")
                        }
                        Caption {
                            Layout.fillWidth: true
                            visible: !!settings.grant
                            text: !settings.grant ? ""
                                  : settings.grant.scope === "load" ? qsTr("Load analysis · %1").arg(settings.grant.revision)
                                  : settings.grant.scope === "catalog" ? qsTr("Workbench catalog · files in %1").arg(settings.project.projectPath)
                                  : settings.grant.model + " · " + settings.grant.name + " · " + settings.grant.dataset
                        }
                        Caption {
                            Layout.fillWidth: true
                            wrapMode: Text.WordWrap
                            visible: !!settings.grant
                            text: settings.registered ? qsTr("Registered as %1 in local Hermes.").arg(settings.registered)
                                  : qsTr("Registration adds these tools to the local Hermes profile, including other conversations. Only register data you trust that profile to receive.")
                        }
                        RowLayout {
                            visible: !!settings.project.projectId
                            enabled: !settings.accessBusy
                            StudioButton {
                                visible: !settings.grant
                                enabled: sharedScope.currentIndex > 0 || sharedDataset.currentIndex >= 0
                                text: settings.granting ? qsTr("Confirm grant") : qsTr("Grant access…")
                                onClicked: {
                                    if (!settings.granting) { settings.granting = true; return }
                                    settings.accessBusy = true
                                    settings.call("grant", "grant.issue", sharedScope.currentIndex > 0
                                                  ? (sharedScope.currentIndex === 2 ? {confirmed: true, scope: "load", revision: settings.project.projectRevision}
                                                                                   : {confirmed: true, scope: "catalog"})
                                                  : {confirmed: true, dataset: settings.choices[sharedDataset.currentIndex].id})
                                }
                            }
                            StudioButton {
                                visible: !!settings.grant && !settings.registered
                                text: settings.registering ? qsTr("Confirm registration") : qsTr("Register with local Hermes…")
                                onClicked: {
                                    if (!settings.registering) { settings.registering = true; return }
                                    settings.accessBusy = true
                                    settings.call("register", "grant.register", {confirmed: true, grant: settings.grant.id})
                                }
                            }
                            StudioButton {
                                visible: settings.granting || settings.registering
                                kind: "quiet"
                                text: qsTr("Cancel")
                                onClicked: { settings.granting = false; settings.registering = false }
                            }
                            StudioButton {
                                visible: !!settings.grant
                                kind: "secondary"
                                text: qsTr("Revoke access")
                                onClicked: {
                                    settings.accessBusy = true
                                    settings.call("grant", "grant.revoke", {grant: settings.grant.id})
                                }
                            }
                        }
                        Heading {
                            Layout.topMargin: Theme.space(4)
                            text: qsTr("Waiting for you")
                        }
                        Caption {
                            visible: settings.requests.length === 0
                            text: qsTr("No agent requests.")
                        }
                        Repeater {
                            model: settings.requests
                            delegate: RowLayout {
                                id: requestRow
                                required property var modelData
                                Layout.fillWidth: true
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    Text {
                                        Layout.fillWidth: true
                                        color: Theme.text
                                        font.pixelSize: Theme.sizeUi
                                        wrapMode: Text.WordWrap
                                        text: requestRow.modelData.text
                                    }
                                    Caption {
                                        Layout.fillWidth: true
                                        elide: Text.ElideMiddle
                                        text: requestRow.modelData.project + " · " + requestRow.modelData.path + " · " + Theme.when(requestRow.modelData.created_at)
                                    }
                                }
                                StudioButton {
                                    kind: "secondary"
                                    text: qsTr("Decline")
                                    onClicked: settings.decide(requestRow.modelData.id, false)
                                }
                                StudioButton {
                                    kind: "primary"
                                    text: qsTr("Allow")
                                    onClicked: settings.decide(requestRow.modelData.id, true)
                                }
                            }
                        }
                    }

                    // About ------------------------------------------------
                    SectionTitle {
                        section: "about"
                    }

                    SettingRow {
                        detail: qsTr("Service %1 · schema %2 · engine %3").arg(settings.about.service.slice(0, 12))
                                .arg(settings.about.schema).arg(settings.status?.engine?.version ?? "…")
                        title: qsTr("SolverForge Studio %1").arg(settings.about.version)
                        visible: settings.sectionShown("about") && settings.shows("version")
                    }

                    SettingRow {
                        detail: qsTr("Apache License 2.0. The SolverForge name and logo are trademarks and are not licensed.")
                        title: qsTr("License")
                        visible: settings.sectionShown("about") && settings.shows("license")

                        StudioButton {
                            kind: "quiet"
                            text: qsTr("NOTICE")
                            onClicked: settings.shownText = settings.shownText === "notice" ? "" : "notice"
                        }

                        StudioButton {
                            kind: "quiet"
                            text: qsTr("License text")
                            onClicked: settings.shownText = settings.shownText === "license" ? "" : "license"
                        }
                    }

                    SettingRow {
                        detail: qsTr("Mona Sans and JetBrains Mono under the SIL Open Font License; Lucide icons under the ISC license.")
                        title: qsTr("Fonts and icons")
                        visible: settings.sectionShown("about") && settings.shows("fonts")

                        StudioButton {
                            kind: "quiet"
                            text: qsTr("Licenses")
                            onClicked: settings.shownText = settings.shownText === "fonts" ? "" : "fonts"
                        }
                    }

                    TextArea {
                        Layout.fillWidth: true
                        Layout.topMargin: Theme.space(3)
                        background: Rectangle {
                            border.color: Theme.separator
                            border.width: 1
                            color: Theme.surface
                            radius: Theme.radius
                        }
                        color: Theme.muted
                        font.family: settings.app.monoFamily
                        font.pixelSize: Theme.sizeMeta
                        readOnly: true
                        selectByMouse: true
                        text: settings.shownText === "license" ? settings.about.license
                              : settings.shownText === "notice" ? settings.about.notice
                              : settings.shownText === "fonts"
                                ? settings.about.fonts.map(f => f.name + "\n\n" + f.license).join("\n\n")
                                  + "\n\nLucide\n\n" + settings.about.icons
                              : ""
                        visible: settings.sectionShown("about") && settings.shownText !== ""
                        wrapMode: TextArea.Wrap
                    }
                }
            }
        }
    }

    // Keys pressed while recording become the sequence; shortcuts wait.
    Item {
        id: recorder

        focus: settings.recording !== ""
        Keys.onShortcutOverride: event => event.accepted = settings.recording !== ""
        Keys.onPressed: event => {
            if (settings.recording === "")
                return
            event.accepted = true
            if (event.key === Qt.Key_Escape && event.modifiers === Qt.NoModifier) {
                settings.recording = ""
                return
            }
            const stroke = settings.app.keyStroke(event.key, event.modifiers)
            if (stroke !== "" && settings.strokes.length < 4)
                settings.strokes = settings.strokes.concat([stroke])
        }
    }

    ImportPopup {
        id: importPopup

        anchors.centerIn: parent
        app: settings.app
        onImported: settings.reload()
    }

    component SectionTitle: ColumnLayout {
        id: title

        required property string section
        property string detail: ""
        readonly property var meta: settings.sections.find(s => s.key === section)

        signal reset

        Layout.bottomMargin: Theme.space(2)
        Layout.fillWidth: true
        Layout.topMargin: Theme.space(4)
        spacing: Theme.space(1)
        visible: settings.sectionShown(section)

        RowLayout {
            Layout.fillWidth: true

            Heading {
                Layout.fillWidth: true
                text: title.meta.title
            }

            StudioButton {
                kind: "quiet"
                text: qsTr("Reset section")
                visible: title.section !== "data" && title.section !== "about"
                onClicked: title.reset()
            }
        }

        Caption {
            Layout.fillWidth: true
            elide: Text.ElideNone
            text: title.detail
            visible: text !== ""
            wrapMode: Text.WordWrap
        }
    }
}
