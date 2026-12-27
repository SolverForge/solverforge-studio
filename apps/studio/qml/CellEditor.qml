pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// Edits one cell of a run being put together, over that cell: type to
// narrow, arrows to move, Enter to choose, Escape to leave it as it was.
// Records that do not fit the other choices stay listed and cannot be chosen.
Popup {
    id: editor
    required property AppController app
    property var draft: null
    property var models: []
    property var problems: []
    property string column: "input"
    property string typed: ""
    property real cellWidth: 200
    property real rowHeight: 34
    /// Several records can be chosen: the list stays open and marks them.
    property bool many: false
    property var marked: []
    /// Only this model's inputs can join the ones already chosen.
    property string domain: ""
    /// Data that is not listed yet can be added from here.
    property bool adds: false
    signal add()
    signal chose(var args)

    readonly property bool number: column === "limit"
    property var choices: []
    property var datasets: []
    property var fits: null
    property int serial: 0
    readonly property var matches: {
        const kept = !query.text.trim() ? choices
            : JSON.parse(app.search(query.text, JSON.stringify(choices.map((c, i) => ({title: c.name, group: [c.detail, c.from].filter(Boolean).join(" "), detail: c.id ?? "", i: i}))))).map(hit => choices[hit.item.i])
        return kept.filter(c => !c.refused).concat(kept.filter(c => c.refused), adds && column === "input" ? [{id: "", name: qsTr("New dataset…"), add: true}] : [])
    }

    function ask(kind: string, op: string, args: var) {
        app.workbench("cell:" + kind + ":" + serial, op, JSON.stringify(args))
    }
    function listDatasets() {
        choices = datasets.map(d => ({id: d.id, name: d.name, detail: d.model_name, time: d.time, from: d.filename || d.parent_name || (d.example ? qsTr("Example") : ""),
                                      facts: (d.size ?? []).map(s => s.count + " " + (s.count === 1 && s.one ? s.one : s.label)).join("  ·  "), current: d.id === draft?.dataset,
                                      refused: domain ? d.model_id !== domain : !!fits && !fits.includes(d.id), args: {dataset: d.id}}))
    }
    onDomainChanged: if (visible && column === "input") listDatasets()
    function commit(choice: var) {
        if (!choice || choice.refused) return
        if (choice.add) { close(); add(); return }
        if (many) { chose(choice.args); return }
        close()
        if (!choice.current) chose(choice.args)
    }
    function commitLimit() {
        if (query.text && !/^[1-9][0-9]{0,8}$/.test(query.text)) return
        const overrides = JSON.parse(JSON.stringify(draft.overrides ?? {}))
        overrides.solve = overrides.solve ?? {}
        if (query.text) overrides.solve.seconds = Number(query.text)
        else delete overrides.solve.seconds
        close()
        chose({overrides: overrides})
    }

    onAboutToShow: {
        ++serial
        choices = []
        fits = null
        const model = draft?.preview?.model ?? draft?.model
        switch (column) {
        case "input":
            datasets = []
            if (draft?.model) ask("fits", "workbench.compatible", {model: draft.model})
            ask("datasets", "workbench.models", {list: "datasets"})
            break
        case "optimizer":
            if (draft?.dataset) ask("versions", "workbench.compatible", {dataset: draft.dataset})
            else choices = models.map(m => ({id: m.id, name: m.name, detail: "", current: m.id === draft?.model, args: {model: m.id, build: null}}))
            break
        case "profile":
            if (model) ask("model", "workbench.model", {model: model})
            break
        case "version":
            if (draft?.dataset) ask("pairs", "workbench.compatible", {dataset: draft.dataset})
            else ask("profiles", "workbench.models", {list: "profiles"})
            break
        case "problem":
            choices = [{id: "", name: qsTr("Unfiled"), current: !draft?.problem, args: {problem: null}}]
                .concat(problems.map(p => ({id: p.id, name: p.name, current: p.id === draft?.problem, args: {problem: p.id}})))
            break
        }
        query.text = typed || (number ? String(draft?.overrides?.solve?.seconds ?? draft?.preview?.settings?.solve?.seconds ?? "") : "")
        list.currentIndex = 0
        query.forceActiveFocus()
        if (number && !typed) query.selectAll()
    }
    Connections {
        target: editor.app
        function onWorkbenchReply(tag: string, text: string) {
            const [family, kind, number] = tag.split(":")
            if (family !== "cell" || Number(number) !== editor.serial || !editor.visible) return
            const reply = JSON.parse(text)
            if (reply.ok !== true) return
            switch (kind) {
            case "datasets": editor.datasets = reply.records; editor.listDatasets(); break
            case "fits": editor.fits = reply.datasets; editor.listDatasets(); break
            case "versions": {
                const seen = new Set()
                editor.choices = reply.versions.filter(v => {
                    const key = v.version.model + v.version.build
                    return !seen.has(key) && !!seen.add(key)
                }).map(v => ({
                    id: v.version.build, name: editor.models.find(m => m.id === v.version.model)?.name ?? v.version.model, build: v.version.build,
                    current: v.version.model === editor.draft?.preview?.model && v.version.build === editor.draft?.preview?.build,
                    args: {model: v.version.model, build: v.version.build}
                }))
                break
            }
            case "pairs":
                editor.choices = reply.versions.map(v => ({
                    id: [v.version.model, v.version.build, v.version.profile].join(" "), name: v.name, build: v.version.build,
                    detail: editor.models.find(m => m.id === v.version.model)?.name ?? v.version.model, args: v.version
                }))
                break
            case "profiles":
                editor.choices = reply.records.map(p => ({
                    id: p.id, name: p.name, detail: p.model_name, refused: !!editor.draft?.model && p.model_id !== editor.draft.model,
                    args: {model: p.model_id, profile: p.id}
                }))
                break
            case "model": {
                // The version a repeated run used stays on offer beside today's.
                const used = editor.draft?.preview
                const listed = []
                for (const p of reply.model.profiles) {
                    if (used?.profile === p.id && used.profile_revision !== p.revision)
                        listed.push({id: p.id, name: p.name, detail: "v" + used.profile_revision, current: true, args: {}})
                    listed.push({id: p.id, name: p.name, detail: p.revision ? "v" + p.revision : "", current: used?.profile === p.id && used.profile_revision === p.revision,
                                 args: {profile: p.id, profile_revision: null}})
                }
                editor.choices = listed
                break
            }
            }
        }
    }

    width: number ? cellWidth : Math.max(cellWidth, column === "input" ? 700 : column === "version" ? 460 : 320)
    padding: 0
    margins: Theme.space(2)
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
    background: Rectangle { color: Theme.raised; border.color: Theme.mint; radius: 3 }

    contentItem: ColumnLayout {
        spacing: 0
        TextField {
            id: query
            objectName: "cellQuery"
            Layout.fillWidth: true
            Layout.preferredHeight: editor.rowHeight
            horizontalAlignment: editor.number ? TextInput.AlignRight : TextInput.AlignLeft
            font.family: editor.number ? "JetBrains Mono" : editor.app.bodyFamily
            color: editor.number && text && !/^[1-9][0-9]{0,8}$/.test(text) ? Theme.coral : Theme.text
            background: Item {}
            Accessible.name: ({input: qsTr("Input"), optimizer: qsTr("Optimizer"), version: qsTr("Version"), profile: qsTr("Profile"), limit: qsTr("Time limit in seconds"), problem: qsTr("Problem")})[editor.column]
            onTextChanged: list.currentIndex = 0
            Keys.onDownPressed: list.currentIndex = Math.min(list.count - 1, list.currentIndex + 1)
            Keys.onUpPressed: list.currentIndex = Math.max(0, list.currentIndex - 1)
            onAccepted: editor.number ? editor.commitLimit() : editor.commit(editor.matches[list.currentIndex])
        }
        Rectangle { visible: !editor.number; Layout.fillWidth: true; Layout.preferredHeight: 1; color: Theme.separator }
        ListView {
            id: list
            visible: !editor.number
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(8, Math.max(1, count)) * editor.rowHeight
            clip: true
            model: editor.matches
            highlightMoveDuration: 0
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar {}
            Accessible.role: Accessible.List
            delegate: Rectangle {
                id: choice
                required property var modelData
                required property int index
                readonly property bool chosen: editor.many ? editor.marked.includes(modelData.id) : !!modelData.current
                width: ListView.view?.width ?? 0
                height: editor.rowHeight
                color: ListView.isCurrentItem ? Theme.hover : "transparent"
                opacity: modelData.refused ? 0.45 : 1
                Accessible.role: Accessible.ListItem
                Accessible.name: [modelData.name, modelData.from, modelData.facts, modelData.detail].filter(Boolean).join(", ")
                Accessible.selected: chosen
                HoverHandler { onHoveredChanged: if (hovered) list.currentIndex = choice.index }
                TapHandler { onTapped: editor.commit(choice.modelData) }
                Rectangle { visible: choice.chosen; anchors.verticalCenter: parent.verticalCenter; width: 2; height: 16; color: Theme.mint }
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: Theme.space(3)
                    anchors.rightMargin: Theme.space(4)
                    spacing: Theme.space(3)
                    Caption { Layout.fillWidth: true; Layout.minimumWidth: 0; color: Theme.text; text: choice.modelData.name }
                    Meta { visible: !!text; Layout.maximumWidth: 130; elide: Text.ElideRight; color: Theme.faint; text: choice.modelData.from ?? "" }
                    Meta { visible: !!text; text: choice.modelData.facts ?? "" }
                    Digest { digest: choice.modelData.build ?? "" }
                    Meta { visible: !!text; text: choice.modelData.detail ?? "" }
                    Meta { visible: !!choice.modelData.time; font.family: "JetBrains Mono"; text: Theme.when(choice.modelData.time) }
                    Meta { visible: editor.many; Layout.preferredWidth: 12; color: Theme.mint; text: choice.chosen ? "✓" : "" }
                }
            }
        }
    }
}
