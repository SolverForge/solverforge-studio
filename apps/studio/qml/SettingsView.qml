pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// Settings: every preference in one place, searchable with the
// palette's matcher. Each value says where it came from and resets on its
// own, by section or all at once; changes apply at once. The desktop keeps
// its own (appearance, keys); the service keeps network preferences.
Item {
    id: settings

    required property AppController app
    required property Conversation conversation
    required property Conversation approvalChat
    signal editApprovals()
    required property AppController project
    signal retryHermes()

    property string current: "appearance"
    property string query: ""
    /// The service's answer to settings.get.
    property var service: null
    property var status: null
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
            row("interface_scale", "appearance", qsTr("Interface size"), qsTr("zoom scale percent layout bigger smaller")),
            row("text_scale", "appearance", qsTr("Text size"), qsTr("font zoom scale percent bigger smaller")),
            row("reduce_motion", "appearance", qsTr("Reduce motion"), qsTr("animation transitions")),
            row("rail_collapsed", "appearance", qsTr("Collapsed sidebar"), qsTr("rail icons")),
            row("inspector_collapsed", "appearance", qsTr("Collapsed inspector"), qsTr("right pane details")),
            row("inspector_width", "appearance", qsTr("Inspector width"), qsTr("right pane resize")),
            row("network.offline", "network", qsTr("Offline"), qsTr("download internet")),
            row("network.openstreetmap", "network", qsTr("OpenStreetMap roads"), qsTr("overpass map download")),
            row("data_dir", "data", qsTr("Data folder"), qsTr("location storage disk size")),
            row("roads_cache", "data", qsTr("Maps"), qsTr("roads cache location storage clear size tiles offline")),
            row("pi", "connections", qsTr("Pi"), qsTr("local harness provider API key new sessions")),
            row("hermes", "connections", qsTr("Hermes"), qsTr("backend gateway connect")),
            row("approvals", "connections", qsTr("Command approvals"), qsTr("Hermes profile manual smart off")),
            row("version", "about", qsTr("Version"), qsTr("build service")),
            row("license", "about", qsTr("License"), qsTr("apache notice copyright")),
            row("fonts", "about", qsTr("Fonts and icons"), qsTr("license ofl lucide"))
        ]
        for (const a of settings.actions)
            all.push(row("key:" + a.id, "keyboard", a.title, a.group + " " + a.sequences.join(" ")))
        return Qt.platform.os === "wasm" ? all.filter(r => r.key !== "hermes" && r.key !== "approvals") : all
    }
    readonly property var matched: {
        if (query.trim() === "")
            return null
        return JSON.parse(app.search(query, JSON.stringify(rows))).map(r => r.item.key)
    }

    function shows(key: string): bool {
        if (Qt.platform.os === "wasm" && (key === "hermes" || key === "approvals")) return false
        return matched === null || matched.includes(key)
    }
    function sectionShown(section: string): bool {
        if (matched === null)
            return current === section
        return rows.some(r => r.section === section && matched.includes(r.key))
    }
    function show(section: string) {
        tools.leave()
        query = ""
        current = section
        reload()
    }
    function reload() {
        actions = JSON.parse(app.keyActions())
        call("get", "settings.get", {})
        call("status", "workbench.status", {})
    }
    function call(tag: string, op: string, args: var) {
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
            return qsTr("%1 GiB").arg((n / 1073741824).toFixed(1))
        if (n >= 1048576)
            return qsTr("%1 MiB").arg((n / 1048576).toFixed(1))
        if (n >= 1024)
            return qsTr("%1 KiB").arg(Math.round(n / 1024))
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
    onProjectChanged: {
        if (visible && app && project) reload()
    }
    function handleReply(tag: string, text: string) {
        if (!tag.startsWith("settings:"))
            return
        const reply = JSON.parse(text)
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

    readonly property var openPage: tools.current
    WorkDeck { id: tools }
    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        visible: !tools.current

        // Header: title, search and reset everything.
        PageHeader {
            Crumb { text: qsTr("Settings") }

            Item {
                Layout.fillWidth: true
            }

            SearchField {
                id: search

                Layout.preferredWidth: 280
                Accessible.name: qsTr("Search settings")
                placeholderText: Accessible.name
                text: settings.query
                onTextEdited: settings.query = text
                Keys.onEscapePressed: settings.query = ""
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


        Text {
            Layout.fillWidth: true
            Layout.leftMargin: Theme.space(6)
            Layout.topMargin: Theme.space(2)
            color: Theme.coral
            font.pixelSize: Theme.sizeUi
            text: settings.notice
            visible: text !== ""
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.AlertMessage
            Accessible.name: text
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

            PageViewport {
                id: page

                Layout.fillHeight: true
                Layout.fillWidth: true
                minimumHeight: column.implicitHeight + Theme.space(12)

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
                        source: Array.from(settings.app.userSettings).includes("font_family") ? "user" : "default"
                        title: qsTr("Interface font")
                        visible: settings.sectionShown("appearance") && settings.shows("font_family")
                        onReset: settings.app.resetSetting("font_family")

                        ComboBox {
                            Accessible.name: qsTr("Interface font")
                            Layout.preferredWidth: 260
                            currentIndex: settings.app.fontChoice === ""
                                          ? 0 : 1 + Array.from(settings.app.fontFamilies).indexOf(settings.app.fontChoice)
                            model: [qsTr("Mona Sans (bundled)")].concat(settings.app.fontFamilies)
                            onActivated: index => settings.app.chooseFont(index === 0 ? "" : currentText)
                        }
                    }

                    SettingRow {
                        detail: qsTr("Compact tightens spacing to fit more rows on screen.")
                        source: Array.from(settings.app.userSettings).includes("density") ? "user" : "default"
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
                        detail: settings.app.launchScale === 0
                                ? qsTr("QT_SCALE_FACTOR is set in the environment and takes precedence.")
                                : settings.app.interfaceScale !== settings.app.launchScale
                                  ? qsTr("Studio is at %1%. Restart to apply %2%.").arg(settings.app.launchScale).arg(settings.app.interfaceScale)
                                  : qsTr("Scales the whole window: layout, icons and text.")
                        source: Array.from(settings.app.userSettings).includes("interface_scale") ? "user" : "default"
                        title: qsTr("Interface size")
                        visible: settings.sectionShown("appearance") && settings.shows("interface_scale")
                        onReset: settings.app.resetSetting("interface_scale")

                        RowLayout {
                            spacing: Theme.space(2)
                            StudioButton {
                                visible: settings.app.launchScale > 0 && settings.app.interfaceScale !== settings.app.launchScale
                                kind: "primary"
                                text: qsTr("Restart to apply")
                                onClicked: if (settings.app.relaunch()) Qt.quit()
                            }
                            PercentSlider {
                                name: qsTr("Interface size")
                                from: 75
                                to: 200
                                value: settings.app.interfaceScale
                                // Stored on release: each value means a restart.
                                onPicked: percent => settings.app.chooseInterfaceScale(percent)
                            }
                        }
                    }

                    SettingRow {
                        detail: qsTr("Changes every font at once. Controls grow with larger text.")
                        source: Array.from(settings.app.userSettings).includes("text_scale") ? "user" : "default"
                        title: qsTr("Text size")
                        visible: settings.sectionShown("appearance") && settings.shows("text_scale")
                        onReset: settings.app.resetSetting("text_scale")

                        PercentSlider {
                            name: qsTr("Text size")
                            from: 80
                            to: 160
                            live: true
                            value: settings.app.textScale
                            onPicked: percent => settings.app.chooseTextScale(percent)
                        }
                    }

                    SettingRow {
                        detail: qsTr("Changes swap in place instead of sliding.")
                        source: Array.from(settings.app.userSettings).includes("reduce_motion") ? "user" : "default"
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
                        source: Array.from(settings.app.userSettings).includes("rail_collapsed") ? "user" : "default"
                        title: qsTr("Collapsed sidebar")
                        visible: settings.sectionShown("appearance") && settings.shows("rail_collapsed")
                        onReset: settings.app.resetSetting("rail_collapsed")

                        Toggle {
                            Accessible.name: qsTr("Collapsed sidebar")
                            checked: settings.app.railCollapsed
                            onToggled: settings.app.collapseRail(checked)
                        }
                    }

                    SettingRow {
                        detail: qsTr("The workspace takes the full width.")
                        source: Array.from(settings.app.userSettings).includes("inspector_collapsed") ? "user" : "default"
                        title: qsTr("Collapsed inspector")
                        visible: settings.sectionShown("appearance") && settings.shows("inspector_collapsed")
                        onReset: settings.app.resetSetting("inspector_collapsed")

                        Toggle {
                            Accessible.name: qsTr("Collapsed inspector")
                            checked: settings.app.inspectorCollapsed
                            onToggled: settings.app.collapseInspector(checked)
                        }
                    }
                    SettingRow {
                        detail: qsTr("Drag the divider to resize. Double-click to reset.")
                        source: Array.from(settings.app.userSettings).includes("inspector_width") ? "user" : "default"
                        title: qsTr("Inspector width")
                        visible: settings.sectionShown("appearance") && settings.shows("inspector_width")
                        onReset: settings.app.resetSetting("inspector_width")
                        SpinBox {
                            Accessible.name: qsTr("Inspector width in pixels")
                            from: 300
                            to: 800
                            value: settings.app.inspectorWidth
                            editable: true
                            onValueModified: settings.app.resizeInspector(value)
                        }
                    }

                    // Keyboard ---------------------------------------------
                    SectionTitle {
                        detail: qsTr("Esc cancels · a sequence already in use is refused")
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
                    SettingRow {
                        visible: settings.sectionShown("network") && settings.shows("network.openstreetmap")
                        title: qsTr("Offline maps")
                        StudioButton { text: qsTr("Manage maps"); onClicked: settings.show("data") }
                    }
                    SectionTitle {
                        detail: qsTr("Missing roads can download automatically when online. Street tiles require a separate request.")
                        section: "network"
                        onReset: settings.call("set", "settings.reset", {section: "network"})
                    }

                    SettingRow {
                        detail: qsTr("No downloads · local roads still measure.")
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
                        detail: qsTr("Download demo road networks and fetch roads around your places from Overpass.")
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

                    // Data -------------------------------------------------
                    SectionTitle {
                        section: "data"
                    }

                    SettingRow {
                        detail: (Qt.platform.os === "wasm" ? "/data/state" : settings.app.dataDir) + (settings.service
                                ? " · " + settings.bytes(settings.service.storage.data.bytes)
                                  + " · " + qsTr("database %1 · artifacts %2").arg(settings.bytes(settings.service.storage.database_bytes)).arg(settings.bytes(settings.service.storage.artifacts.bytes))
                                : "")
                        source: settings.about.data_dir_option ? qsTr("Set with --data-dir") : qsTr("Default")
                        title: qsTr("Data folder")
                        visible: settings.sectionShown("data") && settings.shows("data_dir")

                        StudioButton {
                            kind: "secondary"
                            visible: Qt.platform.os !== "wasm"
                            text: qsTr("Show folder")
                            onClicked: Qt.openUrlExternally("file://" + settings.app.dataDir)
                        }
                    }

                    MapStorage {
                        app: settings.app
                        onInventoryChanged: if (inventory) settings.call("get", "settings.get", {})
                        visible: settings.sectionShown("data") && settings.shows("roads_cache")
                    }

                    // Connections ------------------------------------------
                    SectionTitle {
                        section: "connections"
                        onReset: {
                            settings.app.enableHermes(settings.project.projectId, false)
                            settings.app.resetSetting("connections")
                            gatewayRow.useLocal()
                        }
                    }

                    SettingRow {
                        title: qsTr("New sessions")
                        visible: Qt.platform.os !== "wasm" && settings.sectionShown("connections") && settings.shows("pi")
                        detail: qsTr("Existing conversations stay with their original harness.")
                        source: defaultOwner.currentIndex === 1 ? "user" : "default"
                        onReset: settings.app.preferPi(false)
                        HarnessPicker {
                            id: defaultOwner
                            currentIndex: Array.from(settings.app.userSettings).includes("prefer_pi") ? 1 : 0
                            Accessible.name: qsTr("Harness for new sessions")
                            onActivated: index => settings.app.preferPi(index === 1)
                        }
                    }
                    SettingRow {
                        title: Qt.platform.os === "wasm" ? qsTr("Pi · container") : qsTr("Pi · this computer")
                        visible: settings.sectionShown("connections") && settings.shows("pi")
                        detail: (settings.app.piDetail ? settings.app.piDetail + "\n" : "")
                            + (Qt.platform.os === "wasm" ? qsTr("Pi stores the key in the workspace volume. Its tools can change files across the container.")
                               : qsTr("Pi stores the key. Its tools run as your account and can change files outside the directory."))
                        ColumnLayout {
                            enabled: !settings.app.piBusy
                            Layout.preferredWidth: 260
                            TextField {
                                id: piProvider
                                Layout.fillWidth: true
                                text: "openai"
                                placeholderText: qsTr("Provider ID, e.g. anthropic")
                                Accessible.name: qsTr("Pi provider ID")
                                onTextEdited: piKey.clear()
                            }
                            TextField {
                                id: piKey
                                Layout.fillWidth: true
                                echoMode: TextInput.Password
                                placeholderText: qsTr("API key")
                                Accessible.name: qsTr("Pi API key")
                                onVisibleChanged: if (!visible) clear()
                                onAccepted: if (piSave.enabled) piSave.clicked()
                            }
                            RowLayout {
                                StudioButton {
                                    id: piSave
                                    enabled: !!piProvider.text.trim() && !!piKey.text
                                    text: qsTr("Save key")
                                    onClicked: { settings.app.configurePi(piProvider.text.trim(), piKey.text, false); piKey.clear() }
                                }
                                StudioButton {
                                    enabled: !!piProvider.text.trim()
                                    text: qsTr("Sign out")
                                    onClicked: { piKey.clear(); settings.app.configurePi(piProvider.text.trim(), "", true) }
                                }
                            }
                        }
                    }
                    SettingRow {
                        id: piResume
                        title: qsTr("Resume Pi")
                        visible: settings.sectionShown("connections") && settings.shows("pi")
                        readonly property bool automatic: Array.from(settings.app.userSettings).includes("pi:" + settings.project.projectId)
                        source: automatic ? "user" : "default"
                        onReset: settings.app.resumePi(settings.project.projectId, false)
                        detail: settings.project.projectId ? qsTr("Automatically resume Pi for %1.").arg(settings.project.projectName) : qsTr("Choose a directory first.")
                        Toggle {
                            enabled: !!settings.project.projectId
                            checked: piResume.automatic
                            Accessible.name: qsTr("Resume Pi automatically")
                            onClicked: settings.app.resumePi(settings.project.projectId, !piResume.automatic)
                        }
                    }
                    SettingRow {
                        id: gatewayRow
                        title: qsTr("Gateway address")
                        source: settings.app.gatewayHost ? "user" : "default"
                        visible: settings.sectionShown("connections") && settings.shows("hermes")
                        detail: settings.app.gatewayDetail || (settings.app.gatewayHost === "legacy"
                            ? qsTr("This directory used an SSH connection, which Studio no longer supports. Enter the gateway's address.")
                            : qsTr("Leave blank to find Hermes on this computer. Solves always run here."))
                        readonly property var discovery: JSON.parse(settings.app.gatewayMethods || "{}")
                        readonly property bool signing: !!discovery.address && discovery.address === gatewayAddress.text.trim()
                        readonly property bool password: signing && !!discovery.methods[provider.currentIndex]?.password
                        function useLocal() {
                            gatewayAddress.clear()
                            settings.app.chooseGateway("", "", "", "", false)
                        }
                        function submit() {
                            if (settings.app.gatewayBusy) return
                            settings.app.chooseGateway(gatewayAddress.text.trim(), signing ? provider.currentValue : "",
                                password ? username.text : "", signing ? credential.text : "", signing && rememberLogin.checked)
                            credential.clear()
                        }
                        onReset: useLocal()
                        Connections {
                            target: settings.app
                            function onGatewayMethodsChanged() {
                                if (settings.app.gatewayMethods) gatewayAddress.text = JSON.parse(settings.app.gatewayMethods).address
                                else username.clear()
                            }
                        }
                        ColumnLayout {
                            enabled: !settings.app.gatewayBusy
                            Layout.preferredWidth: 260
                            TextField {
                                id: gatewayAddress
                                Layout.fillWidth: true
                                Accessible.name: gatewayRow.title
                                placeholderText: qsTr("This computer")
                                text: settings.app.gatewayHost === "legacy" ? "" : settings.app.gatewayHost
                                onTextEdited: {
                                    credential.clear()
                                    username.clear()
                                    rememberLogin.checked = false
                                    if (/[?#]/.test(text)) text = text.split(/[?#]/)[0]
                                    if (text.includes("@")) clear()
                                }
                                onAccepted: gatewayRow.submit()
                            }
                            ComboBox {
                                id: provider
                                Layout.fillWidth: true
                                visible: gatewayRow.signing && count > 1
                                model: gatewayRow.discovery.methods ?? []
                                textRole: "name"
                                valueRole: "name"
                                onActivated: credential.clear()
                            }
                            TextField {
                                id: username
                                Layout.fillWidth: true
                                visible: gatewayRow.password
                                placeholderText: qsTr("Username")
                                Accessible.name: placeholderText
                                onAccepted: credential.forceActiveFocus()
                            }
                            TextField {
                                id: credential
                                Layout.fillWidth: true
                                visible: gatewayRow.signing
                                placeholderText: gatewayRow.password ? qsTr("Password") : qsTr("Session token")
                                Accessible.name: placeholderText
                                echoMode: TextInput.Password
                                inputMethodHints: Qt.ImhHiddenText | Qt.ImhSensitiveData | Qt.ImhNoPredictiveText
                                onVisibleChanged: if (!visible) clear()
                                onAccepted: gatewayRow.submit()
                            }
                            CheckBox {
                                id: rememberLogin
                                visible: gatewayRow.signing
                                text: qsTr("Remember me")
                            }
                            StudioButton {
                                text: gatewayRow.signing ? qsTr("Sign in") : qsTr("Connect")
                                onClicked: gatewayRow.submit()
                            }
                            StudioButton {
                                visible: settings.app.gatewayRemembered && gatewayAddress.text.trim() === settings.app.gatewayHost
                                kind: "secondary"
                                text: qsTr("Forget saved sign-in")
                                onClicked: {
                                    rememberLogin.checked = false
                                    settings.app.forgetGateway()
                                }
                            }
                        }
                    }

                    SettingRow {
                        id: approvalRow
                        readonly property bool connected: !settings.approvalChat.pi && settings.approvalChat.backendState === "ready"
                        title: qsTr("Command approvals")
                        visible: settings.sectionShown("connections") && settings.shows("approvals")
                        detail: connected ? qsTr("All chats on %1").arg(settings.approvalChat.backendDetail)
                                          : qsTr("Open a Hermes chat to change its profile’s approval mode.")
                        StudioButton {
                            id: approvalChoice
                            enabled: approvalRow.connected
                            text: enabled ? settings.approvalChat.approvalMode + " ▾" : qsTr("Not connected")
                            onClicked: settings.editApprovals()
                        }
                    }

                    SettingRow {
                        readonly property bool automatic: Array.from(settings.app.userSettings).includes("hermes:" + settings.project.projectId)
                        id: hermesRow
                        source: automatic ? "user" : "default"
                        onReset: settings.app.enableHermes(settings.project.projectId, false)
                        detail: !settings.project.projectId ? qsTr("Choose a directory first.")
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
                        detail: qsTr("Mona Sans, JetBrains Mono and STIX Two Math under the SIL Open Font License; Lucide icons under the ISC license.")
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
