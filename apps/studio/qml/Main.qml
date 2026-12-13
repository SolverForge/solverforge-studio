pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import ai.solverforge.studio

// PLAN §8: quiet conversation, precise instruments. Graphite surfaces, one
// accent, square structural panels, one-pixel separators, 4px spacing.
ApplicationWindow {
    id: root

    property string section: "projects"
    readonly property bool hasProject: controller.projectPath !== ""

    property var projects: []
    property string listError: ""
    property int listGeneration: 0
    property bool selectingSession: false
    readonly property bool autoConnect: hasProject && controller.userSettings.includes("hermes:" + controller.projectId)
    function projectTitle(name: string, id: string): string {
        return id === controller.projectId && controller.dispatchCase ? qsTr("Van loading · %1").arg(name) : name
    }
    function refreshProjects() {
        controller.workbench("projects:" + (++listGeneration), "project.list", "{}")
    }
    function selectProject(project: var) {
        selectingSession = section === "sessions"
        controller.selectFolder(project.data_dir)
    }
    function syncConnection() {
        if (autoConnect)
            conversation.connectBackend(controller.dataDir, controller.projectId, controller.projectPath)
        else
            conversation.disconnectBackend()
    }
    onAutoConnectChanged: Qt.callLater(syncConnection)
    onSectionChanged: if (section === "projects") refreshProjects()

    color: Theme.canvas
    font.family: controller.bodyFamily

    background: Item {
        Image {
            anchors.fill: parent
            asynchronous: true
            fillMode: Image.PreserveAspectCrop
            source: "../assets/wallpaper/serio.jpg"
        }

        Rectangle {
            anchors.fill: parent
            color: Theme.canvas
            opacity: Theme.veil
        }
    }
    font.pixelSize: Theme.sizeUi
    height: 900
    minimumHeight: 600
    minimumWidth: 960
    title: hasProject ? qsTr("%1 — SolverForge Studio").arg(controller.projectName)
                      : qsTr("SolverForge Studio")
    visible: true
    width: 1440

    function sendDraft() {
        if (conversation.backendState !== "ready" || composer.text.trim() === "")
            return
        conversation.send(composer.text)
        composer.clear()
        transcript.following = true
    }

    Conversation {
        id: conversation
    }

    AppController {
        id: controller

        onProjectIdChanged: {
            conversation.disconnectBackend()
            composer.clear()
            root.besideOpen = false
            Qt.callLater(root.syncConnection)
        }
        onProjectLoaded: success => {
            if (success) {
                root.refreshProjects()
                root.section = root.selectingSession ? "sessions" : dispatchCase ? "dispatch" : "models"
            }
            root.selectingSession = false
        }
        onWorkbenchReply: (tag, text) => {
            if (tag !== "projects:" + root.listGeneration) return
            const reply = JSON.parse(text)
            root.listError = reply.ok ? "" : reply.error
            if (reply.ok) root.projects = reply.projects
        }
        Component.onCompleted: { controller.initialize(); root.refreshProjects() }
    }

    FolderDialog {
        id: folder

        title: qsTr("Add project folder")
        onAccepted: controller.openProject(selectedFolder)
    }

    // Carries out a palette entry: a destination, a command, or a
    // Workbench model, dataset or run opened in the Models view.
    /// Whether the Workbench is open beside the conversation.
    property bool besideOpen: false
    /// Opens the Workbench beside the chat, on a run when one is named.
    function openBeside(model: string, run: string) {
        if (!root.hasProject) { root.section = "projects"; return }
        if (root.section !== "sessions")
            root.section = "sessions"
        root.besideOpen = true
        if (model === "")
            return
        const view = beside.item as WorkbenchView
        view.openModel(model)
        if (run !== "")
            view.openRun(run)
    }
    function go(action: var) {
        switch (action.kind) {
        case "beside": root.openBeside("", ""); break
        case "section": root.section = action.section; break
        case "open": folder.open(); break
        case "project": root.selectProject(action.project); break
        case "dispatch": controller.tryDispatch(); break
        case "settings": root.openSettings(action.section ?? "appearance"); break
        case "rail": controller.collapseRail(!controller.railCollapsed); break
        case "model":
        case "dataset":
        case "run":
        {
            root.section = "models"
            const view = workbench.item as WorkbenchView
            view.openModel(action.model)
            if (action.kind === "dataset")
                view.showDataset(action.dataset)
            if (action.kind === "run")
                view.openRun(action.run)
            break
        }
        }
    }

    /// The user's key sequences by action (Settings → Keyboard).
    readonly property var keymap: JSON.parse(controller.keymap || "{}")
    function keys(action: string): var {
        return root.keymap[action] ?? []
    }
    /// An action's first sequence as this platform writes it.
    function keyLabel(action: string): string {
        return Theme.keyText(root.keys(action)[0] ?? "")
    }
    function openSettings(page: string) {
        root.section = "settings"
        const view = settingsView.item as SettingsView
        view.show(page)
    }

    Binding {
        target: Theme
        property: "density"
        value: controller.density === "compact" ? 0.75 : 1
    }

    Shortcut {
        sequences: root.keys("palette.open")
        onActivated: palette.open()
    }
    Shortcut {
        sequences: root.keys("settings.open")
        onActivated: root.openSettings((settingsView.item as SettingsView)?.current ?? "appearance")
    }
    Shortcut {
        sequences: root.keys("settings.keyboard")
        onActivated: root.openSettings("keyboard")
    }
    Shortcut {
        sequences: root.keys("project.open")
        onActivated: folder.open()
    }

    CommandPalette {
        id: palette

        controller: controller
        parent: Overlay.overlay
        commands: {
            const place = (key, title, icon) => ({title: title, group: qsTr("Go to"), detail: "", icon: icon,
                                                  action: {kind: "section", section: key}})
            const command = (kind, title, icon, detail) => ({title: title, group: qsTr("Command"), detail: detail ?? "",
                                                             icon: icon, action: {kind: kind}})
            const setting = (page, title, icon) => ({title: title, group: qsTr("Settings"), detail: "", icon: icon,
                                                     action: {kind: "settings", section: page}})
            let entries = [place("sessions", qsTr("Sessions"), "messages-square"),
                           place("projects", qsTr("Projects"), "folder")]
            if (controller.dispatchCase)
                entries.push(place("dispatch", qsTr("Load analysis"), "box"))
            if (root.hasProject)
                entries = entries.concat([place("models", qsTr("Models"), "shapes"),
                                          place("datasets", qsTr("Datasets"), "database"),
                                          place("profiles", qsTr("Profiles"), "sliders-horizontal"),
                                          place("runs", qsTr("Runs"), "activity"),
                                          place("experiments", qsTr("Experiments"), "flask-conical"),
                                          place("artifacts", qsTr("Artifacts"), "archive")])
            for (const project of root.projects)
                entries.push({title: root.projectTitle(project.name, project.id), group: qsTr("Projects"), detail: project.data_dir,
                              icon: "folder", action: {kind: "project", project: project}})
            return entries.concat([
                command("open", qsTr("Add project folder…"), "folder", root.keyLabel("project.open")),
                command("dispatch", qsTr("Try the van loading example"), "box"),
                command("beside", qsTr("Open models beside the chat"), "panel-left-open"),
                command("rail", controller.railCollapsed ? qsTr("Expand sidebar") : qsTr("Collapse sidebar"),
                        controller.railCollapsed ? "panel-left-open" : "panel-left-close", root.keyLabel("sidebar.toggle")),
                Object.assign(setting("appearance", qsTr("Settings"), "settings"), {group: qsTr("Go to"), detail: root.keyLabel("settings.open")}),
                setting("appearance", qsTr("Appearance"), "palette"),
                Object.assign(setting("keyboard", qsTr("Keyboard shortcuts"), "keyboard"), {detail: root.keyLabel("settings.keyboard")}),
                setting("network", qsTr("Network"), "globe"),
                setting("data", qsTr("Data"), "hard-drive"),
                setting("connections", qsTr("Connections"), "plug"),
                setting("about", qsTr("About"), "info")
            ])
        }
        onActivated: action => root.go(action)
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        RowLayout {
            Layout.fillHeight: true
            Layout.fillWidth: true
            spacing: 0

            // Left rail: Sessions and Projects; project destinations below.
            // The only sidebar; it collapses to its icons (sidebar.toggle).
            Rectangle {
                id: rail

                readonly property bool collapsed: controller.railCollapsed

                Layout.fillHeight: true
                Layout.preferredWidth: collapsed ? 56 : 248
                clip: true
                color: "transparent"

                // Frosted glass: a blurred copy of the wallpaper, laid out
                // exactly as the window's, under a thin graphite wash.
                Image {
                    fillMode: Image.PreserveAspectCrop
                    height: root.contentItem.height
                    source: "../assets/wallpaper/serio-frost.jpg"
                    width: root.contentItem.width
                }

                Rectangle {
                    anchors.fill: parent
                    color: Theme.rail
                    opacity: Theme.glass
                }

                // A hairline of light on the glass edge.
                Rectangle {
                    anchors.right: parent.right
                    color: Qt.rgba(1, 1, 1, 0.07)
                    height: parent.height
                    width: 1
                }

                Behavior on Layout.preferredWidth {
                    NumberAnimation { duration: 140; easing.type: Easing.OutCubic }
                }

                Shortcut {
                    sequences: root.keys("sidebar.toggle")
                    onActivated: controller.collapseRail(!rail.collapsed)
                }

                ColumnLayout {
                    anchors.fill: parent
                    spacing: 0

                    Item {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 56

                        Image {
                            Accessible.name: qsTr("SolverForge Studio")
                            Accessible.role: Accessible.Graphic
                            anchors.centerIn: parent
                            fillMode: Image.PreserveAspectFit
                            height: 28
                            mipmap: true
                            source: "../assets/brand/symbol-dark.svg"
                            sourceSize.height: 56
                            visible: rail.collapsed
                            width: 28
                        }

                        Image {
                            id: lockup

                            visible: !rail.collapsed
                            Accessible.name: qsTr("SolverForge")
                            Accessible.role: Accessible.Graphic
                            anchors.left: parent.left
                            anchors.leftMargin: Theme.space(2)
                            anchors.verticalCenter: parent.verticalCenter
                            fillMode: Image.PreserveAspectFit
                            height: 40
                            mipmap: true
                            source: "../assets/brand/horizontal-dark.svg"
                            sourceSize.height: 80
                            width: 160
                        }

                        Text {
                            anchors.baseline: lockup.verticalCenter
                            anchors.baselineOffset: 5
                            anchors.left: lockup.right
                            anchors.leftMargin: -Theme.space(5)
                            color: Theme.muted
                            font.pixelSize: Theme.sizeUi
                            text: qsTr("Studio")
                            visible: !rail.collapsed
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 1
                        color: Theme.separator
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.margins: Theme.space(3)
                        spacing: 2

                        NavItem {
                            Layout.fillWidth: true
                            collapsed: rail.collapsed
                            detail: root.keyLabel("palette.open")
                            iconName: "search"
                            text: qsTr("Search")
                            onClicked: palette.open()
                        }

                        NavItem {
                            Layout.fillWidth: true
                            collapsed: rail.collapsed
                            iconName: "messages-square"
                            selected: root.section === "sessions"
                            text: qsTr("Sessions")
                            onClicked: root.section = "sessions"
                        }

                        NavItem {
                            Layout.fillWidth: true
                            collapsed: rail.collapsed
                            iconName: "folder"
                            selected: root.section === "projects"
                            text: qsTr("Projects")
                            onClicked: root.section = "projects"
                        }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.space(3)
                        Layout.rightMargin: Theme.space(3)
                        spacing: 2
                        visible: root.hasProject

                        Text {
                            Layout.bottomMargin: Theme.space(1)
                            Layout.fillWidth: true
                            Layout.leftMargin: Theme.space(3)
                            Layout.topMargin: Theme.space(3)
                            color: Theme.faint
                            elide: Text.ElideRight
                            font.capitalization: Font.AllUppercase
                            font.letterSpacing: 1.4
                            font.pixelSize: 11
                            font.weight: Font.DemiBold
                            text: root.projectTitle(controller.projectName, controller.projectId)
                            visible: !rail.collapsed
                        }

                        Rectangle {
                            Layout.bottomMargin: Theme.space(2)
                            Layout.fillWidth: true
                            Layout.preferredHeight: 1
                            Layout.topMargin: Theme.space(2)
                            color: Theme.separator
                            visible: rail.collapsed
                        }

                        NavItem {
                            Layout.fillWidth: true
                            collapsed: rail.collapsed
                            iconName: "box"
                            visible: controller.dispatchCase
                            selected: root.section === "dispatch"
                            text: qsTr("Load analysis")
                            onClicked: root.section = "dispatch"
                        }
                        Repeater {
                            model: [
                                { key: "models", label: qsTr("Models"), icon: "shapes" },
                                { key: "datasets", label: qsTr("Datasets"), icon: "database" },
                                { key: "profiles", label: qsTr("Profiles"), icon: "sliders-horizontal" },
                                { key: "runs", label: qsTr("Runs"), icon: "activity" },
                                { key: "experiments", label: qsTr("Experiments"), icon: "flask-conical" },
                                { key: "artifacts", label: qsTr("Artifacts"), icon: "archive" }
                            ]

                            delegate: NavItem {
                                required property var modelData

                                Layout.fillWidth: true
                                collapsed: rail.collapsed
                                iconName: modelData.icon
                                selected: root.section === modelData.key
                                text: modelData.label
                                onClicked: root.section = modelData.key
                            }
                        }
                    }

                    Item {
                        Layout.fillHeight: true
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 1
                        color: Theme.separator
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.margins: Theme.space(3)
                        spacing: 2

                        NavItem {
                            Layout.fillWidth: true
                            collapsed: rail.collapsed
                            detail: root.keyLabel("settings.open")
                            iconName: "settings"
                            selected: root.section === "settings"
                            text: qsTr("Settings")
                            onClicked: root.openSettings("appearance")
                        }

                        NavItem {
                            Layout.fillWidth: true
                            collapsed: rail.collapsed
                            iconName: rail.collapsed ? "panel-left-open" : "panel-left-close"
                            text: rail.collapsed ? qsTr("Expand sidebar") : qsTr("Collapse sidebar")
                            detail: root.keyLabel("sidebar.toggle")
                            onClicked: controller.collapseRail(!rail.collapsed)
                        }
                    }
                }
            }

            Rectangle {
                Layout.fillHeight: true
                Layout.preferredWidth: 1
                color: Theme.separator
            }

            // Center: header, conversation and the anchored composer.
            ColumnLayout {
                Layout.fillHeight: true
                Layout.fillWidth: true
                spacing: 0

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 56
                    color: "transparent"
                    visible: root.hasProject

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: Theme.space(6)
                        anchors.rightMargin: Theme.space(6)
                        spacing: Theme.space(3)

                        Text {
                            Accessible.role: Accessible.Heading
                            color: Theme.text
                            font.pixelSize: Theme.sizeTitle
                            font.weight: Font.DemiBold
                            text: root.projectTitle(controller.projectName, controller.projectId)
                        }

                        Rectangle {
                            Layout.preferredHeight: 22
                            Layout.preferredWidth: revision.implicitWidth + Theme.space(4)
                            border.color: Theme.separator
                            border.width: 1
                            color: Theme.surface
                            radius: Theme.radius
                            visible: controller.projectRevision !== ""

                            Text {
                                id: revision

                                Accessible.name: qsTr("Revision %1").arg(controller.projectRevision)
                                anchors.centerIn: parent
                                color: Theme.muted
                                font.family: controller.monoFamily
                                font.pixelSize: Theme.sizeMeta
                                text: controller.projectRevision.slice(0, 12)
                            }
                        }

                        Text {
                            color: Theme.faint
                            font.pixelSize: Theme.sizeMeta
                            text: controller.projectFiles === 1 ? qsTr("1 formulation file")
                                                                : qsTr("%1 formulation files").arg(controller.projectFiles)
                        }

                        Item {
                            Layout.fillWidth: true
                        }

                    }

                    Rectangle {
                        anchors.bottom: parent.bottom
                        color: Theme.separator
                        height: 1
                        width: parent.width
                    }
                }

                Item {
                    Layout.fillHeight: true
                    Layout.fillWidth: true

                    ColumnLayout {
                        anchors.fill: parent
                        anchors.margins: Theme.space(6)
                        visible: root.section === "projects" || (!root.hasProject && root.section !== "settings")
                        spacing: Theme.space(3)
                        Heading { text: root.section === "sessions" ? qsTr("Sessions") : qsTr("Projects") }
                        Caption { text: qsTr("A project keeps a folder’s formulation and revision history together.") }
                        Caption { text: qsTr("A session is a conversation with Hermes about one project. Select a project to resume it.") }
                        RowLayout {
                            StudioButton { text: qsTr("Add folder…"); onClicked: folder.open() }
                            StudioButton { kind: "secondary"; text: qsTr("Try the van loading example"); onClicked: controller.tryDispatch() }
                        }
                        Caption { text: qsTr("Example: two vans hold 100 crates each. Find the overload and test a different assignment.") }
                        Caption { visible: text !== ""; text: controller.projectStatus || root.listError; color: Theme.coral }
                        ListView {
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            clip: true
                            spacing: Theme.space(2)
                            model: root.projects
                            delegate: RowLayout {
                                id: projectRow
                                required property var modelData
                                width: ListView.view.width
                                StudioButton {
                                    kind: "secondary"
                                    text: root.projectTitle(projectRow.modelData.name, projectRow.modelData.id)
                                    onClicked: root.selectProject(projectRow.modelData)
                                }
                                Caption { Layout.fillWidth: true; elide: Text.ElideMiddle; text: projectRow.modelData.data_dir }
                                Meta { visible: controller.projectId === projectRow.modelData.id; text: qsTr("Current") }
                            }
                        }
                    }

                    // The conversation, once a project is open.
                    ListView {
                        id: transcript

                        anchors.bottom: parent.bottom
                        anchors.left: parent.left
                        anchors.right: beside.active ? besideRule.left : parent.right
                        anchors.top: parent.top
                        anchors.topMargin: Theme.space(4)
                        Accessible.name: qsTr("Conversation")
                        Accessible.role: Accessible.List
                        bottomMargin: Theme.space(4)
                        clip: true
                        model: conversation
                        spacing: Theme.space(4)
                        visible: root.hasProject && count > 0 && root.section === "sessions" && !workbench.active

                        // Follow new text only while the reader is at the end.
                        property bool following: true
                        onMovementEnded: following = atYEnd
                        onCountChanged: if (following) Qt.callLater(positionViewAtEnd)
                        onContentHeightChanged: if (following) Qt.callLater(positionViewAtEnd)

                        delegate: Item {
                            id: entry

                            required property string kind
                            required property string text
                            required property bool streaming
                            // Runs the reply names as ::solverforge-studio{run="…"}
                            // directives (or the form earlier conversations used):
                            // drawn as cards once the reply is complete, untrusted
                            // ids dropped rather than guessed.
                            readonly property var runs: {
                                if (kind === "user" || streaming)
                                    return []
                                const found = []
                                const directive = /::solverforge-(?:studio|workbench)\{([^}]*)\}/g
                                for (let m = directive.exec(text); m !== null; m = directive.exec(text)) {
                                    const attr = /\b(?:run|id)="([^"]*)"/.exec(m[1])
                                    if (attr && /^(?:[0-9a-f]{12}|run-[0-9a-f]{32})$/.test(attr[1]) && !found.includes(attr[1]))
                                        found.push(attr[1])
                                }
                                return found
                            }
                            readonly property string shown: kind === "user" ? text
                                : text.replace(/::solverforge-(?:studio|workbench)\{[^}]*\}\n?/g, "").trim()

                            height: bubble.height
                            width: ListView.view.width

                            Rectangle {
                                id: bubble

                                readonly property bool mine: entry.kind === "user"

                                anchors.horizontalCenter: parent.horizontalCenter
                                border.color: entry.kind === "notice" ? Theme.separator : "transparent"
                                border.width: 1
                                color: mine ? Theme.raised : "transparent"
                                height: cards.y + cards.implicitHeight + (mine || entry.kind === "notice" ? Theme.space(3) : 0)
                                radius: Theme.radius
                                width: Math.min(880, entry.width - Theme.space(12))

                                Text {
                                    id: who

                                    anchors.left: parent.left
                                    anchors.leftMargin: bubble.mine ? Theme.space(4) : 0
                                    anchors.top: parent.top
                                    anchors.topMargin: bubble.mine ? Theme.space(2) : 0
                                    color: Theme.faint
                                    font.pixelSize: Theme.sizeMeta
                                    font.weight: Font.Medium
                                    text: entry.kind === "user" ? qsTr("You")
                                          : entry.kind === "notice" ? "" : qsTr("Hermes")
                                    visible: text !== ""
                                }

                                TextEdit {
                                    id: body

                                    anchors.left: parent.left
                                    anchors.leftMargin: bubble.mine || entry.kind === "notice" ? Theme.space(4) : 0
                                    anchors.right: parent.right
                                    anchors.rightMargin: anchors.leftMargin
                                    anchors.top: who.visible ? who.bottom : parent.top
                                    anchors.topMargin: who.visible ? Theme.space(1) : Theme.space(2)
                                    Accessible.name: entry.text
                                    color: entry.kind === "notice" ? Theme.muted : Theme.text
                                    font.pixelSize: entry.kind === "notice" ? Theme.sizeUi : Theme.sizeBody
                                    readOnly: true
                                    selectByMouse: true
                                    selectedTextColor: Theme.mintInk
                                    selectionColor: Theme.mint
                                    text: entry.shown + (entry.streaming ? " ▍" : "")
                                    textFormat: TextEdit.PlainText
                                    wrapMode: TextEdit.Wrap
                                }

                                ColumnLayout {
                                    id: cards

                                    anchors.left: body.left
                                    anchors.right: body.right
                                    anchors.top: body.bottom
                                    anchors.topMargin: entry.runs.length > 0 ? Theme.space(2) : 0
                                    spacing: Theme.space(2)

                                    Repeater {
                                        model: entry.runs
                                        delegate: RunCard {
                                            required property string modelData
                                            app: controller
                                            runId: modelData
                                            onOpen: (model, run) => root.go({kind: "run", model: model, run: run})
                                            onOpenBeside: (model, run) => root.openBeside(model, run)
                                        }
                                    }
                                }
                            }
                        }
                    }

                    Loader {
                        id: settingsView

                        anchors.fill: parent
                        // Kept once opened, so a page and its search survive
                        // a visit elsewhere.
                        active: root.section === "settings" || item !== null
                        visible: root.section === "settings"
                        sourceComponent: SettingsView { app: controller; conversation: conversation }
                    }
                    DispatchView {
                        anchors.fill: parent
                        app: controller
                        visible: root.section === "dispatch" && controller.dispatchCase
                    }
                    Loader {
                        id: workbench

                        anchors.fill: parent
                        // Models, Datasets, Profiles and Runs are places in one view.
                        active: ["models", "datasets", "profiles", "runs"].includes(root.section)
                        visible: active
                        sourceComponent: WorkbenchView { app: controller; place: root.section; onNavigate: section => root.section = section }
                    }
                    // The Workbench open beside the conversation: the chat stays
                    // on the left, models, datasets and runs on the right.
                    Rectangle {
                        id: besideRule

                        anchors.bottom: parent.bottom
                        anchors.right: beside.left
                        anchors.top: parent.top
                        color: Theme.separator
                        visible: beside.active
                        width: 1
                    }
                    Loader {
                        id: beside

                        anchors.bottom: parent.bottom
                        anchors.right: parent.right
                        anchors.top: parent.top
                        active: root.besideOpen && root.hasProject && !workbench.active && root.section === "sessions"
                        visible: active
                        width: Math.round(parent.width * 0.52)
                        sourceComponent: WorkbenchView {
                            app: controller
                            place: "models"
                            onNavigate: section => { root.besideOpen = false; root.section = section }
                        }
                    }
                    StudioButton {
                        anchors.bottom: beside.bottom
                        anchors.bottomMargin: Theme.space(2)
                        anchors.right: beside.right
                        anchors.rightMargin: Theme.space(2)
                        visible: beside.active
                        kind: "quiet"
                        text: qsTr("Close")
                        Accessible.name: qsTr("Close the models beside the chat")
                        onClicked: root.besideOpen = false
                    }
                    // Project open, no turns yet.
                    Column {
                        anchors.centerIn: parent
                        spacing: Theme.space(2)
                        visible: root.hasProject && transcript.count === 0 && root.section === "sessions" && !workbench.active

                        Text {
                            anchors.horizontalCenter: parent.horizontalCenter
                            color: Theme.muted
                            font.pixelSize: Theme.sizeBody
                            text: qsTr("A session is a conversation with Hermes about this project.")
                        }

                        Text {
                            anchors.horizontalCenter: parent.horizontalCenter
                            color: controller.projectStatus === "" ? Theme.faint : Theme.coral
                            font.pixelSize: Theme.sizeMeta
                            text: controller.projectStatus !== "" ? controller.projectStatus
                                  : conversation.backendState === "ready"
                                    ? qsTr("Connected to %1.").arg(conversation.backendDetail)
                                    : qsTr("Choose Hermes in Settings → Connections. Solves work offline.")
                        }
                    }
                }

                // A pending approval from the gateway: allow once or deny.
                Rectangle {
                    Layout.alignment: Qt.AlignHCenter
                    Layout.bottomMargin: Theme.space(2)
                    Layout.fillWidth: true
                    Layout.leftMargin: Theme.space(6)
                    Layout.maximumWidth: 960
                    Layout.preferredHeight: 52
                    Layout.rightMargin: Theme.space(6)
                    Accessible.name: qsTr("Approval requested: %1").arg(conversation.pendingApproval)
                    border.color: Theme.amber
                    border.width: 1
                    color: Theme.surface
                    radius: Theme.radius
                    visible: conversation.pendingApproval !== "" && root.section !== "settings"

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: Theme.space(4)
                        anchors.rightMargin: Theme.space(2)
                        spacing: Theme.space(2)

                        Text {
                            Layout.fillWidth: true
                            color: Theme.text
                            elide: Text.ElideRight
                            font.pixelSize: Theme.sizeUi
                            text: qsTr("Approval needed · %1").arg(conversation.pendingApproval)
                        }

                        StudioButton {
                            kind: "secondary"
                            text: qsTr("Deny")
                            onClicked: conversation.respond("deny")
                        }

                        StudioButton {
                            kind: "primary"
                            text: qsTr("Allow once")
                            onClicked: conversation.respond("once")
                        }
                    }
                }

                // Anchored multiline composer.
                Rectangle {
                    Layout.bottomMargin: Theme.space(4)
                    Layout.fillWidth: true
                    Layout.leftMargin: Theme.space(6)
                    Layout.maximumWidth: 960
                    Layout.alignment: Qt.AlignHCenter
                    Layout.preferredHeight: Math.max(96, composer.implicitHeight + 52)
                    Layout.rightMargin: Theme.space(6)
                    visible: root.hasProject && root.section === "sessions" && conversation.backendState === "ready"
                    border.color: composer.activeFocus ? Theme.mint : Theme.separator
                    border.width: 1
                    color: Theme.surface
                    radius: Theme.radius

                    TextArea {
                        id: composer

                        anchors.bottom: send.top
                        anchors.left: parent.left
                        anchors.margins: Theme.space(3)
                        anchors.right: parent.right
                        anchors.top: parent.top
                        Accessible.name: qsTr("Message")
                        background: null
                        color: Theme.text
                        font.pixelSize: Theme.sizeBody
                        enabled: conversation.backendState === "ready"
                        placeholderText: enabled ? qsTr("Ask about the model, a run, or a decision…")
                                                 : qsTr("Hermes is offline")
                        Keys.onReturnPressed: event => {
                            if (event.modifiers & Qt.ShiftModifier) {
                                event.accepted = false
                            } else {
                                root.sendDraft()
                            }
                        }
                        placeholderTextColor: Theme.faint
                        selectedTextColor: Theme.mintInk
                        selectionColor: Theme.mint
                        wrapMode: TextArea.Wrap
                    }

                    Text {
                        anchors.left: parent.left
                        anchors.leftMargin: Theme.space(4)
                        anchors.verticalCenter: send.verticalCenter
                        font.pixelSize: Theme.sizeMeta
                        color: conversation.backendState === "unavailable" || conversation.backendState === "disconnected"
                               ? Theme.coral : Theme.faint
                        elide: Text.ElideRight
                        text: conversation.busy ? qsTr("Hermes is working…")
                              : conversation.backendState === "ready" ? qsTr("Enter to send · Shift+Enter for a new line")
                              : conversation.backendDetail
                        width: send.x - Theme.space(8)
                    }

                    StudioButton {
                        id: send

                        anchors.bottom: parent.bottom
                        anchors.margins: Theme.space(2)
                        anchors.right: parent.right
                        enabled: conversation.backendState === "ready" && composer.text.trim() !== ""
                        implicitHeight: 30
                        kind: "primary"
                        text: qsTr("Send")
                        onClicked: root.sendDraft()
                    }
                }
            }
        }

        // Status bar: backend, execution host, jobs (PLAN §8).
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 28
            color: Qt.rgba(Theme.rail.r, Theme.rail.g, Theme.rail.b, 0.9)

            Rectangle {
                anchors.top: parent.top
                color: Theme.separator
                height: 1
                width: parent.width
            }

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: Theme.space(4)
                anchors.rightMargin: Theme.space(4)
                spacing: Theme.space(5)

                StatusItem {
                    filled: conversation.backendState === "ready"
                    label: qsTr("Hermes")
                    tone: conversation.backendState === "ready" ? Theme.mint
                          : conversation.backendState === "connecting" ? Theme.amber
                          : conversation.backendState === "" || conversation.backendState === "offline" ? Theme.faint
                          : Theme.coral
                    value: conversation.backendState === "" ? qsTr("offline") : conversation.backendState
                                    }

                StatusItem {
                    label: qsTr("Approvals")
                    tone: conversation.approvalMode === "off" ? Theme.amber : Theme.faint
                    value: conversation.approvalMode
                    visible: conversation.backendState === "ready"
                }

                StatusItem {
                    filled: true
                    label: qsTr("Host")
                    tone: Theme.mint
                    value: controller.executionHost
                }

                // The activity chip: solves running and waiting; it opens
                // the project's runs.
                StatusItem {
                    filled: controller.activeJobs > 0
                    label: qsTr("Jobs")
                    tone: controller.activeJobs + controller.queuedJobs > 0 ? Theme.amber : Theme.faint
                    value: controller.queuedJobs > 0
                           ? qsTr("%1 solving · %2 waiting").arg(controller.activeJobs).arg(controller.queuedJobs)
                           : controller.activeJobs > 0 ? qsTr("%1 solving").arg(controller.activeJobs) : "0"
                    link: root.hasProject
                    onClicked: root.section = "runs"
                }

                Item {
                    Layout.fillWidth: true
                }

                Text {
                    Accessible.name: qsTr("Project folder")
                    Layout.maximumWidth: 640
                    color: Theme.faint
                    elide: Text.ElideMiddle
                    font.family: controller.monoFamily
                    font.pixelSize: Theme.sizeMeta
                    text: controller.projectPath
                }
            }
        }
    }
}
