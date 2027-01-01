pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Controls.impl
import QtQuick.Dialogs
import QtQuick.Layouts
import ai.solverforge.studio

// Quiet conversation, precise instruments. Graphite surfaces, one
// accent, square structural panels, one-pixel separators, 4px spacing.
ApplicationWindow {
    id: root

    // Attached tooltips share one label. Treat project and solver text as data.
    Item {
        id: tooltipOwner
        readonly property var shared: ToolTip.toolTip
        // Measure the unwrapped label independently of the popup's width.
        TextMetrics {
            id: tipSize
            font: tooltipOwner.shared.font
            text: tooltipOwner.shared.text
        }
        Component.onCompleted: {
            shared.contentWidth = Qt.binding(() => Math.min(Math.ceil(tipSize.advanceWidth) + 2, root.width * 0.6))
            shared.contentItem.textFormat = Text.PlainText
        }
    }

    property string section: "home"
    readonly property var currentSpace: workspaces.find(w => w === focused)
    readonly property Item currentAnalysis: section === "dispatch" ? currentSpace?.analysis ?? null
                                            : section === "formulation" ? currentSpace?.mathView ?? null : null
    property Item detachedAnalysis: null
    property bool shuttingDown: false
    onClosing: { shuttingDown = true; detachedAnalysis = null }
    function saveAnalysis(panel: var) {
        if (!shuttingDown && panel && panel === detachedAnalysis && panel.bookmark)
            controller.rememberAnalysis(JSON.stringify(panel.bookmark))
    }
    onDetachedAnalysisChanged: {
        if (detachedAnalysis) saveAnalysis(detachedAnalysis)
        else if (!shuttingDown) controller.rememberAnalysis("")
    }
    function detach(space: var, page: string, saved: var) {
        const panel = page === "dispatch" ? space.analysis : space.mathView
        if (!panel || (saved && (saved.id !== space.projectId || saved.revision !== space.projectRevision))) {
            controller.rememberAnalysis("")
            listError = qsTr("The saved analysis no longer matches this snapshot.")
            return
        }
        if (saved) panel.resumePoint = saved
        analysisWindow.title = (page === "dispatch" ? qsTr("Check") : qsTr("Formulation")) + " — " + space.projectName
        detachedAnalysis = panel
        if (!saved) { analysisWindow.raise(); analysisWindow.requestActivate() }
    }
    ApplicationWindow {
        id: analysisWindow
        transientParent: null
        visible: root.detachedAnalysis !== null
        width: 1200
        height: 800
        minimumWidth: 720
        minimumHeight: 480
        color: Theme.surface
        font: root.font
        palette: root.palette
        onClosing: root.detachedAnalysis = null
        header: PageHeader {
            Crumb { Layout.fillWidth: true; text: analysisWindow.title; elide: Text.ElideMiddle }
            StudioButton {
                readonly property CheckView panel: root.detachedAnalysis as CheckView
                visible: !!panel
                enabled: !!panel?.trail.length
                text: qsTr("Back")
                onClicked: panel.back()
            }
            StudioButton {
                text: qsTr("Dock analysis")
                onClicked: {
                    const item = root.detachedAnalysis
                    const space = root.workspaces.find(w => w.analysis === item || w.mathView === item)
                    root.detachedAnalysis = null
                    if (space) {
                        root.focused = space
                        root.navigate(space.analysis === item ? "dispatch" : "formulation")
                        root.raise()
                        root.requestActivate()
                    }
                }
            }
        }
    }
    property string sessionFilter: ""
    readonly property var waitingChats: chats.filter(c => c.pendingApproval || c.question)
    readonly property var workingChats: chats.filter(c => c.busy)
    property string chatMode: "hidden"
    TurnHistory { deck: globalPages; chat: root.activeChat }
    readonly property var pendingFiles: activeChat.files
    readonly property string chatTitle: activeChat.title || sessions.find(s => s.request_id === (activeChat.bindingId || activeChat.request))?.title || qsTr("Untitled conversation")
    readonly property string chatStatus: activeChat.pendingApproval || activeChat.question ? qsTr("Needs input")
        : activeChat.busy ? qsTr("Working") : activeChat.backendState !== "ready" ? backendWords(activeChat.backendState)
        : transcript.count ? qsTr("Complete") : qsTr("Ready")
    /// The conversation backend's state code in words.
    function backendWords(state: string): string {
        switch (state) {
        case "connecting": return qsTr("Connecting")
        case "ready": return qsTr("Ready")
        case "offline": case "": return qsTr("Offline")
        default: return state.charAt(0).toUpperCase() + state.slice(1)
        }
    }
    function refreshLoad(space: var) {
        if (!space?.dispatchCase || space.inspecting || !space.investigation) return
        const state = JSON.parse(space.investigation)
        if (state.dossier && !state.proposal) space.investigate("check.current", JSON.stringify({file: state.dossier.file}))
    }
    property var sourceFiles: []
    property var problems: []
    property int problemSerial: 0
    function refreshProblems() {
        controller.workbench("problem-list:" + (++problemSerial), "problem.list", "{}")
    }
    function inspectResource(kind: string, row: var, problem: var) {
        if (kind === "session") {
            if (!row) {
                resumeChat("", "", "", true, true)
                activeChat.pendingProblem = problem
                activeChat.attachProblem()
            } else {
                const session = sessions.find(s => s.request_id === row.id)
                if (session) openSession(session)
                else problemPage.failure = qsTr("Session unavailable")
            }
        } else if (kind === "formulation") {
            if (row) openSource(row.detail, row.name, null)
            else { sourceDialog.problem = problem; sourceDialog.open() }
        } else if (kind === "version") {
            openVersion(row.digest, row.file + "  ·  v" + row.version, problem)
        } else if (kind === "experiment") {
            openExperiment(row?.id ?? "", "", problem, null)
        } else if (kind === "compose" || (kind === "run" && !row)) {
            leave()
            show("runs");
            (workbench.item as WorkbenchView).begin(Object.assign({problem: problem.id}, row))
        } else {
            leave()
            show(kind + "s")
            const page = workbench.item as WorkbenchView
            page.problem = problem
            if (!row) { page.registerModel(); return }
            page.openModel(kind === "model" ? row.id : row.detail)
            if (kind === "run") page.openRun(row.id)
            else if (kind === "dataset") page.showDataset(row.id)
        }
    }
    function openVersion(digest: string, name: string, problem: var) {
        leave()
        show("artifacts")
        records.problem = problem
        records.inspectArtifact(digest, name)
    }
    function openExperiment(id: string, run: string, problem: var, seed: var) {
        leave()
        show("experiments")
        records.problem = problem
        records.openExperiment(id, run, seed)
        if (seed?.problem) records.chosen = root.problems.find(p => p.id === seed.problem) ?? null
    }
    function openProblem(id: string, tab: string) {
        leave()
        if (!id) { show("files"); return }
        const here = problemPage.record?.id === id
        if (here && tab) problemPage.show(tab)
        show("problems")
        if (!here) problemPage.request("problem.get", {problem: id})
    }

    /// Where the reader has been. Back restores the page as it was left:
    /// its record, filters, selection and scroll position.
    property var trail: []
    function leave() {
        if (["home", "settings", "dispatch", "formulation"].includes(section)) trail = trail.concat({section})
        else if (["problems", "files"].includes(section)) trail = trail.concat({section, page: (section === "files" ? filePage : problemPage).snapshot()})
        else if (records.selected) trail = trail.concat({section, page: records.snapshot()})
        else if (workbench.inCatalog && workbench.item) trail = trail.concat({section, page: (workbench.item as WorkbenchView).snapshot()})
        trail = trail.slice(-40)
    }
    readonly property bool readingSource: section === "artifacts" && !!records.title
    readonly property bool canStep: section === "dispatch" && !!currentSpace?.analysis?.trail.length
    /// The innermost page open over the section, such as a plan.
    readonly property var openPage: {
        let page = globalPages.current ?? (settingsView.visible ? (settingsView.item as SettingsView)?.openPage
                                           : workbench.visible ? (workbench.item as WorkbenchView)?.openPage : null) ?? null
        while (page?.nested?.current) page = page.nested.current
        return page
    }
    readonly property bool canGoBack: openPage ? !openPage.guarded : canStep || trail.length > 0
    function back() {
        if (!canGoBack) return
        if (openPage) { openPage.close(); return }
        if (canStep) { currentSpace.analysis.back(); return }
        if (!trail.length) return
        const was = trail[trail.length - 1]
        trail = trail.slice(0, -1)
        show(was.section)
        if (section !== was.section || !was.page) return
        if (section === "problems") problemPage.restore(was.page)
        else if (section === "files") filePage.restore(was.page)
        else if (records.selected) records.restore(was.page)
        else (workbench.item as WorkbenchView).restore(was.page)
    }
    function openSource(path: string, file: string, problem: var) {
        const space = workspaceFactory.createObject(root, {requestedFile:file, linkProblem:problem}) as AppController
        space.selectFolder(path)
    }
    function showSource(space: var, file: string, problem: var) {
        if (!space.mathView || !space.mathView.selectFile(file)) {
            listError = qsTr("File unavailable: %1").arg(file)
            navigate("home")
            return
        }
        space.mathView.originProblem = problem ?? null
        focused = space
        navigate("formulation")
        if (problem) controller.workbench("file-link:" + space.projectId, "formulation.link", JSON.stringify({problem:problem.id, directory:space.projectId, file:file}))
    }
    FileDialog {
        id: sourceDialog
        property var problem: null
        title: qsTr("Open formulation")
        nameFilters: [qsTr("Formulations (*.lp *.mps *.LP *.MPS)")]
        onAccepted: {
            const path = String(controller.localPath(selectedFile))
            const slash = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"))
            root.openSource(path.slice(0, slash + 1), path.slice(slash + 1), problem)
        }
    }
    function navigate(place: string) {
        const listed = place === "problems" ? problemPage : place === "files" ? filePage : null
        const inside = place === section && !!(listed?.record || listed?.source)
        if (place !== section || inside) leave()
        // Choosing the open section again returns to its list, as elsewhere.
        if (inside) listed.browse(null, listed.files ? "formulation" : "activity")
        show(place)
    }
    function show(place: string) {
        if (place === "problems") refreshSessions()
        records.problem = null
        if (workbench.item) (workbench.item as WorkbenchView).problem = null
        if (place === "dispatch" && !focused.dispatchCase) {
            findProjects()
            return
        }
        globalPages.leave()
        if (chatMode === "full" || chatMode === "beside") chatMode = "pill"
        const current = workbench.item as WorkbenchView
        const wasCatalog = workbench.inCatalog
        if (section === place && records.visible) records.arrive()
        const changed = workbench.destination !== place
        if (["models", "datasets", "profiles", "runs"].includes(place)) workbench.destination = place
        section = place
        if (current && workbench.inCatalog) {
            if (wasCatalog || changed) current.arrive()
            else current.refreshCatalog()
        }
        if (place === "dispatch") refreshLoad(focused)
        if (hasProject && ["dispatch", "formulation"].includes(place)) {
            focused.lastPage = place
            controller.rememberWorkspace(focused.projectId, place)
        }
    }
    readonly property bool preferPi: Qt.platform.os === "wasm" || hasSetting("prefer_pi")
    function harnessName(pi: bool): string { return pi ? "Pi" : "Hermes" }
    function openSession(s: var) {
        globalPages.leave()
        if (typeof s.address !== "string") {
            listError = qsTr("This session used an SSH connection, which Studio no longer supports. Enter the gateway's address.")
            return
        }
        resumeChat(s.project ?? "", s.path ?? "", s.request_id, false, true, s.address, s.harness === "pi")
    }
    /// What a session offers wherever it is listed.
    function sessionActions(s: var): var {
        const pinned = hasSetting("pin:" + s.request_id)
        const place = projects.find(p => p.id === s.project)?.data_dir ?? ""
        return [{text: qsTr("Open"), icon: "maximize-2", sequence: "Return", run: () => openSession(s)}, "-",
                {text: pinned ? qsTr("Unpin") : qsTr("Pin"), icon: pinned ? "pin-off" : "pin", run: () => controller.pinSession(s.request_id, !pinned)},
                {text: Qt.platform.os === "wasm" ? qsTr("Download project copy…") : qsTr("Show folder"), icon: "folder-open", applies: place !== "", run: () => controller.openFolder(place)},
                ...problems.filter(p => (s.problems ?? []).includes(p.id)).slice(0, 4).map(p => ({text: qsTr("Open %1").arg(p.name), icon: "folder",
                    run: () => { globalPages.leave(); openProblem(p.id, "") }}))]
    }
    function newSession(usePi = root.preferPi) {
        if (switcher.visible) {
            const project = root.projects.find(p => p.id === root.sessionFilter)
            switcher.close()
            resumeChat(project?.id ?? "", project?.data_dir ?? "", "", true, true, null, usePi)
        } else {
            resumeChat("", "", "", true, true, null, usePi)
        }
    }
    function chatIn(id: string, path: string) {
        const old = activeChat
        const carry = !transcript.count && !old.busy && !old.scope && !old.files.length
        const draft = carry ? composer.text : ""
        resumeChat(id, path, "", true, true, old.host, old.pi)
        for (const p of chatProblems(old)) {
            if (activeChat.bindingId) controller.workbench("chat-link:" + activeChat.bindingId, "problem.link", JSON.stringify({problem:p.id, target:activeChat.bindingId, kind:"session"}))
            else activeChat.pendingProblem = p
        }
        if (draft) { composer.text = draft; old.draft = "" }
    }
    function chatProblems(chat: var): var {
        const ids = sessions.find(s => s.request_id === (chat.bindingId || chat.request))?.problems ?? []
        return problems.filter(p => ids.includes(p.id))
    }
    function showSessions() {
        refreshSessions()
        refreshProjects()
        switcher.open()
    }
    property var projects: []
    property var sessions: []
    property var workspaces: []
    property var chats: []
    property var focused: controller
    property var activeChat: idleChat
    ApprovalPicker { id: approvals; deck: globalPages; chat: root.activeChat }
    readonly property bool hasProject: focused !== controller
    property string listError: ""
    property string archivePath: ""
    /// A folder that "Show folder" could not open.
    property string lostFolder: ""
    property int listGeneration: 0
    property int historyGeneration: 0
    function refreshProjects() {
        controller.workbench("projects:" + (++listGeneration), "project.list", "{}")
        controller.workbench("sources:" + listGeneration, "formulation.list", "{}")
    }
    function refreshSessions() {
        controller.workbench("sessions:" + (++historyGeneration), "conversation.list", "{}")
    }
    function focusProject(space: var) {
        focused = space
        navigate(space.lastPage || (space.dispatchCase ? "dispatch" : space.projectFiles ? "formulation" : "models"))
    }
    function selectProject(project: var) {
        const existing = workspaces.find(w => w.projectId === project.id)
        if (existing) focusProject(existing)
        else (workspaceFactory.createObject(root) as AppController).selectFolder(project.data_dir)
    }
    function closeProject(space: var) {
        if (detachedAnalysis && (detachedAnalysis === space.analysis || detachedAnalysis === space.mathView))
            detachedAnalysis = null
        if (focused === space) {
            focused = workspaces.find(w => w !== space) ?? controller
            if (hasProject) focusProject(focused)
            else { controller.rememberWorkspace("", ""); navigate("home") }
        }
        workspaces = workspaces.filter(w => w !== space)
        if (space.analysis) { space.analysis.destroy(); space.analysis = null }
        space.destroy()
    }
    function resumeChat(projectId: string, path: string, binding: string, fresh: bool, show: bool, originalHost = null, usePi = root.preferPi, modeling = false) {
        if (Qt.platform.os === "wasm") usePi = true
        const host = usePi ? "" : (originalHost ?? controller.gatewayHost)
        let chat = fresh ? null : chats.find(c => c.pi === usePi && c.host === host && c.owner === projectId && (!binding || c.bindingId === binding || c.request === binding))
        if (!chat) {
            chat = chatFactory.createObject(root, {owner: projectId, folderPath: path, request: binding, fresh: fresh, host: host, pi: usePi, modeling: modeling})
            chats = [chat].concat(chats)
        }
        chat.start()
        if (show) {
            globalPages.leave()
            Qt.callLater(() => composer.forceActiveFocus())
            if (activeChat === chat) {
                if (chatMode !== "hud") chatMode = "full"
                return
            }
            if (activeChat !== idleChat) {
                activeChat.draft = composer.text
                transcript.remember()
            }
            activeChat = chat
            composer.text = chat.draft
            renaming.visible = false
            if (chatMode !== "hud") chatMode = "full"
        }
    }
    function hasSetting(key: string): bool {
        return Array.from(controller.userSettings).includes(key)
    }
    function syncConnections() {
        for (const space of workspaces) {
            const enabled = root.hasSetting("hermes:" + space.projectId)
            if (enabled && !space.automatic)
                resumeChat(space.projectId, space.projectPath, "", false, false, controller.resumeAddress(space.projectId), false)
            if (!enabled && space.automatic)
                for (const chat of chats.filter(c => !c.pi && c.owner === space.projectId)) chat.disconnectBackend()
            space.automatic = enabled
            const local = root.hasSetting("pi:" + space.projectId)
            if (local && !space.piAutomatic) resumeChat(space.projectId, space.projectPath, "", false, false, null, true)
            space.piAutomatic = local
        }
    }


    // Stock controls draw from the palette. Owning every role keeps fields,
    // menus and spin boxes on graphite whatever the platform palette is.
    palette {
        accent: Theme.mint
        alternateBase: Theme.surface
        base: Theme.rail
        brightText: Theme.text
        button: Theme.surface
        buttonText: Theme.text
        dark: Theme.rail
        highlight: Theme.mint
        highlightedText: Theme.mintInk
        light: Theme.hover
        link: Theme.blue
        linkVisited: Theme.blue
        mid: Theme.separator
        midlight: Theme.raised
        placeholderText: Theme.faint
        shadow: Theme.rail
        text: Theme.text
        toolTipBase: Theme.raised
        toolTipText: Theme.text
        window: Theme.canvas
        windowText: Theme.text
    }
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
    title: root.hasProject && root.workspaceName ? root.workspaceName + " — " + qsTr("SolverForge Studio") : qsTr("SolverForge Studio")
    visible: true
    width: 1440

    readonly property bool localCommand: /^\/solverforge-workbench(?:\s|$)/.test(composer.text.trim())
    function sendDraft() {
        if (localCommand) {
            const verb = composer.text.trim().slice("/solverforge-workbench".length).trim().toLowerCase()
            if (engineInfo.run(verb || "status")) composer.clear()
            return
        }
        if (root.activeChat.backendState !== "ready")
            return
        // Rust owns the rule (the Hermes desktop composer's): empty input
        // during a turn stops it, other text answers, redirects, steers,
        // queues or sends.
        const action = root.activeChat.sendAction(composer.text)
        if (action === "stop" && !root.pendingFiles.length) {
            root.activeChat.stop()
            composer.forceActiveFocus()
            return
        }
        if (composer.text.trim() === "" && root.pendingFiles.length === 0)
            return
        if (action === "answer")
            root.activeChat.answer(composer.text.trim())
        else {
            if (root.activeChat.changedFolder) return
            const scope = root.activeChat.scope
            root.activeChat.sendWithAttachments(
                [...chatProblems(root.activeChat).map(p => "Problem: " + JSON.stringify(p)), scope?.text, composer.text].filter(Boolean).join("\n"),
                JSON.stringify(root.pendingFiles))
            root.activeChat.files = []
            root.activeChat.scope = null
        }
        composer.forceActiveFocus()
        composer.clear()
        transcript.following = true
    }

    Conversation { id: idleChat; property bool changedFolder: false; property string host: controller.gatewayHost; property string request: ""; property string draft: ""; property string owner: ""; property string folderPath: ""; property var files: []; property var recovery: []; property var readingPosition: null; property var scope: null }
    Component {
        id: chatFactory
        Conversation {
            id: chat
            property string owner
            property string host
            property string folderPath

            property string request
            property var pendingProblem: null
            function attachProblem() {
                if (!pendingProblem || !bindingId) return
                controller.workbench("chat-link:" + bindingId, "problem.link", JSON.stringify({problem:pendingProblem.id, target:bindingId, kind:"session"}))
                pendingProblem = null
            }
            property bool fresh
            property string draft: ""
            property var readingPosition: null
            property var files: []
            /// What the user selected when they asked: { tags: [[kind, value]], text }.
            /// Shown as tags above the composer and sent ahead of the message.
            property var scope: null
            property bool loaded: false
            property bool changedFolder: false
            property var recovery: []
            onBusyChanged: {
                if (busy || !owner) return
                root.workspaces.find(w => w.projectId === owner)?.refreshFolder()
                const catalog = workbench.item as WorkbenchView
                if (catalog && root.focused.projectId === owner) catalog.refreshCatalog()
            }
            onDeliveryFailed: record => recovery = recovery.concat(JSON.parse(record))
            onQueueChanged: {
                if (!loaded || !recovery.length || !queue) return
                const delivered = JSON.parse(queue).delivered ?? []
                const remaining = recovery.filter(record => !record.unknown || !record.id
                    || !delivered.includes(record.id))
                if (remaining.length !== recovery.length) recovery = remaining
            }
            function persist() {
                if (loaded) saveDraft(draft, JSON.stringify(files), JSON.stringify(recovery))
            }
            onRecoveryChanged: persist()
            onBindingIdChanged: {
                if (!bindingId || loaded) return
                attachProblem()
                const saved = JSON.parse(readDraft() || "null")
                recovery = saved?.recovery ?? []
                if (saved && !draft && !files.length) {
                    draft = saved.text
                    files = saved.files
                    if (root.activeChat === chat) composer.text = draft
                }
                loaded = true
                if (draft || files.length) persist()
            }
            onFilesChanged: persist()
            onDraftChanged: persist()
            function start() {
                connectBackend(controller.dataDir, owner, folderPath, bindingId || request, host, fresh)
            }
            onTitleChanged: root.refreshSessions()
            onModelChanged: if (bindingId) root.refreshSessions()
            property Timer idleTimer: Timer {
                interval: 120000
                running: chat.pi && chat !== root.activeChat && chat.backendState === "ready" && !chat.busy && !chat.question && !chat.pendingApproval
                onTriggered: chat.disconnectBackend()
            }
            onBranched: binding => {
                root.refreshSessions()
                if (root.activeChat === chat) root.resumeChat(chat.owner, chat.folderPath, binding, false, true, chat.host, chat.pi)
            }
            onBackendStateChanged: if (backendState === "ready") root.refreshSessions()
            Component.onDestruction: chat.disconnectBackend()
        }
    }
    // An open project: the service connection plus what the desktop keeps
    // about it between visits.
    component Workspace: AppController {
        property string requestedFile: ""
        property var linkProblem: null
        property var savedPanel: null
        property bool automatic: false
        property bool piAutomatic: false
        property string modelBrief: ""
        property string lastPage: ""
        property var analysis: null
        property var mathView: null
        property string refreshingFrom: ""
        property bool refreshPending: false
        function refreshFolder() {
            refreshPending = true
            flushRefresh()
        }
        function flushRefresh() {
            if (!refreshPending || inspecting || refreshingFrom || !projectId) return
            refreshPending = false
            refreshingFrom = projectRevision
            selectFolder(projectPath)
        }
        onInspectingChanged: if (!inspecting && refreshPending) Qt.callLater(flushRefresh)
    }
    Component {
        id: workspaceFactory
        Workspace {
            id: space
            property bool startupRestore: false
            Component.onDestruction: { if (analysis) analysis.destroy(); if (mathView) mathView.destroy() }
            Component.onCompleted: space.initialize()
            onProjectLoaded: success => {
                if (space.refreshingFrom) {
                    const previous = space.refreshingFrom
                    space.refreshingFrom = ""
                    if (!success) root.listError = space.projectStatus
                    else if (previous === space.projectRevision) root.refreshLoad(space)
                    else {
                        for (const chat of root.chats.filter(c => c.owner === space.projectId)) {
                            if (chat.draft || chat.files.length || chat.scope) chat.changedFolder = true
                            chat.advanceProject(previous, space.projectRevision)
                        }
                        const detached = root.detachedAnalysis
                        const math = detached && detached === space.mathView
                        const load = detached && detached === space.analysis
                        if (space.mathView) space.mathView.destroy()
                        if (space.analysis) space.analysis.destroy()
                        space.mathView = space.projectFiles ? mathFactory.createObject(contentArea, {app: space}) : null
                        space.analysis = space.dispatchCase ? analysisFactory.createObject(contentArea, {app: space}) : null
                        if (math || load) root.detachedAnalysis = math ? space.mathView : space.analysis
                        if (root.focused === space && ["dispatch", "formulation"].includes(root.section) && !root.currentAnalysis)
                            root.navigate(space.mathView ? "formulation" : "home")
                    }
                    if (success && space.requestedFile) {
                        root.showSource(space, space.requestedFile, space.linkProblem)
                        space.requestedFile = ""
                        space.linkProblem = null
                    }
                    Qt.callLater(space.flushRefresh)
                    return
                }
                // A navigation made while the directory was loading wins over startup.
                if (space.startupRestore && (root.section !== "home" || root.chatMode !== "hidden" || globalPages.current)) {
                    root.restore = null
                    space.destroy()
                    return
                }
                space.startupRestore = false
                if (!success) {
                    root.listError = space.projectStatus
                    if (!space.savedPanel) root.navigate("home")
                    space.destroy()
                    return
                }
                const existing = root.workspaces.find(w => w.projectId === space.projectId)
                if (existing) {
                    if (space.requestedFile) {
                        if (existing.projectRevision !== space.projectRevision) {
                            existing.requestedFile = space.requestedFile
                            existing.linkProblem = space.linkProblem
                            existing.refreshFolder()
                        } else root.showSource(existing, space.requestedFile, space.linkProblem)
                    } else if (space.savedPanel) root.detach(existing, space.savedPanel.page, space.savedPanel)
                    else root.focusProject(existing)
                    space.destroy()
                    return
                }
                if (space.dispatchCase) space.analysis = analysisFactory.createObject(contentArea, {app: space})
                if (space.projectFiles) space.mathView = mathFactory.createObject(contentArea, {app: space})
                root.workspaces = root.workspaces.concat([space])
                root.listError = ""
                if (space.savedPanel) {
                    root.detach(space, space.savedPanel.page, space.savedPanel)
                    space.savedPanel = null
                    root.syncConnections()
                    return
                }
                if (root.restore?.id === space.projectId && root.restore.detached?.id === space.projectId)
                    root.detach(space, root.restore.detached.page, root.restore.detached)
                if (root.restore?.id === space.projectId && root.restore.page === "dispatch" && space.dispatchCase) space.lastPage = "dispatch"
                if (root.restore?.id === space.projectId && ["models", "datasets", "profiles", "runs", "experiments", "artifacts"].includes(root.restore.page)) space.lastPage = root.restore.page
                if (root.restore?.id === space.projectId && root.restore.page === "formulation" && space.projectFiles) space.lastPage = "formulation"
                root.restore = null
                if (space.requestedFile) {
                    root.showSource(space, space.requestedFile, space.linkProblem)
                    space.requestedFile = ""
                    space.linkProblem = null
                } else root.focusProject(space)
                root.refreshProjects()
                if (space.modelBrief) {
                    root.navigate("models")
                    root.resumeChat(space.projectId, space.projectPath, "", true, true, null, root.preferPi, true)
                    composer.text = space.modelBrief
                    composer.cursorPosition = composer.length
                    space.modelBrief = ""
                    root.chatMode = "hud"
                }
                root.syncConnections()
            }
        }
    }
    Timer {
        id: jobWatch
        property var cursor: ({})
        interval: 2000
        onTriggered: controller.workbench("jobs:watch", "workbench.watch", JSON.stringify({cursor: cursor}))
    }
    AppController {
        id: controller
        onUserSettingsChanged: root.syncConnections()
        onFolderMissing: path => root.lostFolder = path
        onWorkbenchReply: (replyTag, text) => {
            const tag = String(replyTag)
            if (tag === "browser:images") {
                const result = JSON.parse(text)
                if (!result.ok) { filePicker.issue = result.error; return }
                if (filePicker.ownerChat === root.activeChat)
                    root.activeChat.files = root.pendingFiles.concat(result.files)
                return
            }
            if (tag === "archive:dismiss") {
                const result = JSON.parse(text)
                if (result.ok) root.archivePath = ""
                else root.listError = result.error
                return
            }
            if (tag === "local:engine") {
                engineInfo.finish(JSON.parse(text))
                return
            }
            if (tag === "sources:" + root.listGeneration) { root.sourceFiles = JSON.parse(text).items ?? []; return }
            if (tag === "directory:" + chatFolder.serial) {
                const result = JSON.parse(text)
                if (!result.ok) { root.listError = result.error; root.navigate("home"); return }
                root.refreshProjects()
                if (root.activeChat === chatFolder.ownerChat && !root.activeChat.busy && !transcript.count && !root.activeChat.scope && !root.activeChat.files.length)
                    root.chatIn(result.id, result.path)
                return
            }
            if (tag === "problem-list:" + root.problemSerial) {
                const result = JSON.parse(text)
                if (result.ok) root.problems = result.items
                else root.listError = result.error
                return
            }
            if (tag.startsWith("problem-new:")) { root.refreshProblems(); return }
            if (tag.startsWith("file-link:") || tag.startsWith("chat-link:")) {
                const result = JSON.parse(text)
                if (!result.ok) { root.listError = result.error; root.navigate("home") }
                else root.refreshSessions()
                return
            }
            if (tag === "jobs:watch") {
                const update = JSON.parse(text)
                jobWatch.interval = update.busy ? 500 : 2000
                jobWatch.restart()
                if (!update.ok) return
                jobWatch.cursor = update.cursor
                const catalog = workbench.item as WorkbenchView
                if (catalog) catalog.jobsChanged(update.events, update.cursor)
                return
            }
            if (tag === "rename") {
                const renamed = JSON.parse(text)
                if (!renamed.ok) { root.listError = renamed.error; root.navigate("home"); return }
                const space = root.workspaces.find(w => w.projectId === renamed.id)
                if (space) space.projectName = renamed.name
                root.refreshProjects()
                root.refreshSessions()
                return
            }
            if (tag !== "projects:" + root.listGeneration && tag !== "sessions:" + root.historyGeneration) return
            const reply = JSON.parse(text)
            if (!reply.ok) root.listError = reply.error
            else if (reply.projects) {
                root.archivePath = reply.comparison_archive ?? ""
                root.projects = reply.projects
                const previous = root.projects.find(p => p.id === root.restore?.id)
                const saved = root.restore?.detached
                if (saved && saved.id !== previous?.id && root.section === "home" && root.chatMode === "hidden") {
                    const owner = root.projects.find(p => p.id === saved.id)
                    if (owner) (workspaceFactory.createObject(root, {savedPanel: saved}) as AppController).selectFolder(owner.data_dir)
                }
                if (previous && root.section === "home" && root.chatMode === "hidden" && !globalPages.current)
                    (workspaceFactory.createObject(root, {startupRestore: true}) as AppController).selectFolder(previous.data_dir)
                else root.restore = null
            }
            else root.sessions = reply.sessions
        }
        Component.onCompleted: {
            const launchPath = controller.initialize()
            jobWatch.interval = 1
            jobWatch.start()
            if (!launchPath) root.restore = JSON.parse(controller.lastWorkspace() || "null")
            root.refreshProblems()
            root.refreshProjects()
            root.refreshSessions()
            if (launchPath) (workspaceFactory.createObject(root) as AppController).selectFolder(launchPath)
        }
    }
    readonly property string workspaceName: projects.find(p => p.id === focused.projectId)?.name || focused.projectName
    property var restore: null
    function projectActions(project: var): var {
        const space = workspaces.find(w => w.projectId === project.id)
        const action = (kind, title, icon) => ({title: title, icon: icon, detail: project.name, group: qsTr("Directory"), action: {kind: kind, project: project}})
        const actions = [action("newChat", qsTr("New session"), "messages-square"),
                         action("rename", qsTr("Rename directory"), "pencil"),
                         action("reveal", Qt.platform.os === "wasm" ? qsTr("Download project copy…") : qsTr("Show in file manager"), "folder-open")]
        if (space) actions.push(action("refreshFolder", qsTr("Refresh files"), "folder"), action("close", qsTr("Close directory"), "panel-left-close"))
        return actions
    }
    function findProjects() {
        refreshProjects()
        finder.open()
    }
    Shortcut { sequences: root.keys("projects.switch"); onActivated: root.findProjects() }
    CommandPalette {
        id: finder
        deck: globalPages
        app: controller
        prompt: qsTr("Find a directory…")
        localOnly: true
        commands: {
            const entries = []
            for (const project of root.projects) {
                const live = root.workspaces.find(w => w.projectId === project.id)
                entries.push({title: project.name, detail: project.data_dir, icon: "folder",
                              group: live ? qsTr("Open") : qsTr("Recent"),
                              action: {kind: "project", project: project}})
            }
            entries.push({title: qsTr("New directory"), detail: qsTr("Create an empty folder"), icon: "folder", group: qsTr("Create"), action: {kind: "new"}},
                         {title: Qt.platform.os === "wasm" ? qsTr("Upload folder copy") : qsTr("Open folder"), shortcut: root.keys("project.open")[0] ?? "", icon: "hard-drive", group: qsTr("Open"), action: {kind: "open"}},
                         {title: qsTr("Van loading sample"), detail: qsTr("Van loading · 100 per van"), icon: "box", group: qsTr("Example"), action: {kind: "dispatch"}})
            if (root.hasProject) entries.push(...root.projectActions({id: root.focused.projectId, name: root.workspaceName, data_dir: root.focused.projectPath}))
            return entries
        }
        onActivated: action => root.go(action)
        offers: action => action.kind !== "project" ? [] : [{text: qsTr("Open"), icon: "maximize-2", sequence: "Return", run: () => { finder.close(); root.go(action) }}, "-"]
            .concat(root.projectActions(action.project).map(a => ({text: a.title, icon: a.icon, run: () => { finder.close(); root.go(a.action) }})))
    }
    FolderDialog {
        id: location
        title: qsTr("Create directory inside…")
        onAccepted: naming.base = selectedFolder
    }
    FileDialog {
        id: filePicker
        property var ownerChat: null
        property string issue: ""
        title: qsTr("Attach files")
        fileMode: FileDialog.OpenFiles
        nameFilters: ["Images (*.png *.jpg *.jpeg *.gif *.webp)"]
        onAccepted: {
            const chosen = selectedFiles.map(u => controller.localPath(u))
            for (const path of chosen)
                if (path && !root.pendingFiles.includes(path))
                    root.activeChat.files = root.pendingFiles.concat(path)
        }
    }
    WorkPage {
        id: naming
        property var project: null
        property bool creatingModel: false
        property url base: ""
        property string error: ""
        deck: globalPages
        origin: creatingModel ? qsTr("Models") : qsTr("Directories")
        destinationName: creatingModel ? qsTr("New model") : project ? qsTr("Rename directory") : qsTr("New directory")
        facts: [[qsTr("Name"), nameField.text.trim() || qsTr("Untitled")],
                [qsTr("Location"), project?.data_dir || naming.base.toString() || qsTr("Managed by Studio")]]
        function begin(p: var, model = false) {
            project = p
            creatingModel = model
            if (model) controller.checkModeling(root.preferPi)
            brief.clear()
            base = ""
            error = ""
            nameField.text = p?.name ?? ""
            open()
        }
        onOpened: { nameField.forceActiveFocus(); nameField.selectAll() }
        function accept() {
            const name = nameField.text.trim()
            if (!name || (creatingModel && (!brief.text.trim() || controller.checkingModel || controller.modelError))) return
            if (project) controller.workbench("rename", "project.rename", JSON.stringify({id:project.id, name:name}))
            else {
                const space = workspaceFactory.createObject(root) as Workspace
                if (creatingModel) space.modelBrief = controller.modelBriefFor(brief.text.trim())
                error = space.createFolder(name, base)
                if (error) { space.destroy(); return }
            }
            close()
        }
        body: ColumnLayout {
            spacing: 10
            Heading { text: naming.creatingModel ? qsTr("New model with %1").arg(root.harnessName(root.preferPi)) : qsTr("Directory name") }
            RowLayout {
                TextField {
                    id: nameField
                    Layout.fillWidth: true
                    color: Theme.text
                    font.pixelSize: Theme.sizeTitle
                    placeholderText: qsTr("Directory name")
                    Accessible.name: placeholderText
                    onAccepted: if (naming.creatingModel) brief.forceActiveFocus(); else naming.accept()
                }
                StudioButton {
                    text: naming.creatingModel ? qsTr("Create and review") : naming.project ? qsTr("Rename") : qsTr("Create")
                    enabled: nameField.text.trim() !== "" && (!naming.creatingModel || (!!brief.text.trim() && !controller.checkingModel && !controller.modelError))
                    kind: "primary"
                    onClicked: naming.accept()
                }
            }
            ScrollView {
                visible: naming.creatingModel
                Layout.fillWidth: true
                Layout.preferredHeight: 128
                clip: true
                TextArea {
                    id: brief
                    Accessible.name: qsTr("Planning problem")
                    placeholderText: qsTr("Decisions, constraints and objective")
                    wrapMode: TextEdit.Wrap
                }
            }
            Caption {
                visible: naming.creatingModel
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: controller.checkingModel ? qsTr("Checking modeling tools…") : controller.modelError || qsTr("Opens as a draft for %1.").arg(root.harnessName(root.preferPi))
                Accessible.role: Accessible.StaticText
                Accessible.name: text
            }
            RowLayout {
                visible: naming.creatingModel && !!controller.modelError
                StudioButton {
                    visible: controller.needsRust
                    text: qsTr("Install Rust and Cargo…")
                    onClicked: Qt.openUrlExternally("https://rustup.rs/")
                }
                StudioButton {
                    text: qsTr("Check again")
                    onClicked: controller.checkModeling(root.preferPi)
                }
            }
            RowLayout {
                visible: !naming.project
                Meta { Layout.fillWidth: true; elide: Text.ElideMiddle; text: naming.base.toString() || qsTr("Studio data → projects/managed") }
                StudioButton { kind: "quiet"; text: qsTr("Choose location…"); onClicked: location.open() }
            }
            Caption { visible: text !== ""; text: naming.error; Layout.fillWidth: true; color: Theme.coral }
        }
    }

    function chooseProject(files: bool) {
        if (Qt.platform.os === "wasm") {
            (workspaceFactory.createObject(root) as AppController).selectFolder(files ? "studio:files" : "studio:folder")
        } else if (files) {
            sourceDialog.problem = null
            sourceDialog.open()
        } else folder.open()
    }
    FolderDialog {
        id: chatFolder
        title: qsTr("Directory")
        property var ownerChat: null
        property int serial: 0
        onAccepted: {
            ownerChat = root.activeChat
            controller.workbench("directory:" + (++serial), "directory.select", JSON.stringify({path:controller.localPath(selectedFolder)}))
        }
    }
    FolderDialog {
        id: folder

        title: Qt.platform.os === "wasm" ? qsTr("Upload folder copy") : qsTr("Open folder")
        onAccepted: (workspaceFactory.createObject(root) as AppController).openProject(selectedFolder)
    }

    function openBeside(model: string, run: string) {
        if (root.activeChat === idleChat) { root.showSessions(); return }
        root.chatMode = "hud"
        root.navigate("models")
        if (model === "") return
        const view = workbench.item as WorkbenchView
        view.openModel(model)
        if (run !== "") view.openRun(run)
    }
    WorkPage {
        id: engineInfo
        deck: globalPages
        origin: qsTr("Studio")
        destinationName: qsTr("Solver engine")
        form: true
        property string pending: ""
        property string message: ""
        property bool failed: false
        function run(verb: string): bool {
            if (verb === "models" || verb === "runs") {
                root.navigate(verb)
                return true
            }
            open()
            if (pending) return false
            failed = verb !== "status"
            if (failed) {
                message = qsTr("Use /solverforge-workbench followed by status, models or runs.")
                return false
            }
            pending = verb
            message = qsTr("Checking the engine…")
            controller.workbench("local:engine", "workbench." + verb, "{}")
            return true
        }
        function finish(reply: var) {
            pending = ""
            failed = !reply.ok
            if (failed) {
                message = reply.code + ": " + reply.error
            } else {
                const s = reply.status
                message = qsTr("Engine %1 · %2 solving · %3 queued · %4 slots").arg(s.engine.version).arg(s.solving).arg(s.queued).arg(s.parallel_solves)
                    + "\n" + s.engine.path + "\n\n" + s.engine.models.join("\n")
            }
        }
        body: ColumnLayout {
            spacing: 14
            Heading { text: qsTr("Model engine") }
            TextEdit {
                Layout.fillWidth: true
                readOnly: true
                selectByMouse: true
                wrapMode: TextEdit.Wrap
                textFormat: TextEdit.PlainText
                font.pixelSize: Theme.sizeBody
                color: engineInfo.failed ? Theme.coral : Theme.text
                text: engineInfo.message
                TextActions { editor: parent as TextEdit }
            }
            StudioButton { Layout.alignment: Qt.AlignRight; text: qsTr("Close"); onClicked: engineInfo.close() }
        }
    }

    function go(action: var) {
        switch (action.kind) {
        case "engineStatus": engineInfo.run("status"); break
        case "beside": root.openBeside("", ""); break
        case "section": if (action.section === "sessions") root.showSessions(); else if (action.section === "projects") root.findProjects(); else root.navigate(action.section); break
        case "source": root.openSource(action.file.detail, action.file.name, null); break
        case "problem": root.navigate("problems"); problemPage.request("problem.get", {problem:action.id}); break
        case "newProblem": root.navigate("problems"); problemPage.browse(null); problemPage.editDefinition(); break
        case "new": naming.begin(null); break
        case "newModel": naming.begin(null, true); break
        case "rename": naming.begin(action.project); break
        case "reveal": controller.openFolder(action.project.data_dir); break
        case "refreshFolder": workspaces.find(w => w.projectId === action.project.id)?.refreshFolder(); break
        case "close": {
            const space = workspaces.find(w => w.projectId === action.project.id)
            if (space) closeProject(space)
            break
        }
        case "newChat": root.resumeChat(action.project?.id ?? "", action.project?.data_dir ?? "", "", true, true); root.chatMode = "hud"; break
        case "open": root.chooseProject(false); break
        case "project": root.selectProject(action.project); break
        case "session": root.openSession(action.session); break
        case "dispatch": (workspaceFactory.createObject(root) as AppController).openSample(); break
        case "settings": root.openSettings(action.section ?? "appearance"); break
        case "loadBack": root.navigate("dispatch"); root.currentSpace.analysis.back(); break
        case "rail": controller.collapseRail(!controller.railCollapsed); break
        case "model":
        case "dataset":
        case "run":
        {
            root.navigate(action.kind + "s")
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
        root.navigate("settings")
        const view = settingsView.item as SettingsView
        view.show(page)
    }

    Binding { target: Theme; property: "desktop"; value: controller }
    Binding {
        target: Theme
        property: "density"
        value: controller.density === "compact" ? 0.75 : 1
    }
    Binding {
        target: Theme
        property: "textScale"
        value: (controller.textScale || 100) / 100
    }

    Shortcut {
        sequences: root.keys("nav.back")
        enabled: root.canGoBack
        onActivated: root.back()
    }
    Shortcut {
        sequences: root.keys("palette.open")
        onActivated: commandPalette.open()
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
        onActivated: root.chooseProject(false)
    }

    Shortcut {
        sequences: root.keys("sessions.new")
        onActivated: root.newSession()
    }
    Shortcut {
        sequences: root.keys("chat.toggle")
        onActivated: {
            if (root.activeChat === idleChat) {
                root.showSessions()
                return
            }
            globalPages.leave()
            root.chatMode = ["beside", "hud"].includes(root.chatMode) ? "pill" : "beside"
            if (root.chatMode === "beside") composer.forceActiveFocus()
        }
    }
    Shortcut {
        sequences: root.keys("sessions.open")
        onActivated: root.showSessions()
    }
    WorkPage {
        id: switcher
        deck: globalPages
        origin: qsTr("Studio")
        destinationName: qsTr("Sessions")
        onOpened: historySearch.forceActiveFocus()
        function clearFilters() {
            historySearch.clear()
            root.sessionFilter = ""
            harnessFilter.currentIndex = 0
            modelFilter.currentIndex = 0
        }
        onClosed: clearFilters()
        ActionMenu { id: sessionMenu }
        function groupFor(s: var): string {
            if (root.hasSetting("pin:" + s.request_id)) return qsTr("Pinned")
            const day = new Date()
            day.setHours(0, 0, 0, 0)
            const time = Number(s.created_at) * 1000
            if (time >= day.getTime()) return qsTr("Today")
            day.setDate(day.getDate() - 1)
            if (time >= day.getTime()) return qsTr("Yesterday")
            day.setDate(day.getDate() - 6)
            return time >= day.getTime() ? qsTr("Previous 7 days") : qsTr("Older")
        }
        body: ColumnLayout {
            spacing: 10
            RowLayout {
                Heading { text: qsTr("Conversation history"); Layout.fillWidth: true }
                HarnessPicker {
                    visible: Qt.platform.os !== "wasm"
                    currentIndex: root.preferPi ? 1 : 0
                    Accessible.name: qsTr("Harness for new sessions")
                    onActivated: index => controller.preferPi(index === 1)
                }
                StudioButton {
                    id: createSession
                    text: qsTr("New session")
                    onClicked: root.newSession()
                }
            }
            RowLayout {
                SearchField {
                    id: historySearch
                    Layout.fillWidth: true
                    placeholderText: qsTr("Search sessions")
                    Accessible.name: placeholderText
                    Keys.onDownPressed: history.incrementCurrentIndex()
                    Keys.onUpPressed: history.decrementCurrentIndex()
                    onAccepted: if (history.currentIndex >= 0) root.openSession(history.model[history.currentIndex])
                    Keys.onPressed: event => {
                        event.accepted = Theme.asksForMenu(event) && history.currentIndex >= 0
                        if (!event.accepted) return
                        history.positionViewAtIndex(history.currentIndex, ListView.Contain)
                        const row = history.currentItem
                        sessionMenu.show(root.sessionActions(history.model[history.currentIndex]), history, Theme.space(8), row.y + row.height - history.contentY, true)
                    }
                }
                HarnessPicker {
                    visible: Qt.platform.os !== "wasm"
                    id: harnessFilter
                    filter: true
                    Accessible.name: qsTr("Filter by harness")
                }
                ComboBox {
                    id: modelFilter
                    Layout.preferredWidth: 160
                    model: [qsTr("All models")].concat(root.sessions.map(s => s.model).filter((v, i, a) => !!v && a.indexOf(v) === i).sort())
                    Accessible.name: qsTr("Filter by model")
                }
                ComboBox {
                    id: projectFilter
                    Layout.preferredWidth: 32
                    Layout.preferredHeight: 32
                    padding: 0
                    hoverEnabled: true
                    Accessible.name: qsTr("Filter sessions by directory: %1").arg(currentText)
                    ToolTip.visible: hovered && !down
                    ToolTip.delay: 400
                    ToolTip.text: Accessible.name
                    model: [qsTr("All directories"), qsTr("No directory")].concat(root.projects.map(p => p.data_dir))
                    currentIndex: root.sessionFilter === "" ? 0 : root.projects.findIndex(p => p.id === root.sessionFilter) + 2
                    onActivated: index => root.sessionFilter = index === 0 ? "" : index === 1 ? "none" : root.projects[index - 2].id
                    indicator: null
                    contentItem: Item {
                        IconImage {
                            anchors.centerIn: parent
                            source: "../assets/icons/list-filter.svg"
                            sourceSize: Qt.size(18, 18)
                            color: projectFilter.currentIndex || projectFilter.down ? Theme.mint : projectFilter.hovered ? Theme.text : Theme.muted
                        }
                    }
                    background: Rectangle {
                        radius: Theme.radius
                        color: projectFilter.down || projectFilter.currentIndex ? Theme.raised : projectFilter.hovered ? Theme.hover : "transparent"
                        border.color: projectFilter.visualFocus ? Theme.mint : "transparent"
                    }
                    popup.width: 360
                    popup.x: width - popup.width
                }
            }
            Caption { visible: projectFilter.currentIndex > 0; Layout.fillWidth: true; text: projectFilter.currentText }
            ListView {
                id: history
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                ScrollBar.vertical: ScrollBar {}
                model: {
                    const rows = root.sessions.filter(s => (!root.sessionFilter || root.sessionFilter === (s.project || "none"))
                        && (harnessFilter.currentIndex <= 0 || s.harness === harnessFilter.currentText.toLowerCase())
                        && (modelFilter.currentIndex <= 0 || s.model === modelFilter.currentText))
                    const query = historySearch.text.trim()
                    if (query) {
                        const items = rows.map(s => ({title:s.title || qsTr("Untitled conversation"), group:s.path || qsTr("No directory"), detail:[s.harness, s.model, s.path, s.session_id, s.profile, Theme.when(s.created_at)].join(" "), session:s}))
                        return JSON.parse(controller.search(query, JSON.stringify(items))).map(r => Object.assign({}, r.item.session, {hits:r.hits}))
                    }
                    const matches = rows
                    const pinned = s => root.hasSetting("pin:" + s.request_id)
                    return matches.filter(pinned).concat(matches.filter(s => !pinned(s)))
                }
                onModelChanged: currentIndex = model.length ? 0 : -1
                Vacancy {
                    anchors.fill: parent
                    visible: !history.count
                    title: root.sessions.length ? qsTr("No matching sessions") : qsTr("Conversations")
                    actions: [{ text: root.sessions.length ? qsTr("Clear filters") : createSession.text, kind: "primary" }]
                    onTriggered: {
                        if (!root.sessions.length) createSession.clicked()
                        else switcher.clearFilters()
                    }
                }
                delegate: Column {
                    id: result
                    required property int index
                    required property var modelData
                    readonly property string group: switcher.groupFor(modelData)
                    readonly property var live: root.chats.find(c => (c.bindingId || c.request) === modelData.request_id)
                    width: history.width - 10
                    Meta {
                        height: 32
                        verticalAlignment: Text.AlignVCenter
                        visible: !historySearch.text.trim() && (result.index === 0 || result.group !== switcher.groupFor(history.model[result.index - 1]))
                        text: result.group
                        color: Theme.mint
                    }
                    RowLayout {
                        width: parent.width
                        AbstractButton {
                            id: choose
                            RunningBorder { running: !!result.live?.busy; reduced: controller.reduceMotion }
                            Layout.fillWidth: true
                            Layout.preferredHeight: 54
                            hoverEnabled: true
                            text: result.live?.title || result.modelData.title || qsTr("Untitled conversation")
                            Accessible.name: root.harnessName(result.modelData.harness === "pi") + ", " + text + ", " + details.text
                            leftPadding: 32
                            HarnessIcon { x: 10; anchors.verticalCenter: parent.verticalCenter; pi: result.modelData.harness === "pi" }
                            onClicked: root.openSession(result.modelData)
                            Keys.forwardTo: [resultMenu]
                            ContextArea { id: resultMenu; actions: () => root.sessionActions(result.modelData); onOpening: history.currentIndex = result.index }
                            background: Rectangle {
                                color: choose.hovered || choose.visualFocus || history.currentIndex === result.index ? Theme.hover : "transparent"
                                Rectangle { width: 2; height: parent.height; visible: result.live === root.activeChat; color: Theme.mint }
                            }
                            contentItem: ColumnLayout {
                                spacing: 0
                                Caption { Layout.leftMargin: 10; Layout.fillWidth: true; text: commandPalette.marked(choose.text, result.modelData.hits ?? []); textFormat: Text.StyledText; color: Theme.text }
                                Meta {
                                    id: details
                                    Layout.leftMargin: 10
                                    Layout.fillWidth: true
                                    text: [result.modelData.model, Theme.when(result.modelData.created_at), result.modelData.profile, result.modelData.path || qsTr("No directory")].filter(Boolean).join(" · ")
                                }
                            }
                        }
                        Meta {
                            visible: text !== ""
                            color: Theme.amber
                            text: result.live?.pendingApproval || result.live?.question ? qsTr("Needs input") : result.live?.busy ? qsTr("Working") : ""
                        }
                        StudioButton {
                            readonly property bool pinned: root.hasSetting("pin:" + result.modelData.request_id)
                            kind: "quiet"
                            text: pinned ? qsTr("Unpin") : qsTr("Pin")
                            onClicked: controller.pinSession(result.modelData.request_id, !pinned)
                        }
                    }
                }
            }
        }
    }

    CommandPalette {
        id: commandPalette

        app: controller
        deck: globalPages
        commands: {
            const place = (key, title, icon) => ({title: title, group: qsTr("Go to"), shortcut: root.keys("go." + key)[0] ?? "", icon: icon,
                                                  action: {kind: "section", section: key}})
            const command = (kind, title, icon, shortcut) => ({title: title, group: qsTr("Command"), detail: "",
                                                               shortcut: shortcut ?? "", icon: icon, action: {kind: kind}})
            const setting = (page, title, icon) => ({title: title, group: qsTr("Settings"), detail: "", icon: icon,
                                                     action: {kind: "settings", section: page}})
            let entries = [place("sessions", qsTr("Sessions"), "messages-square"),
                           place("problems", qsTr("Problems"), "folder"), place("files", qsTr("Formulations"), "sliders-horizontal"),
                           place("projects", qsTr("Directories"), "hard-drive")]
            for (const problem of root.problems)
                entries.push({title:problem.name, group:qsTr("Problems"), icon:"folder", detail:problem.id, action:{kind:"problem", id:problem.id}})
            entries.push(place("dispatch", qsTr("Check"), "box"))
            if (root.focused.dispatchCase) {
                if (root.currentSpace?.analysis?.trail.length)
                    entries.push(command("loadBack", qsTr("Back to previous load selection"), "box", root.keys("nav.back")[0]))
            }
            for (const file of root.sourceFiles) entries.push({title:file.name, group:qsTr("Formulations"), detail:file.detail, icon:"sliders-horizontal", action:{kind:"source", file:file}})
            entries = entries.concat([place("models", qsTr("Models"), "shapes"),
                                          place("datasets", qsTr("Datasets"), "database"),
                                          place("profiles", qsTr("Profiles"), "sliders-horizontal"),
                                          place("runs", qsTr("Runs"), "activity"),
                                          place("experiments", qsTr("Experiments"), "flask-conical"),
                                          place("artifacts", qsTr("Artifacts"), "archive")])
            for (const session of root.sessions)
                entries.push({title: (session.title || session.name || qsTr("No directory")) + " · " + Theme.when(session.created_at),
                              group: qsTr("Sessions"), detail: [root.harnessName(session.harness === "pi"), session.model, session.profile, session.path ?? session.session_id].join(" · "),
                              displayDetail: [session.model, session.profile, session.path ?? session.session_id].filter(Boolean).join(" · "),
                              icon: session.harness, action: {kind: "session", session: session}})
            for (const project of root.projects)
                entries.push({title: project.name, group: qsTr("Directories"), detail: project.data_dir,
                              icon: "folder", action: {kind: "project", project: project}})
            return entries.concat([
                command("open", Qt.platform.os === "wasm" ? qsTr("Upload folder copy…") : qsTr("Open folder…"), "folder", root.keys("project.open")[0]),
                command("newProblem", qsTr("New Problem"), "folder"),
                command("new", qsTr("New directory"), "folder"),
                command("newModel", qsTr("New model with %1").arg(root.harnessName(root.preferPi)), "shapes"),
                command("engineStatus", qsTr("Model engine status"), "activity"),
                command("newChat", qsTr("Start chat"), "messages-square"),
                command("dispatch", qsTr("Van loading sample"), "box"),
                command("beside", qsTr("Open models beside the chat"), "panel-left-open"),
                command("rail", controller.railCollapsed ? qsTr("Expand sidebar") : qsTr("Collapse sidebar"),
                        controller.railCollapsed ? "panel-left-open" : "panel-left-close", root.keys("sidebar.toggle")[0]),
                Object.assign(setting("appearance", qsTr("Settings"), "settings"), {group: qsTr("Go to"), shortcut: root.keys("settings.open")[0] ?? ""}),
                setting("appearance", qsTr("Appearance"), "palette"),
                Object.assign(setting("keyboard", qsTr("Keyboard shortcuts"), "keyboard"), {shortcut: root.keys("settings.keyboard")[0] ?? ""}),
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

        Rectangle {
            visible: !!root.archivePath
            Layout.fillWidth: true
            implicitHeight: archiveRow.implicitHeight + Theme.space(4)
            color: Theme.raised
            RowLayout {
                id: archiveRow
                anchors.centerIn: parent
                width: parent.width - Theme.space(8)
                Heading { text: qsTr("Past comparisons archived"); color: Theme.mint }
                TextInput {
                    Layout.fillWidth: true
                    readOnly: true
                    selectByMouse: true
                    text: root.archivePath
                    activeFocusOnTab: true
                    font.family: controller.monoFamily
                    font.pixelSize: Theme.sizeUi
                    color: Theme.text
                    selectionColor: Theme.mint
                    selectedTextColor: Theme.canvas
                    clip: true
                    Keys.forwardTo: [archiveMenu]
                    ContextArea { id: archiveMenu; actions: () => [{text: qsTr("Copy path"), icon: "copy", run: () => controller.copyText(root.archivePath)}] }
                }
                StudioButton {
                    text: qsTr("Dismiss")
                    onClicked: controller.workbench("archive:dismiss", "settings.dismiss_archive", JSON.stringify({path:root.archivePath}))
                }
            }
        }

        Rectangle {
            visible: !!root.lostFolder
            Layout.fillWidth: true
            implicitHeight: lostRow.implicitHeight + Theme.space(4)
            color: Theme.raised
            RowLayout {
                id: lostRow
                anchors.centerIn: parent
                width: parent.width - Theme.space(8)
                Caption {
                    Layout.fillWidth: true
                    color: Theme.coral
                    elide: Text.ElideMiddle
                    text: qsTr("Could not open the folder %1").arg(root.lostFolder)
                    Accessible.role: Accessible.AlertMessage
                    Accessible.name: text
                }
                StudioButton { text: qsTr("Dismiss"); onClicked: root.lostFolder = "" }
            }
        }

        RowLayout {
            Layout.fillHeight: true
            Layout.fillWidth: true
            spacing: 0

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
                    NumberAnimation { duration: Theme.motion; easing.type: Easing.OutCubic }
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
                        Layout.preferredHeight: Theme.headerHeight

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
                            iconName: "folder"
                            text: qsTr("Problems")
                            selected: !globalPages.current && root.chatMode !== "full" && root.section === "problems"
                            onClicked: root.navigate("problems")
                        }

                        NavItem {
                            Layout.fillWidth: true
                            collapsed: rail.collapsed
                            shortcut: root.keys("palette.open")[0] ?? ""
                            selected: commandPalette.visible
                            iconName: "search"
                            text: qsTr("Search")
                            onClicked: commandPalette.open()
                        }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.space(3)
                        Layout.rightMargin: Theme.space(3)
                        spacing: 2

                        NavItem {
                            Layout.fillWidth: true
                            collapsed: rail.collapsed
                            iconName: "box"
                            selected: !globalPages.current && root.chatMode !== "full" && root.section === "dispatch"
                            text: qsTr("Check")
                            onClicked: root.navigate("dispatch")
                        }
                        NavItem {
                            Layout.fillWidth: true
                            collapsed: rail.collapsed
                            iconName: "sliders-horizontal"
                            selected: !globalPages.current && root.chatMode !== "full" && (["files", "formulation"].includes(root.section) || root.readingSource)
                            text: qsTr("Formulations")
                            onClicked: root.navigate("files")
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
                                id: destination
                                required property var modelData

                                Layout.fillWidth: true
                                collapsed: rail.collapsed
                                iconName: modelData.icon
                                shortcut: root.keys("go." + modelData.key)[0] ?? ""
                                Shortcut {
                                    sequences: root.keys("go." + destination.modelData.key)
                                    enabled: (workbench.visible || records.visible) && !(root.activeFocusItem instanceof TextInput) && !(root.activeFocusItem instanceof TextEdit)
                                    onActivated: destination.click()
                                }
                                selected: !globalPages.current && root.chatMode !== "full" && root.section === modelData.key && !root.readingSource
                                text: modelData.label
                                onClicked: root.navigate(modelData.key)
                            }
                        }
                    }

                    Rectangle { Layout.fillWidth: true; Layout.topMargin: 8; Layout.preferredHeight: 1; color: Theme.separator }
                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.space(3)
                        Layout.rightMargin: Theme.space(3)
                        Layout.topMargin: 8
                        spacing: 2
                        NavItem {
                            Layout.fillWidth: true
                            iconName: "messages-square"
                            collapsed: rail.collapsed
                            text: qsTr("Sessions")
                            shortcut: root.keys("sessions.open")[0] ?? ""
                            selected: switcher.visible || (!globalPages.current && rail.collapsed && root.chatMode === "full")
                            onClicked: root.showSessions()
                        }
                        Repeater {
                            model: rail.collapsed ? [] : root.sessions.slice(0, Math.min(3, Math.max(0, Math.floor((rail.height - 535) / 34))))
                            delegate: NavItem {
                                id: recent
                                RunningBorder { running: !!recent.live?.busy; reduced: controller.reduceMotion }
                                required property var modelData
                                readonly property var live: root.chats.find(c => (c.bindingId || c.request) === modelData.request_id)
                                Layout.fillWidth: true
                                indent: 12
                                selected: live === root.activeChat
                                iconName: modelData.harness
                                Accessible.name: root.harnessName(modelData.harness === "pi") + ", " + text
                                text: live?.title || modelData.title || modelData.name || qsTr("Untitled conversation")
                                detail: live?.pendingApproval || live?.question ? qsTr("Input") : live?.busy ? qsTr("Working") : ""
                                ToolTip.visible: hovered
                                ToolTip.text: [root.harnessName(modelData.harness === "pi"), text, modelData.profile, modelData.path, Theme.when(modelData.created_at)].filter(Boolean).join("\n")
                                onClicked: root.openSession(modelData)
                                Keys.forwardTo: [recentMenu]
                                ContextArea { id: recentMenu; actions: () => root.sessionActions(recent.modelData) }
                            }
                        }
                    }
                    Item { Layout.fillHeight: true }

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
                            shortcut: root.keys("settings.open")[0] ?? ""
                            iconName: "settings"
                            selected: !globalPages.current && root.chatMode !== "full" && root.section === "settings"
                            text: qsTr("Settings")
                            onClicked: root.openSettings("appearance")
                        }

                        NavItem {
                            Layout.fillWidth: true
                            collapsed: rail.collapsed
                            iconName: rail.collapsed ? "panel-left-open" : "panel-left-close"
                            text: rail.collapsed ? qsTr("Expand sidebar") : qsTr("Collapse sidebar")
                            shortcut: root.keys("sidebar.toggle")[0] ?? ""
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

            Item {
                id: stage
                WorkDeck { id: globalPages }
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                ColumnLayout {
                    anchors.fill: parent
                    anchors.rightMargin: chatSurface.beside ? chatSurface.width : 0
                    visible: !globalPages.current && root.chatMode !== "full"
                    spacing: 0
                    PageHeader {
                        visible: root.section === "home"
                        Item { Layout.fillWidth: true }
                    }
                    PageHeader {
                        visible: root.hasProject && ["dispatch", "formulation"].includes(root.section)
                        Crumb {
                            text: root.section === "dispatch" ? qsTr("Check") : qsTr("Formulations")
                            current: root.section === "dispatch"
                            onClicked: root.navigate("files")
                        }
                        Meta { text: "›"; visible: projectTitle.visible }
                        Crumb {
                            id: projectTitle
                            visible: contentArea.width > 680
                            Layout.minimumWidth: 0
                            Layout.maximumWidth: Math.min(360, contentArea.width * 0.24)
                            text: root.workspaceName
                            elide: Text.ElideMiddle
                        }
                        Meta {
                            visible: contentArea.width > 840 && root.section === "dispatch"
                            font.family: controller.monoFamily
                            text: String(root.focused.projectRevision).slice(0, 12)
                            Accessible.name: qsTr("Revision %1").arg(root.focused.projectRevision)
                        }
                        Item { Layout.fillWidth: true }
                        StudioButton { text: qsTr("Refresh"); kind: "quiet"; onClicked: root.focused.refreshFolder() }
                        StudioButton { text: qsTr("Open file…"); onClicked: { root.chooseProject(true) } }
                        StudioButton {
                            visible: !!root.currentAnalysis
                            text: root.detachedAnalysis === root.currentAnalysis ? qsTr("Dock analysis") : qsTr("Detach analysis")
                            onClicked: {
                                if (root.detachedAnalysis === root.currentAnalysis) {
                                    root.detachedAnalysis = null
                                } else {
                                    root.detach(root.currentSpace, root.section, null)
                                }
                            }
                        }
                        StudioButton {
                            visible: root.section === "dispatch" && !chatSurface.beside
                            text: root.currentSpace?.analysis?.mapping
                                ? qsTr("Ask about %1").arg(root.currentSpace.analysis.selection)
                                : qsTr("Directory chat")
                            onClicked: {
                                const panel = root.currentSpace.analysis
                                const lines = panel?.mapping ? panel.mapping.line ?? "—" : ""
                                const scope = panel?.mapping ? {
                                    tags: [[qsTr("selection"), panel.selection], [qsTr("source"), panel.dossier.file + ":" + lines],
                                           [qsTr("plan"), panel.plan.digest.slice(0, 8)], [qsTr("revision"), String(root.focused.projectRevision).replace(/^rev-/, "").slice(0, 8)]],
                                    text: qsTr("%1 · %2 · %3 · %4 · plan %5 · directory %6")
                                        .arg(root.workspaceName).arg(root.focused.projectRevision).arg(panel.selection)
                                        .arg(panel.dossier.file + ":" + lines).arg(panel.plan.digest).arg(root.focused.projectId)
                                        + "\n" + panel.sourceContext()
                                } : null
                                root.resumeChat(root.focused.projectId, root.focused.projectPath, "", false, true)
                                root.chatMode = "full"
                                if (scope) root.activeChat.scope = scope
                                composer.forceActiveFocus()
                            }
                        }
                    }
                    Item {
                        id: contentArea
                        Layout.fillHeight: true
                        Layout.fillWidth: true
                        Rectangle {
                            anchors.fill: parent
                            color: Theme.surface
                            visible: root.section !== "home" && !(records.visible && records.vacant)
                                     && !(workbench.visible && (workbench.item as WorkbenchView)?.vacant)
                        }
                        StudioButton {
                            anchors.centerIn: parent
                            visible: !!root.detachedAnalysis && root.detachedAnalysis === root.currentAnalysis
                            text: qsTr("Show analysis window")
                            onClicked: {
                                if (analysisWindow.visibility === Window.Minimized) analysisWindow.showNormal()
                                analysisWindow.raise()
                                analysisWindow.requestActivate()
                            }
                        }
                        ProblemsView {
                            id: problemPage
                            anchors.fill: parent
                            app: controller
                            files: false
                            visible: root.section === "problems"
                            onChanged: { root.refreshProblems(); root.refreshSessions() }
                            onLeaving: root.leave()
                            onInspect: (kind, row, problem) => root.inspectResource(kind, row, problem)
                        }
                        ProblemsView {
                            id: filePage
                            anchors.fill: parent
                            app: controller
                            problems: root.problems
                            onOpenProblem: id => root.openProblem(id, "")
                            onLeaving: root.leave()
                            files: true
                            visible: root.section === "files"
                            onOpenFile: { root.chooseProject(true) }
                            onInspect: (kind, row, problem) => root.inspectResource(kind, row, problem)
                        }
                        RecordHistory {
                            id: records
                            problems: root.problems
                            onOpenProblem: (id, tab) => root.openProblem(id, tab)
                            onFollow: link => root.inspectResource(link.kind, {id: link.id, detail: link.model}, null)
                            onLeaving: root.leave()
                            property int generation: 0
                            anchors.fill: parent
                            app: controller
                            selected: ["artifacts", "experiments"].includes(root.section)
                            artifacts: root.section === "artifacts"
                            onInspect: (modelId, runId, point) => {
                                const inspectedProblem = problem
                                root.leave()
                                root.show("runs")
                                const target = workbench.item as WorkbenchView
                                if (!target) return
                                target.problem = inspectedProblem
                                target.inspectExperiment(modelId, runId, point)
                            }
                            onRequest: (operation, args) => {
                                pending = "history:" + (++generation)
                                controller.workbench(pending, operation, args)
                            }
                        }

                        ColumnLayout {
                            id: landing
                            visible: root.section === "home" && root.chatMode !== "hud"
                            anchors.centerIn: parent
                            width: Math.min(680, parent.width - 80)
                            spacing: 14
                            RowLayout {
                                Layout.leftMargin: 4
                                spacing: 10
                                Image { source: "../assets/brand/symbol-dark.svg"; sourceSize: Qt.size(32,32); Layout.preferredWidth: 32; Layout.preferredHeight: 32; fillMode: Image.PreserveAspectFit }
                                Text { color: Theme.text; font.pixelSize: Theme.sizeTitle; font.weight: Font.DemiBold; text: qsTr("Studio") }
                                Item { Layout.fillWidth: true }
                                Meta { text: qsTr("Local workspace") }
                            }
                            Rectangle {
                                Layout.fillWidth: true
                                implicitHeight: 64
                                radius: Theme.radius
                                color: Theme.surface
                                border.color: launcher.activeFocus ? Theme.mint : Theme.separator
                                RowLayout {
                                    anchors.fill: parent
                                    anchors.margins: 12
                                    IconImage { source: "../assets/icons/search.svg"; sourceSize: Qt.size(19,19); color: Theme.mint }
                                    TextField {
                                        id: launcher
                                        Layout.fillWidth: true
                                        background: null
                                        placeholderText: qsTr("Search…")
                                        Accessible.name: placeholderText
                                        color: Theme.text
                                        placeholderTextColor: Theme.muted
                                        font.pixelSize: Theme.sizeTitle
                                        onTextEdited: { commandPalette.openWith(text); clear() }
                                        onAccepted: commandPalette.open()
                                        onVisibleChanged: {
                                            if (visible) forceActiveFocus()
                                            else focus = false
                                        }
                                    }
                                    Keycap { sequence: root.keys("palette.open")[0] ?? "" }
                                }
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                Repeater {
                                    model: [{title: qsTr("New Problem"), action:{kind:"newProblem"}}, {title: qsTr("Formulations"), action:{kind:"section",section:"files"}}, {title: qsTr("Van loading sample"), action:{kind:"dispatch"}}, {title: qsTr("New session"), action:{kind:"newChat"}}]
                                    delegate: StudioButton {
                                        required property var modelData
                                        text: modelData.title
                                        kind: "quiet"
                                        Layout.fillWidth: true
                                        onClicked: root.go(modelData.action)
                                    }
                                }
                            }
                            Caption {
                                visible: text !== ""
                                text: root.listError
                                color: Theme.coral
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                wrapMode: Text.Wrap
                                elide: Text.ElideNone
                                Accessible.role: Accessible.AlertMessage
                                Accessible.name: text
                            }
                        }

                        Loader {
                            id: settingsView

                            anchors.fill: parent
                            // Kept once opened, so a page and its search survive
                            // a visit elsewhere.
                            active: root.section === "settings" || item !== null
                            visible: root.section === "settings"
                            sourceComponent: SettingsView {
                                app: controller
                                project: root.focused
                                approvalChat: root.activeChat
                                onEditApprovals: approvals.review()
                                conversation: root.chats.find(c => !c.pi && c.owner === root.focused.projectId) ?? idleChat
                                onRetryHermes: root.resumeChat(root.focused.projectId, root.focused.projectPath, "", false, false, null, false)
                            }
                        }
                        Component {
                            id: mathFactory
                            FormulationView {
                                id: mathPanel
                                onBookmarkChanged: root.saveAnalysis(mathPanel)
                                parent: root.detachedAnalysis === mathPanel ? analysisWindow.contentItem : contentArea
                                anchors.fill: parent
                                visible: root.detachedAnalysis === mathPanel || root.currentAnalysis === mathPanel
                                onOpenCandidate: (modelId, datasetId) => root.go({kind: "dataset", model: modelId, dataset: datasetId})
                            }
                        }
                        Component {
                            id: analysisFactory
                            CheckView {
                                id: loadPanel
                                onBookmarkChanged: root.saveAnalysis(loadPanel)
                                backKeys: root.detachedAnalysis === loadPanel ? root.keys("nav.back") : []
                                parent: root.detachedAnalysis === loadPanel ? analysisWindow.contentItem : contentArea
                                anchors.fill: parent
                                visible: root.detachedAnalysis === loadPanel || root.currentAnalysis === loadPanel
                            }
                        }
                        Loader {
                            id: workbench

                            anchors.fill: parent
                            property string destination: "models"
                            readonly property bool inCatalog: root.section === destination
                            active: inCatalog || item !== null
                            visible: inCatalog
                            sourceComponent: WorkbenchView {
                                app: controller
                                problems: root.problems
                                onOpenProblem: (id, tab) => root.openProblem(id, tab)
                                onOpenExperiment: (id, run) => root.openExperiment(id, run, problem, null)
                                onBeginExperiment: seed => root.openExperiment("", "", null, seed)
                                onOpenSource: (digest, name) => root.openVersion(digest, name, owner)
                                onLeaving: root.leave()
                                place: workbench.destination
                                onCreateModel: naming.begin(null, true)
                                onBrowseModels: root.navigate("models")
                                onCompose: args => {
                                    root.leave()
                                    root.show("runs")
                                    begin(args)
                                }
                                onNetworkSettings: root.openSettings("network")
                                onManageMaps: root.openSettings("data")
                            }
                        }
                    }
                }
                Repeater {
                    model: chatSurface.floating ? 9 : 0
                    delegate: Rectangle {
                        required property int index
                        x: chatSurface.x - index * 2
                        y: chatSurface.y + 6 - index * 2
                        width: chatSurface.width + index * 4
                        height: chatSurface.height + index * 4
                        radius: Theme.radius + index * 2
                        color: Qt.rgba(0, 0, 0, 0.095 - index * 0.01)
                    }
                }
                ChatSurface {
                    id: chatSurface
                    mode: globalPages.current ? "hidden" : root.chatMode === "beside" && stage.width < 1440 ? "hud" : root.chatMode
                    centerX: root.width / 2 - stage.x
                    title: root.chatTitle
                    running: root.activeChat.busy
                    reduced: controller.reduceMotion
                    compact: !loadCheck.visible && !transcript.count && !root.activeChat.pendingApproval && !root.activeChat.question && !skillHints.visible && composer.contentHeight < 54
                    readonly property string contextName: root.projects.find(p => p.id === root.activeChat.owner)?.name || root.activeChat.folderPath.split(/[\\/]/).pop() || qsTr("No directory")
                    readonly property string workspace: root.activeChat.folderPath || qsTr("No directory")
                    readonly property string connectionState: root.activeChat === idleChat ? qsTr("No active chat")
                        : root.activeChat.backendState === "ready" ? qsTr("Connected")
                        : root.activeChat.backendState === "reconnecting" ? qsTr("Reconnecting")
                        : root.activeChat.backendState === "connecting" ? qsTr("Connecting") : qsTr("Offline")
                    pi: root.activeChat.pi
                    status: [root.activeChat.model, root.activeChat.backendState === "ready" ? root.chatStatus : connectionState].filter(Boolean).join("  ·  ")
                    onChangeMode: next => root.chatMode = next
                    Rectangle {
                        Layout.fillWidth: true
                        visible: !chatSurface.floating
                        Layout.preferredHeight: 48
                        color: "transparent"

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: Theme.space(6)
                            anchors.rightMargin: Theme.space(6)
                            spacing: Theme.space(3)

                            TextField {
                                id: renaming
                                visible: false
                                Layout.fillWidth: true
                                Accessible.name: qsTr("Conversation title")
                                onAccepted: {
                                    root.activeChat.rename(text)
                                    visible = false
                                }
                                Keys.onEscapePressed: visible = false
                            }
                            StudioButton {
                                kind: "quiet"
                                text: renaming.visible ? qsTr("Cancel") : qsTr("Rename")
                                enabled: root.activeChat.backendState === "ready"
                                onClicked: {
                                    renaming.text = root.activeChat.title
                                    renaming.visible = !renaming.visible
                                    if (renaming.visible) renaming.forceActiveFocus()
                                }
                            }
                            Item { Layout.fillWidth: true; visible: !renaming.visible }
                            StudioButton {
                                kind: "quiet"
                                visible: !root.activeChat.pi && !renaming.visible && transcript.count > 0
                                enabled: root.activeChat.backendState === "ready" && !root.activeChat.busy
                                text: qsTr("History")
                                onClicked: root.activeChat.historyAction("inspect", "", "")
                            }
                            StudioButton {
                                id: usageButton
                                readonly property var stats: JSON.parse(root.activeChat.usage || "{}")
                                visible: !renaming.visible && root.activeChat.usage !== ""
                                kind: "quiet"
                                text: qsTr("%1 tokens").arg(stats.total ?? "—")
                                checkable: true
                                onVisibleChanged: if (!visible) checked = false
                            }
                            // The model pick: the owner's catalog, session-scoped.
                            AbstractButton {
                                id: modelPick

                                visible: !renaming.visible && root.activeChat.model !== ""
                                Layout.maximumWidth: 220
                                hoverEnabled: true
                                text: root.activeChat.model
                                Accessible.name: qsTr("Model: %1 · pick").arg(text)
                                enabled: root.activeChat.backendState === "ready" && !root.activeChat.busy
                                         && !root.activeChat.modelWarning && modelMenu.count > 0
                                onClicked: modelMenu.popup()
                                contentItem: RowLayout {
                                    spacing: Theme.space(1)
                                    Meta {
                                        color: modelPick.hovered ? Theme.text : Theme.muted
                                        elide: Text.ElideRight
                                        Layout.maximumWidth: 190
                                        text: modelPick.text + " ▾"
                                    }
                                }
                                background: Rectangle {
                                    color: modelPick.hovered ? Theme.hover : "transparent"
                                    radius: Theme.radius
                                }
                                Menu {
                                    id: modelMenu
                                    width: 320
                                    Repeater {
                                        model: {
                                            try {
                                                const catalog = JSON.parse(root.activeChat.models || "{}")
                                                const rows = []
                                                for (const provider of catalog.providers ?? [])
                                                    for (const model of provider.models ?? [])
                                                        rows.push({provider: provider.slug, name: provider.name,
                                                                   model: model, current: root.activeChat.model === model})
                                                return rows
                                            } catch (err) {
                                                return []
                                            }
                                        }
                                        delegate: MenuItem {
                                            required property var modelData
                                            text: modelData.model + "  ·  " + modelData.name
                                            checkable: true
                                            checked: modelData.current
                                            Accessible.name: qsTr("%1 by %2").arg(modelData.model).arg(modelData.name)
                                            onTriggered: root.activeChat.pickModel(modelData.provider, modelData.model)
                                        }
                                    }
                                }
                            }
                        }

                        Rectangle {
                            anchors.bottom: parent.bottom
                            color: Theme.separator
                            height: 1
                            width: parent.width
                        }
                    }
                    GridLayout {
                        Layout.fillWidth: true
                        Layout.margins: Theme.space(4)
                        visible: usageButton.checked && usageButton.visible
                        columns: chatSurface.width > 960 ? 4 : 2
                        Repeater {
                            model: [[qsTr("Input"), "input"], [qsTr("Output"), "output"], [qsTr("Reasoning"), "reasoning"],
                                    [qsTr("API calls"), "calls"], [qsTr("Context (%)"), "context_percent"],
                                    [qsTr("Cache hits (%)"), "cache_hit_pct"], [qsTr("Tokens/s"), "avg_tps"], [qsTr("Latency (s)"), "avg_latency_s"]]
                            delegate: Caption {
                                required property var modelData
                                visible: usageButton.stats[modelData[1]] !== undefined
                                text: modelData[0] + "   " + (usageButton.stats[modelData[1]] ?? "")
                            }
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.space(4)
                        Layout.rightMargin: Theme.space(4)
                        visible: root.activeChat.modelWarning !== ""
                        Caption {
                            Layout.fillWidth: true
                            text: root.activeChat.modelWarning
                            textFormat: Text.PlainText
                            wrapMode: Text.Wrap
                        }
                        StudioButton {
                            kind: "quiet"
                            text: qsTr("Cancel")
                            onClicked: root.activeChat.answerModelWarning(false)
                        }
                        StudioButton {
                            text: qsTr("Switch model")
                            enabled: !root.activeChat.busy && root.activeChat.backendState === "ready"
                            onClicked: root.activeChat.answerModelWarning(true)
                        }
                    }
                    LoadCheck {
                        id: loadCheck
                        readonly property var space: root.workspaces.find(w => w.projectId === root.activeChat.owner)
                        analysis: space?.analysis ?? null
                        Layout.fillWidth: true
                        Layout.maximumWidth: 640
                        Layout.alignment: Qt.AlignHCenter
                        Layout.margins: 12
                        onOpen: originalPlan => {
                            root.focused = space
                            root.navigate("dispatch")
                            analysis.showPlan(originalPlan)
                            root.chatMode = "beside"
                        }
                    }
                    Item {
                        clip: true
                        Layout.fillHeight: true
                        Layout.fillWidth: true
                        TranscriptView {
                            id: transcript

                            anchors.bottom: parent.bottom
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.top: parent.top
                            anchors.topMargin: Theme.space(4)
                            Accessible.name: qsTr("Conversation")
                            Accessible.role: Accessible.List
                            bottomMargin: Theme.space(4)
                            clip: true
                            model: root.activeChat
                            spacing: Theme.space(4)
                            visible: count > 0

                            delegate: Item {
                                id: entry

                                required property string kind
                                required property string text
                                required property bool streaming
                                required property string toolId
                                required property string status
                                required property string files
                                // Runs the reply names as ::solverforge-studio{run="…"}
                                // directives (or the form earlier conversations used):
                                // drawn as cards once the reply is complete, untrusted
                                // ids dropped rather than guessed.
                                readonly property var runs: {
                                    if (kind === "user" || streaming || kind === "tool" || kind === "reasoning")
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

                                height: entry.kind === "tool" ? toolLine.height : bubble.height
                                width: ListView.view.width

                                ToolActivity {
                                    id: toolLine
                                    anchors.horizontalCenter: parent.horizontalCenter
                                    visible: entry.kind === "tool"
                                    width: Math.min(880, entry.width - Theme.space(12))
                                    label: entry.text
                                    phase: entry.status
                                }

                                Rectangle {
                                    id: bubble

                                    readonly property bool mine: entry.kind === "user"

                                    anchors.horizontalCenter: parent.horizontalCenter
                                    border.color: entry.kind === "notice" ? Theme.separator : "transparent"
                                    border.width: 1
                                    color: mine ? Theme.raised : "transparent"
                                    height: (author.visible ? author.height : who.visible ? who.implicitHeight + who.anchors.topMargin : 0)
                                            + body.anchors.topMargin + body.implicitHeight + cards.anchors.topMargin
                                            + cards.implicitHeight + (mine || entry.kind === "notice" ? Theme.space(3) : 0)
                                    radius: Theme.radius
                                    visible: entry.kind !== "tool"
                                    width: Math.min(880, entry.width - Theme.space(12))

                                    HarnessIcon {
                                        id: author
                                        visible: entry.kind === "assistant"
                                        pi: root.activeChat.pi
                                    }
                                    Text {
                                        id: who

                                        anchors.left: parent.left
                                        anchors.leftMargin: bubble.mine ? Theme.space(4) : 0
                                        anchors.right: parent.right
                                        anchors.rightMargin: anchors.leftMargin
                                        textFormat: Text.PlainText
                                        wrapMode: Text.Wrap
                                        anchors.top: parent.top
                                        anchors.topMargin: bubble.mine ? Theme.space(2) : 0
                                        color: Theme.faint
                                        font.pixelSize: Theme.sizeMeta
                                        font.weight: Font.Medium
                                        text: entry.kind === "user"
                                              ? (entry.files !== ""
                                                 ? qsTr("You · attached %1").arg(entry.files.split("\u001F").join(", "))
                                                 : qsTr("You"))
                                              : entry.kind === "reasoning" ? qsTr("Thinking")
                                              : ""
                                        visible: text !== ""
                                    }

                                    ChatMessage {
                                        id: body
                                        anchors.left: parent.left
                                        anchors.leftMargin: bubble.mine || entry.kind === "notice" ? Theme.space(4) : 0
                                        anchors.right: parent.right
                                        anchors.rightMargin: anchors.leftMargin
                                        anchors.top: author.visible ? author.bottom : who.visible ? who.bottom : parent.top
                                        anchors.topMargin: author.visible || who.visible ? Theme.space(1) : Theme.space(2)
                                        roleName: entry.kind
                                        mono: controller.monoFamily
                                        typeface: controller.bodyFamily
                                        streaming: entry.streaming
                                        written: entry.shown
                                        blocks: entry.kind === "assistant" ? JSON.parse(root.activeChat.messageBlocks(entry.shown))
                                            : [{kind: "plain", text: entry.shown}]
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
                        Vacancy {
                            anchors.fill: parent
                            visible: !chatSurface.floating && transcript.count === 0
                            // The header already names the conversation; an empty
                            // one is named by what it is about.
                            title: qsTr("New conversation")
                            note: root.activeChat.backendDetail || root.chatStatus
                            noteMono: !!root.activeChat.backendDetail
                            noteColor: root.focused.projectStatus === "" ? Theme.faint : Theme.coral
                        }
                    }

                    // A pending approval from the gateway: allow once or deny.
                    Rectangle {
                        Layout.alignment: Qt.AlignHCenter
                        Layout.bottomMargin: Theme.space(2)
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.space(6)
                        Layout.maximumWidth: 960
                        Layout.preferredHeight: Math.max(52, Math.min(160, approvalDetails.implicitHeight + 20))
                        Layout.rightMargin: Theme.space(6)
                        Accessible.name: qsTr("Approval requested: %1").arg(root.activeChat.pendingApproval)
                        border.color: Theme.amber
                        border.width: 1
                        color: Theme.surface
                        radius: Theme.radius
                        visible: root.activeChat.pendingApproval !== ""

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: Theme.space(4)
                            anchors.rightMargin: Theme.space(2)
                            spacing: Theme.space(2)

                            Flickable {
                                Layout.fillWidth: true
                                Layout.fillHeight: true
                                Layout.topMargin: 10
                                Layout.bottomMargin: 10
                                clip: true
                                contentHeight: approvalDetails.implicitHeight
                                boundsBehavior: Flickable.StopAtBounds
                                ScrollBar.vertical: ScrollBar {}
                                TextEdit {
                                    id: approvalDetails
                                    width: parent.width - 12
                                    readOnly: true
                                    selectByMouse: true
                                    wrapMode: TextEdit.Wrap
                                    textFormat: TextEdit.PlainText
                                    color: Theme.text
                                    font.pixelSize: Theme.sizeUi
                                    text: qsTr("Approval needed · %1").arg(root.activeChat.pendingApproval)
                                    onTextChanged: cursorPosition = 0
                                    TextActions { editor: approvalDetails }
                                }
                            }

                            StudioButton {
                                kind: "secondary"
                                text: qsTr("Deny")
                                onClicked: root.activeChat.respond("deny")
                            }

                            StudioButton {
                                kind: "primary"
                                text: qsTr("Allow once")
                                onClicked: root.activeChat.respond("once")
                            }
                        }
                    }

                    // The agent's open question: pick a choice or answer in words.
                    Rectangle {
                        id: questionCard
                        property var pickedChoices: []
                        readonly property var asked: root.activeChat.question ? JSON.parse(root.activeChat.question) : null
                        onAskedChanged: pickedChoices = []
                        Layout.alignment: Qt.AlignHCenter
                        Layout.bottomMargin: Theme.space(2)
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.space(6)
                        Layout.maximumWidth: 960
                        Layout.preferredHeight: questionColumn.implicitHeight + Theme.space(6)
                        Layout.rightMargin: Theme.space(6)
                        Accessible.name: qsTr("Question: %1").arg(asked?.question ?? "")
                        border.color: Theme.mint
                        border.width: 1
                        color: Theme.surface
                        radius: Theme.radius
                        visible: !!asked

                        ColumnLayout {
                            id: questionColumn
                            anchors.fill: parent
                            anchors.margins: Theme.space(3)
                            spacing: Theme.space(2)
                            Text {
                                Layout.fillWidth: true
                                color: Theme.text
                                font.pixelSize: Theme.sizeUi
                                wrapMode: Text.WordWrap
                                text: questionCard.asked?.question ?? ""
                            }
                            Flow {
                                Layout.fillWidth: true
                                spacing: Theme.space(2)
                                Repeater {
                                    model: questionCard.asked?.choices ?? []
                                    delegate: StudioButton {
                                        id: choiceButton
                                        required property string modelData
                                        readonly property bool picked:
                                            questionCard.asked?.multi === true
                                            && (questionCard.pickedChoices ?? []).includes(modelData)
                                        checkable: questionCard.asked?.multi === true
                                        checked: picked
                                        kind: checked ? "primary" : "secondary"
                                        text: modelData
                                        onToggled: {
                                            if (questionCard.asked?.multi !== true)
                                                return
                                            const picked = (questionCard.pickedChoices ?? [])
                                                .filter(c => c !== modelData)
                                            questionCard.pickedChoices =
                                                checked ? picked.concat(modelData) : picked
                                        }
                                        onClicked: {
                                            if (questionCard.asked?.multi !== true)
                                                root.activeChat.answer(modelData)
                                        }
                                    }
                                }
                            }
                            RowLayout {
                                visible: questionCard.asked?.multi === true
                                Layout.fillWidth: true
                                Caption {
                                    Layout.fillWidth: true
                                    text: qsTr("Pick any, then send.")
                                }
                                StudioButton {
                                    kind: "primary"
                                    text: qsTr("Send")
                                    enabled: (questionCard.pickedChoices ?? []).length > 0
                                    onClicked: root.activeChat.answer(
                                        questionCard.pickedChoices.join(", "))
                                }
                            }
                            Caption { text: qsTr("Or type an answer below and press Enter.") }
                        }
                    }

                    // Skills the backend advertises, offered while typing a /command.
                    Flow {
                        id: skillHints
                        readonly property string typed: composer.text.startsWith("/") && !composer.text.includes(" ")
                                                        ? composer.text.slice(1).toLowerCase() : ""
                        readonly property var matches: !composer.text.startsWith("/") || composer.text.includes(" ") ? []
                            : ["solverforge-workbench", "reload mcp"].concat(JSON.parse(root.activeChat.skills || "[]")).filter(n => n.includes(typed)).slice(0, 8)
                        Layout.alignment: Qt.AlignHCenter
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.space(6)
                        Layout.maximumWidth: 960
                        Layout.rightMargin: Theme.space(6)
                        spacing: Theme.space(2)
                        visible: matches.length > 0
                        Repeater {
                            model: skillHints.matches
                            delegate: StudioButton {
                                required property string modelData
                                kind: "quiet"
                                text: "/" + modelData
                                onClicked: {
                                    composer.text = "/" + modelData + " "
                                    composer.cursorPosition = composer.text.length
                                    composer.forceActiveFocus()
                                }
                            }
                        }
                    }

                    StudioButton {
                        visible: root.activeChat.changedFolder
                        Layout.alignment: Qt.AlignHCenter
                        text: qsTr("Files changed · Keep draft and clear old selection")
                        onClicked: {
                            root.activeChat.scope = null
                            root.activeChat.changedFolder = false
                            composer.forceActiveFocus()
                        }
                    }
                    // The owner's queued input, paused when a Stop held it.
                    Rectangle {
                        id: queuePanel

                        readonly property var queue: {
                            try {
                                return JSON.parse(root.activeChat.queue || "{}")
                            } catch (err) {
                                return {}
                            }
                        }
                        readonly property bool held: queue.held === true
                        readonly property var rows: queue.rows ?? []

                        visible: rows.length > 0
                        Layout.bottomMargin: Theme.space(2)
                        Layout.fillWidth: true
                        Layout.leftMargin: chatSurface.floating ? 12 : Theme.space(6)
                        Layout.maximumWidth: 960
                        Layout.alignment: Qt.AlignHCenter
                        Layout.preferredHeight: queueColumn.implicitHeight + Theme.space(6)
                        Layout.rightMargin: chatSurface.floating ? 12 : Theme.space(6)
                        color: Theme.raised
                        radius: Theme.radius

                        ColumnLayout {
                            id: queueColumn

                            anchors.fill: parent
                            anchors.margins: Theme.space(3)
                            spacing: Theme.space(1)

                            RowLayout {
                                Layout.fillWidth: true
                                Meta {
                                    color: Theme.text
                                    font.weight: Font.Medium
                                    text: qsTr("Queued · %1").arg(queuePanel.rows.length)
                                }
                                Meta {
                                    color: Theme.amber
                                    text: queuePanel.held ? qsTr("Paused") : ""
                                }
                                Item { Layout.fillWidth: true }
                                StudioButton {
                                    kind: "quiet"
                                    text: qsTr("Send now")
                                    visible: queuePanel.held
                                    onClicked: root.activeChat.resumeQueue()
                                }
                            }
                            Repeater {
                                model: queuePanel.rows
                                delegate: RowLayout {
                                    id: queuedRow

                                    required property var modelData
                                    Layout.fillWidth: true
                                    Caption {
                                        Layout.fillWidth: true
                                        elide: Text.ElideRight
                                        text: queuedRow.modelData.text
                                    }
                                    Meta { text: queuePanel.held ? qsTr("paused") : qsTr("queued") }
                                    StudioButton {
                                        kind: "quiet"
                                        text: qsTr("Remove")
                                        onClicked: root.activeChat.cancelQueued(queuedRow.modelData.id)
                                    }
                                }
                            }
                        }
                        Accessible.name: qsTr("Queued messages")
                    }

                    Caption {
                        visible: filePicker.issue !== "" && filePicker.ownerChat === root.activeChat
                        text: filePicker.issue
                        color: Theme.coral
                    }
                    RowLayout {
                        id: recoveryRow
                        readonly property var item: root.activeChat.recovery[0]
                        visible: !!item
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.space(4)
                        Layout.rightMargin: Theme.space(4)
                        Caption {
                            Layout.fillWidth: true
                            wrapMode: Text.Wrap
                            maximumLineCount: 3
                            elide: Text.ElideRight
                            textFormat: Text.PlainText
                            text: !recoveryRow.item ? "" : (recoveryRow.item.unknown
                                ? qsTr("Delivery unknown. Check the resumed transcript and queue before restoring.")
                                : qsTr("Not sent: %1").arg(recoveryRow.item.reason)) + "\n" + recoveryRow.item.text
                        }
                        StudioButton {
                            text: qsTr("Dismiss")
                            kind: "quiet"
                            onClicked: root.activeChat.recovery = root.activeChat.recovery.slice(1)
                        }
                        StudioButton {
                            enabled: !composer.text && !root.pendingFiles.length && root.activeChat.backendState === "ready"
                            text: recoveryRow.item?.unknown ? qsTr("Checked · restore draft") : qsTr("Restore draft")
                            onClicked: {
                                const record = recoveryRow.item
                                composer.text = record.text
                                root.activeChat.files = record.files
                                root.activeChat.recovery = root.activeChat.recovery.slice(1)
                                composer.forceActiveFocus()
                            }
                        }
                    }
                    // The selection this message is about, as typed tags.
                    Flow {
                        visible: !!root.activeChat.scope
                        Layout.alignment: Qt.AlignHCenter
                        Layout.fillWidth: true
                        Layout.leftMargin: chatSurface.floating ? 12 : Theme.space(6)
                        Layout.maximumWidth: 960
                        Layout.rightMargin: chatSurface.floating ? 12 : Theme.space(6)
                        spacing: Theme.space(1)
                        Repeater {
                            model: root.activeChat.scope?.tags ?? []
                            delegate: Rectangle {
                                id: tag
                                required property var modelData
                                height: tagRow.implicitHeight + Theme.space(2)
                                width: tagRow.implicitWidth + Theme.space(4)
                                color: Theme.raised
                                border.color: Theme.separator
                                radius: Theme.radius
                                Accessible.role: Accessible.StaticText
                                Accessible.name: modelData[0] + " " + modelData[1]
                                RowLayout {
                                    id: tagRow
                                    anchors.centerIn: parent
                                    spacing: Theme.space(1)
                                    Meta { text: tag.modelData[0] }
                                    Meta { text: tag.modelData[1]; color: Theme.text; font.family: controller.monoFamily }
                                }
                            }
                        }
                        StudioButton {
                            kind: "quiet"
                            implicitHeight: 26
                            text: "×"
                            Accessible.name: qsTr("Clear selection")
                            onClicked: root.activeChat.scope = null
                        }
                    }
                    // Files chosen for the next send, as removable chips.
                    Flow {
                        visible: root.pendingFiles.length > 0
                        Layout.alignment: Qt.AlignHCenter
                        Layout.fillWidth: true
                        Layout.leftMargin: chatSurface.floating ? 12 : Theme.space(6)
                        Layout.maximumWidth: 960
                        Layout.rightMargin: chatSurface.floating ? 12 : Theme.space(6)
                        spacing: Theme.space(1)
                        Repeater {
                            model: root.pendingFiles
                            delegate: Rectangle {
                                id: chip
                                required property string modelData
                                readonly property string name: modelData.split("/").pop()
                                height: chipRow.implicitHeight + Theme.space(2)
                                width: chipRow.implicitWidth + Theme.space(4)
                                color: Theme.raised
                                radius: Theme.radius
                                RowLayout {
                                    id: chipRow
                                    anchors.centerIn: parent
                                    spacing: Theme.space(1)
                                    Meta { text: chip.name; color: Theme.text }
                                    Meta { text: "×"; color: Theme.faint }
                                }
                                TapHandler {
                                    onTapped: root.activeChat.files =
                                        root.pendingFiles.filter(f => f !== chip.modelData)
                                }
                            }
                        }
                    }

                    // Anchored multiline composer.
                    Rectangle {
                        Layout.bottomMargin: chatSurface.floating ? 12 : Theme.space(4)
                        Layout.fillWidth: true
                        Layout.leftMargin: chatSurface.floating ? 12 : Theme.space(6)
                        Layout.maximumWidth: 960
                        Layout.alignment: Qt.AlignHCenter
                        Layout.preferredHeight: Math.min(chatSurface.height * 0.64, Math.max(110, composer.contentHeight + 78))
                        Layout.rightMargin: chatSurface.floating ? 12 : Theme.space(6)
                        border.color: chatSurface.floating ? "transparent" : composer.activeFocus ? Theme.mint : Theme.separator
                        border.width: 1
                        color: Theme.raised
                        radius: Theme.radius
                        RunningBorder { running: root.activeChat.busy && !chatSurface.floating; reduced: controller.reduceMotion }

                        ScrollView {
                            anchors.bottom: send.top
                            anchors.left: parent.left
                            anchors.margins: Theme.space(2)
                            anchors.right: parent.right
                            anchors.top: parent.top
                            clip: true
                            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                            TextArea {
                                id: composer
                                    onTextChanged: if (root.activeChat !== idleChat) root.activeChat.draft = text
                                    Keys.onPressed: event => {
                                        if (!event.matches(StandardKey.Paste)) return
                                        const image = controller.clipboardImage()
                                        if (image) {
                                            root.activeChat.files = root.pendingFiles.concat(image)
                                            event.accepted = true
                                        }
                                    }
                                    Accessible.name: qsTr("Message")
                                    background: null
                                    color: Theme.text
                                    font.pixelSize: Theme.sizeBody
                                    enabled: root.activeChat !== idleChat
                                    placeholderText: root.activeChat.backendState !== "ready" ? qsTr("Write a draft…")
                                                     : root.activeChat.question !== "" ? qsTr("Answer the question…")
                                                     : root.activeChat.pi ? qsTr("Ask about the model, a run, or a decision")
                                      : qsTr("Ask about the model, a run, or a decision · / for skills")
                                    // Esc halts the turn unless it waits on the user.
                                    Keys.onEscapePressed: event => {
                                        if (root.activeChat.busy && root.activeChat.pendingApproval === "" && root.activeChat.question === "")
                                            root.activeChat.stop()
                                        else
                                            event.accepted = false
                                    }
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
                        }

                        AbstractButton {
                            id: attach

                            anchors.bottom: parent.bottom
                            anchors.left: parent.left
                            anchors.margins: Theme.space(2)
                            height: 34
                            hoverEnabled: true
                            width: 34
                            Accessible.name: text
                            ToolTip.visible: hovered
                            ToolTip.text: text
                            text: qsTr("Attach files")
                            background: Rectangle { radius: Theme.radius; color: attach.hovered ? Theme.hover : "transparent" }
                            contentItem: Item {
                                IconImage {
                                    anchors.centerIn: parent
                                    source: "../assets/icons/paperclip.svg"
                                    sourceSize: Qt.size(19, 19)
                                    color: Theme.muted
                                }
                            }
                            onClicked: {
                                if (Qt.platform.os === "wasm") {
                                    filePicker.ownerChat = root.activeChat
                                    filePicker.issue = ""
                                    controller.workbench("browser:images", "workbench.browser_images", "{}")
                                } else filePicker.open()
                            }
                        }

                        AbstractButton {
                            id: contextPicker
                            anchors.left: attach.right
                            anchors.verticalCenter: attach.verticalCenter
                            height: 34
                            width: Math.min(implicitWidth, (send.x - x) * 0.4)
                            implicitWidth: folderCaption.implicitWidth + 58
                            hoverEnabled: true
                            text: root.activeChat.folderPath ? chatSurface.contextName : qsTr("Choose directory")
                            Accessible.name: qsTr("Directory: %1").arg(chatSurface.workspace)
                            ToolTip.text: chatSurface.workspace
                            ToolTip.visible: !folderOptions.visible && (hovered || visualFocus)
                            enabled: !root.activeChat.busy && !transcript.count && !root.activeChat.scope && !root.activeChat.files.length && root.activeChat !== idleChat
                            background: Rectangle { radius: Theme.radius; color: contextPicker.hovered ? Theme.hover : "transparent"; border.color: contextPicker.visualFocus ? Theme.mint : "transparent" }
                            contentItem: RowLayout {
                                spacing: 6
                                Item { Layout.preferredWidth: 2 }
                                IconImage { source: "../assets/icons/folder.svg"; sourceSize: Qt.size(16,16); color: Theme.muted }
                                Caption { id: folderCaption; Layout.fillWidth: true; elide: Text.ElideMiddle; text: contextPicker.text; color: Theme.text }
                                IconImage { source: "../assets/icons/chevron-down.svg"; sourceSize: Qt.size(14,14); color: Theme.muted }
                            }
                            onClicked: { root.refreshProjects(); folderOptions.popup(0, -folderOptions.implicitHeight - 8) }
                            Menu {
                                id: folderOptions
                                width: Math.min(310, chatSurface.width - 80)
                                height: Math.min(root.height * 0.5, implicitHeight)
                                MenuItem {
                                    text: Qt.platform.os === "wasm" ? qsTr("Upload directory copy…") : qsTr("Choose directory…")
                                    onTriggered: Qt.platform.os === "wasm" ? chatFolder.accepted() : chatFolder.open()
                                }
                                MenuItem { text: qsTr("No directory"); enabled: !!root.activeChat.owner; onTriggered: root.chatIn("", "") }
                                MenuSeparator { visible: root.projects.length > 0 }
                                Repeater {
                                    model: root.projects
                                    delegate: MenuItem {
                                        required property var modelData
                                        text: modelData.data_dir.split(/[\\/]/).pop()
                                        ToolTip.delay: 900
                                        ToolTip.visible: hovered
                                        ToolTip.text: modelData.data_dir
                                        checked: modelData.id === root.activeChat.owner
                                        onTriggered: if (!checked) root.chatIn(modelData.id, modelData.data_dir)
                                    }
                                }
                            }
                        }
                        StudioButton {
                            id: sessionProblem
                            anchors.left: contextPicker.right
                            anchors.verticalCenter: attach.verticalCenter
                            readonly property var linked: root.chatProblems(root.activeChat)
                            text: linked.length ? linked.map(p => p.name).join(", ") : qsTr("Problem")
                            kind: "quiet"
                            width: Math.min(implicitWidth, Math.max(0, (send.x - x) * 0.55))
                            enabled: !!root.activeChat.bindingId && !root.activeChat.busy
                            onClicked: { root.refreshProblems(); problemMenu.popup(0, -problemMenu.height - 8) }
                            Menu {
                                id: problemMenu
                                height: Math.min(root.height * 0.5, implicitHeight)
                                MenuItem { text: qsTr("Problems"); onTriggered: root.navigate("problems") }
                                MenuSeparator {}
                                Repeater {
                                    model: root.problems
                                    delegate: MenuItem {
                                        required property var modelData
                                        text: modelData.name
                                        checked: sessionProblem.linked.some(p => p.id === modelData.id)
                                        onTriggered: controller.workbench("chat-link:" + root.activeChat.bindingId, checked ? "problem.unlink" : "problem.link", JSON.stringify({problem:modelData.id, kind:"session", target:root.activeChat.bindingId}))
                                    }
                                }
                            }
                        }
                        Text {
                            anchors.left: sessionProblem.right
                            anchors.leftMargin: Theme.space(2)
                            anchors.verticalCenter: send.verticalCenter
                            font.pixelSize: Theme.sizeMeta
                            color: Theme.muted
                            elide: Text.ElideRight
                            text: root.localCommand ? qsTr("Local command · status, models or runs · Enter to run")
                                  : send.intent === "stop" ? qsTr("%1 is working · Enter or Esc stops").arg(root.harnessName(root.activeChat.pi))
                                  : send.intent === "redirect" ? qsTr("Enter redirects this turn · Esc stops")
                                  : send.intent === "steer" ? qsTr("Enter steers this turn · Esc stops")
                                  : send.intent === "queue" ? qsTr("Enter queues it for the next turn")
                                  : root.activeChat.busy ? qsTr("%1 is working…").arg(root.harnessName(root.activeChat.pi))
                                  : root.activeChat.backendState === "ready" ? qsTr("Enter sends · Shift+Enter starts a new line")
                                  : root.activeChat.backendState === "unavailable" ? qsTr("Draft only · %1 is unavailable").arg(root.harnessName(root.activeChat.pi)) : root.activeChat.backendDetail
                            width: Math.max(0, send.x - x - 8)
                        }

                        AbstractButton {
                            id: send

                            anchors.bottom: parent.bottom
                            anchors.margins: Theme.space(2)
                            anchors.right: parent.right
                            // Re-read whenever an input of the send rule changes.
                            readonly property string intent: {
                                const inputs = [root.activeChat.busy, root.activeChat.question, root.activeChat.pendingApproval, root.activeChat.busyInputMode]
                                return root.pendingFiles.length && root.activeChat.busy && !root.activeChat.question
                                    ? "queue" : inputs && root.activeChat.sendAction(composer.text)
                            }
                            enabled: root.localCommand || (root.activeChat.backendState === "ready" && (intent === "stop" || composer.text.trim() !== "" || root.pendingFiles.length > 0))
                            width: 34
                            height: 34
                            hoverEnabled: true
                            Accessible.name: text
                            ToolTip.visible: hovered
                            ToolTip.text: text
                            background: Rectangle { radius: Theme.radius; color: send.enabled ? (send.hovered ? Qt.lighter(Theme.mint, 1.12) : Theme.mint) : Theme.separator }
                            contentItem: Item {
                                IconImage {
                                    anchors.centerIn: parent
                                    source: send.intent === "stop" ? "../assets/icons/square.svg" : "../assets/icons/arrow-up.svg"
                                    sourceSize: Qt.size(19, 19)
                                    color: send.enabled ? Theme.mintInk : Theme.muted
                                }
                            }
                            text: root.localCommand ? qsTr("Run locally") : ({answer: qsTr("Answer"), stop: qsTr("Stop"), redirect: qsTr("Redirect"),
                                    steer: qsTr("Steer"), queue: qsTr("Queue")})[intent] ?? qsTr("Send")
                            onClicked: root.sendDraft()
                        }
                    }
                }
                AbstractButton {
                    id: pill
                    RunningBorder { running: root.activeChat.busy; reduced: controller.reduceMotion }
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                    anchors.margins: 16
                    visible: !globalPages.current && root.chatMode === "pill"
                    width: Math.min(330, label.implicitWidth + 34)
                    height: 40
                    hoverEnabled: true
                    text: root.chatStatus + " · " + root.chatTitle
                    Accessible.name: qsTr("Restore chat: %1").arg(text)
                    onClicked: root.chatMode = "hud"
                    background: Rectangle { radius: Theme.radius; color: pill.hovered ? Theme.hover : Theme.surface; border.color: Theme.mint }
                    contentItem: Caption { id: label; text: pill.text; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; leftPadding: 12; rightPadding: 12; color: Theme.text }
                }
            }
        }

        // Status bar: backend, execution host, jobs.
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

                HarnessIcon { pi: root.activeChat.pi; Layout.alignment: Qt.AlignVCenter }
                StatusItem {
                    filled: root.activeChat.backendState === "ready"
                    tone: root.activeChat.backendState === "ready" ? Theme.mint
                          : root.activeChat.backendState === "connecting" ? Theme.amber
                          : root.activeChat.backendState === "" || root.activeChat.backendState === "offline" ? Theme.faint
                          : Theme.coral
                    value: chatSurface.connectionState
                }
                StatusItem {
                    visible: root.activeChat !== idleChat && !root.activeChat.pi
                    label: qsTr("Gateway")
                    value: root.activeChat.host === "legacy" ? qsTr("Enter an address") : root.activeChat.host || qsTr("this computer")
                    textLimit: Math.min(300, root.width * 0.18)
                }

                StatusItem {
                    visible: root.activeChat.backendState === "ready"
                    label: root.activeChat.pi ? qsTr("Runtime") : qsTr("Profile")
                    value: root.activeChat.backendDetail
                    textLimit: Math.min(290, root.width * 0.18)
                }

                StatusItem {
                    id: approvalStatus
                    link: true
                    onClicked: approvals.review()
                    label: qsTr("Approvals")
                    tone: root.activeChat.approvalMode === "off" ? Theme.amber : Theme.faint
                    value: root.activeChat.approvalMode + " ▾"
                    visible: !root.activeChat.pi && root.activeChat.backendState === "ready"
                }

                StatusItem {
                    readonly property bool waiting: root.waitingChats.length > 0
                    readonly property var targets: waiting ? root.waitingChats : root.workingChats
                    visible: targets.length > 0
                    filled: true
                    label: waiting ? qsTr("Needs input") : qsTr("Working")
                    value: String(targets.length)
                    tone: waiting ? Theme.amber : Theme.mint
                    link: true
                    onClicked: {
                        const chat = targets[0]
                        if (chat?.bindingId) root.resumeChat(chat.owner, chat.folderPath, chat.bindingId, false, true, chat.host, chat.pi)
                    }
                }
                StatusItem {
                    filled: true
                    label: qsTr("Solver host")
                    tone: Theme.mint
                    value: controller.executionHost === "local" ? qsTr("this computer") : controller.executionHost
                }

                // The activity chip: solves running and waiting; it opens
                // all runs.
                StatusItem {
                    filled: controller.activeJobs > 0
                    label: qsTr("Jobs")
                    tone: controller.activeJobs + controller.queuedJobs > 0 ? Theme.amber : Theme.faint
                    value: controller.queuedJobs > 0
                           ? qsTr("%1 solving · %2 waiting").arg(controller.activeJobs).arg(controller.queuedJobs)
                           : controller.activeJobs > 0 ? qsTr("%1 solving").arg(controller.activeJobs) : "0"
                    link: true
                    onClicked: root.navigate("runs")
                }

                Item {
                    Layout.fillWidth: true
                }

            }
        }
    }
}
