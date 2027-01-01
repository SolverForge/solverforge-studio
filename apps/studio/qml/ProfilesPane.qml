pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import ai.solverforge.studio

// A model's profiles: Standard keeps the model's own settings
// and cannot change; the others weight constraints, set parameters and
// limit solve time. A save checks the revision it started from. Below the
// editor, the settings a solve of the open dataset would use, each with
// the layer that set it.
ColumnLayout {
    id: pane

    required property AppController app
    required property var card
    property string datasetId: ""
    /// A profile was saved, imported, deleted or made the default.
    signal changed
    signal follow(var link)

    property string selected: card?.default_profile ?? ""
    property bool confirming: false
    readonly property var profile: (card?.profiles ?? []).find(p => p.id === selected) ?? null
    property var weights: ({})
    property var params: ({})
    property var solve: ({})
    property var effective: null
    property string notice: ""
    readonly property bool edited: !!profile && (JSON.stringify(weights) !== JSON.stringify(profile.weights)
                                                 || JSON.stringify(params) !== JSON.stringify(profile.params)
                                                 || JSON.stringify(solve) !== JSON.stringify(profile.solve))

    function call(tag: string, op: string, args: var) { app.workbench("profiles:" + tag, op, JSON.stringify(args)) }
    function reset() {
        weights = Object.assign({}, profile?.weights ?? {})
        params = Object.assign({}, profile?.params ?? {})
        solve = Object.assign({}, profile?.solve ?? {})
        notice = ""
        trace()
    }
    property int traceGeneration: 0
    function trace() {
        effective = null
        ++traceGeneration
        if (datasetId !== "" && selected !== "")
            call("effective:" + traceGeneration, "workbench.settings", {dataset: datasetId, profile: selected})
    }
    function set(section: string, key: string, value: var) {
        const next = Object.assign({}, pane[section])
        if (value === undefined)
            delete next[key]
        else
            next[key] = value
        pane[section] = next
    }
    /// What a profile offers. Opening one drops unsaved settings, so the menu
    /// itself never does.
    function profileActions(p: var): var {
        const current = selected === p.id
        const which = {model: card.id, profile: p.id}
        return [{text: qsTr("Open"), icon: "maximize-2", sequence: "Return", applies: !current, run: () => selected = p.id},
                {text: qsTr("Make default"), icon: "star", applies: !p.is_default, run: () => call("default", "workbench.profile_default", which)},
                {text: qsTr("Export…"), icon: "download", run: () => { exportDialog.which = which; Qt.platform.os === "wasm" ? exportDialog.accepted() : exportDialog.open() }},
                {text: qsTr("Copy ID"), icon: "copy", run: () => app.copyText(p.id)}, "-",
                {text: qsTr("Delete…"), icon: "trash-2", danger: true, applies: !p.read_only, run: () => { selected = p.id; confirming = true }}]
    }
    function settings(): var { return {weights: weights, params: params, solve: solve} }
    function source(word: string): string {
        switch (word) {
        case "model": return qsTr("the model")
        case "parent": return qsTr("the parent dataset")
        case "profile": return qsTr("this profile")
        case "overrides": return qsTr("this solve")
        case "dataset": return qsTr("the dataset")
        }
        return word
    }


    onProfileChanged: { confirming = false; reset() }
    onDatasetIdChanged: trace()

    Connections {
        target: pane.app
        function onWorkbenchReply(tag: string, text: string) {
            if (!tag.startsWith("profiles:"))
                return
            if (tag.startsWith("profiles:effective:") && tag !== "profiles:effective:" + pane.traceGeneration) return
            const reply = JSON.parse(text)
            if (reply.ok !== true) {
                pane.notice = reply.error ?? qsTr("The service did not answer")
                return
            }
            switch (tag) {
            case "profiles:effective:" + pane.traceGeneration: pane.effective = reply; break
            case "profiles:saved":
                pane.selected = reply.profile.id
                pane.changed()
                break
            case "profiles:deleted":
                pane.selected = pane.card.default_profile
                pane.changed()
                break
            case "profiles:exported": pane.notice = ""; done.text = qsTr("Exported to %1").arg(reply.path); break
            default: pane.changed()
            }
        }
    }

    FileDialog {
        id: exportDialog
        property var which
        fileMode: FileDialog.SaveFile
        nameFilters: [qsTr("JSON (*.json)")]
        title: qsTr("Export profile")
        onAccepted: pane.call("exported", "workbench.profile_export", Object.assign({path: pane.app.localPath(selectedFile)}, which))
    }
    FileDialog {
        id: importDialog
        fileMode: FileDialog.OpenFile
        nameFilters: [qsTr("JSON (*.json)")]
        title: qsTr("Import profile")
        onAccepted: pane.call("saved", "workbench.profile_import", {path: pane.app.localPath(selectedFile)})
    }

    spacing: Theme.space(3)

    RowLayout {
        Layout.fillWidth: true
        Meta {
            Layout.fillWidth: true
            font.family: "JetBrains Mono"
            text: !pane.profile ? "" : ["v" + pane.profile.revision, pane.profile.is_default ? qsTr("Default") : "",
                pane.profile.read_only ? qsTr("Read-only") : Theme.when(pane.profile.updated_at)].filter(Boolean).join("  ")
        }
        StudioButton { kind: "quiet"; text: qsTr("Import…"); onClicked: Qt.platform.os === "wasm" ? importDialog.accepted() : importDialog.open() }
    }

    // Every profile; the default carries a mark.
    Flow {
        Layout.fillWidth: true
        spacing: Theme.space(1)
        Repeater {
            model: pane.card?.profiles ?? []
            delegate: Rectangle {
                id: chip
                objectName: "profileChip"
                required property var modelData
                readonly property bool current: pane.selected === modelData.id
                implicitWidth: chipText.implicitWidth + Theme.space(5)
                implicitHeight: 30
                color: current ? Theme.raised : chipHover.hovered ? Theme.hover : "transparent"
                border.color: current || activeFocus ? Theme.mint : Theme.separator
                border.width: activeFocus ? 2 : 1
                activeFocusOnTab: true
                radius: Theme.radius
                Accessible.role: Accessible.RadioButton
                Accessible.checked: current
                Accessible.name: modelData.name
                function choose() { pane.selected = modelData.id }
                Accessible.onPressAction: choose()
                Keys.onReturnPressed: choose()
                Keys.onEnterPressed: choose()
                Keys.onSpacePressed: choose()
                Keys.forwardTo: [chipMenu]
                ContextArea { id: chipMenu; actions: () => pane.profileActions(chip.modelData); onOpening: chip.forceActiveFocus() }
                HoverHandler { id: chipHover; cursorShape: Qt.PointingHandCursor }
                TapHandler { onTapped: chip.choose() }
                Text {
                    id: chipText
                    anchors.centerIn: parent
                    color: chip.current ? Theme.text : Theme.muted
                    font.pixelSize: Theme.sizeUi
                    textFormat: Text.PlainText
                    text: chip.modelData.name + (chip.modelData.is_default ? "  ·  " + qsTr("default") : "")
                }
            }
        }
    }

    Caption {
        Layout.fillWidth: true
        visible: text !== ""
        wrapMode: Text.WordWrap
        elide: Text.ElideNone
        text: pane.profile?.description ?? ""
    }

    // Keeping it.
    RowLayout {
        visible: !!pane.profile
        spacing: Theme.space(2)
        StudioButton {
            visible: !pane.profile?.read_only && pane.edited
            kind: "primary"
            text: qsTr("Save")
            onClicked: pane.call("saved", "workbench.profile_save", {
                model: pane.card.id, profile: pane.selected, name: pane.profile.name,
                description: pane.profile.description, expected_revision: pane.profile.revision, settings: pane.settings()})
        }
        TextField { id: newName; Layout.preferredWidth: 200; Accessible.name: qsTr("New profile name"); placeholderText: qsTr("New profile name") }
        StudioButton {
            text: qsTr("Save as new")
            enabled: newName.text.trim() !== ""
            onClicked: pane.call("saved", "workbench.profile_save", {model: pane.card.id, name: newName.text.trim(), settings: pane.settings()})
        }
        StudioButton { visible: pane.edited; kind: "quiet"; text: qsTr("Discard"); onClicked: pane.reset() }
        Item { Layout.fillWidth: true }
        StudioButton {
            visible: !pane.profile?.is_default
            kind: "quiet"
            text: qsTr("Make default")
            onClicked: pane.call("default", "workbench.profile_default", {model: pane.card.id, profile: pane.selected})
        }
        StudioButton { kind: "quiet"; text: qsTr("Export…"); onClicked: { exportDialog.which = {model: pane.card.id, profile: pane.selected}; Qt.platform.os === "wasm" ? exportDialog.accepted() : exportDialog.open() } }
        StudioButton {
            visible: !pane.profile?.read_only
            kind: "quiet"
            text: qsTr("Delete…")
            onClicked: pane.confirming = true
        }
    }
    RowLayout {
        visible: pane.confirming && !!pane.profile
        Layout.fillWidth: true
        Caption { Layout.fillWidth: true; color: Theme.coral; textFormat: Text.PlainText; text: qsTr("Delete the profile “%1”?").arg(pane.profile?.name ?? "") }
        RemovalImpact { id: profileImpact; app: pane.app; kind: "profile"; subject: pane.confirming ? pane.selected : ""; onFollow: link => pane.follow(link) }
        StudioButton { text: qsTr("Delete profile"); enabled: profileImpact.allowed; onClicked: pane.call("deleted", "workbench.profile_delete", {model: pane.card.id, profile: pane.selected, confirmed: true, impact_token: profileImpact.token}) }
        StudioButton { kind: "quiet"; text: qsTr("Keep it"); onClicked: pane.confirming = false }
    }
    Caption { id: done; visible: text !== ""; color: Theme.mint }
    Caption { Layout.fillWidth: true; wrapMode: Text.WordWrap; elide: Text.ElideNone; color: Theme.coral; visible: pane.notice !== ""; text: pane.notice }

    // How long a solve runs.
    Repeater {
        model: [{key: "seconds", label: qsTr("Limit (s)")},
                {key: "unimproved_seconds", label: qsTr("No improvement (s)")}]
        delegate: RowLayout {
            id: solveRow
            required property var modelData
            spacing: Theme.space(3)
            Caption { Layout.preferredWidth: 300; text: solveRow.modelData.label }
            TextField {
                Layout.preferredWidth: 110
                Accessible.name: solveRow.modelData.label
                validator: IntValidator { bottom: 1 }
                text: pane.solve[solveRow.modelData.key] !== undefined ? String(pane.solve[solveRow.modelData.key]) : ""
                onEditingFinished: pane.set("solve", solveRow.modelData.key, text.trim() === "" ? undefined : Number(text))
            }
        }
    }

    // Constraint weights.
    Rule { visible: pane.card?.weights === true && (pane.card?.constraints?.length ?? 0) > 0 }
    Repeater {
        model: pane.card?.weights === true ? (pane.card?.constraints ?? []) : []
        delegate: RowLayout {
            id: weightRow
            required property var modelData
            Layout.fillWidth: true
            spacing: Theme.space(3)
            Text {
                Layout.preferredWidth: 300
                color: pane.weights[weightRow.modelData.name] !== undefined ? Theme.text : Theme.muted
                font.pixelSize: Theme.sizeUi
                elide: Text.ElideRight
                textFormat: Text.PlainText
                text: weightRow.modelData.name
                ToolTip.visible: weightHover.hovered && !!weightRow.modelData.description
                ToolTip.text: weightRow.modelData.description ?? ""
                HoverHandler { id: weightHover }
            }
            ScoreLevel { tier: weightRow.modelData.level }
            TextField {
                Layout.preferredWidth: 110
                Accessible.name: qsTr("Weight of %1").arg(weightRow.modelData.name)
                placeholderText: "1"
                validator: IntValidator { bottom: 0; top: 1000000 }
                text: pane.weights[weightRow.modelData.name] !== undefined ? String(pane.weights[weightRow.modelData.name]) : ""
                onEditingFinished: pane.set("weights", weightRow.modelData.name, text.trim() === "" ? undefined : Number(text))
            }
        }
    }

    // The model's parameters.
    Rule { visible: (pane.card?.parameters?.length ?? 0) > 0 }
    Repeater {
        model: pane.card?.parameters ?? []
        delegate: RowLayout {
            id: paramRow
            required property var modelData
            Layout.fillWidth: true
            spacing: Theme.space(3)
            Text {
                Layout.preferredWidth: 300
                Layout.alignment: Qt.AlignTop
                Layout.topMargin: 8
                color: pane.params[paramRow.modelData.name] !== undefined ? Theme.text : Theme.muted
                font.pixelSize: Theme.sizeUi
                elide: Text.ElideRight
                textFormat: Text.PlainText
                text: paramRow.modelData.label ?? paramRow.modelData.name
                ToolTip.visible: paramHover.hovered && !!paramRow.modelData.description
                ToolTip.text: paramRow.modelData.description ?? ""
                HoverHandler { id: paramHover }
            }
            FieldEditor {
                Layout.fillWidth: true
                param: Object.assign({optional: true}, paramRow.modelData)
                value: pane.params[paramRow.modelData.name]
                changed: pane.params[paramRow.modelData.name] !== undefined
                onEdited: v => pane.set("params", paramRow.modelData.name, v)
            }
        }
    }

    // What a solve of the open dataset would use, and where each came from.
    Rule { visible: !!pane.effective }
    Caption { visible: !!pane.effective; color: Theme.text; text: (pane.card?.datasets ?? []).find(d => d.id === pane.datasetId)?.name ?? "" }
    Repeater {
        model: pane.effective ? ["weights", "params", "solve"].reduce((all, section) =>
                   all.concat(Object.keys(pane.effective.settings[section] ?? {}).map(key => ({
                       key: key, value: pane.effective.settings[section][key],
                       from: pane.effective.sources[section][key]}))), []) : []
        delegate: RowLayout {
            id: used
            required property var modelData
            spacing: Theme.space(3)
            Caption { Layout.preferredWidth: 300; text: used.modelData.key }
            Text {
                Layout.preferredWidth: 160
                color: Theme.text
                font.family: pane.app.monoFamily
                font.pixelSize: Theme.sizeMeta
                elide: Text.ElideRight
                text: typeof used.modelData.value === "object" ? JSON.stringify(used.modelData.value) : String(used.modelData.value)
            }
            Meta { text: qsTr("from %1").arg(pane.source(used.modelData.from)) }
        }
    }
}
