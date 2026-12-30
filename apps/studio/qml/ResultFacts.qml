pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// Exactly what produced a run, then why it ended as it did. Every recorded
// input opens; costs run from the worst broken rule down and open their
// matches; identifiers and move statistics stay closed until asked for.
ColumnLayout {
    id: facts
    required property AppController app
    property var run: null
    property var card: null
    property var explained: null
    property var problems: []

    signal explain(var args)
    /// Show the first of these on the plan.
    signal locate(var ids)
    signal unexplain()
    signal filed()
    signal openProblem(string id)
    signal openExperiment(string id)
    signal openDataset(string id)
    signal openSource(string digest, string name)

    spacing: 0
    readonly property int line: Theme.control + 2
    readonly property var stats: run?.telemetry ?? null
    readonly property var overrides: {
        const found = []
        for (const [part, fields] of Object.entries(run?.overrides ?? {}))
            for (const [key, value] of Object.entries(fields ?? {})) found.push((({seconds: qsTr("Limit (s)"), unimproved_seconds: qsTr("No improvement (s)"), freeze_before: qsTr("Freeze before")})[key] ?? key.replace(/_/g, " ")) + " " + (typeof value === "string" ? value.replace("T", " ") : JSON.stringify(value)))
        return found
    }
    function costly(score: string): bool { return !!score && score.split("/").some(part => parseFloat(part) !== 0) }
    function amount(score: string): string { return (score ?? "").split("/").filter(part => parseFloat(part) !== 0).join("/") }
    /// Worst first, level by level: a broken hard rule outranks any preference.
    function worse(a: var, b: var): int {
        const x = a.score.split("/").map(parseFloat), y = b.score.split("/").map(parseFloat)
        for (let i = 0; i < x.length; ++i) if (x[i] !== y[i]) return x[i] < y[i] ? -1 : 1
        return 0
    }
    function count(n: var): string { return typeof n === "number" ? n.toLocaleString(Qt.locale(), "f", 0) : "—" }
    /// The keyboard's way in: the first recorded input that opens.
    function start() { (ownerInput.visible ? ownerInput : experimentInput.visible ? experimentInput : datasetInput).forceActiveFocus() }
    onRunChanged: entity.clear()

    component Name: Meta { Layout.preferredWidth: 104; Layout.alignment: Qt.AlignTop; Layout.topMargin: 2 }
    component Value: Caption { Layout.fillWidth: true; Layout.minimumWidth: 0; color: Theme.text; wrapMode: Text.Wrap; elide: Text.ElideNone }
    component Input: Crumb {
        property bool opens: true
        current: false
        enabled: opens
        color: !opens ? Theme.muted : activeFocus || inputHover.hovered ? Theme.mint : Theme.text
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        elide: Text.ElideRight
        HoverHandler { id: inputHover }
    }

    Caption {
        Layout.fillWidth: true
        Layout.bottomMargin: Theme.space(3)
        visible: !!facts.run?.error
        color: Theme.coral
        wrapMode: Text.Wrap
        elide: Text.ElideNone
        text: facts.run?.error ? facts.run.error.code + ": " + facts.run.error.message : ""
        Accessible.role: Accessible.AlertMessage
        Accessible.name: text
    }
    // Exactly what produced this result.
    GridLayout {
        Layout.fillWidth: true
        Layout.bottomMargin: Theme.space(4)
        columns: 2
        columnSpacing: Theme.space(3)
        rowSpacing: Theme.space(3)
        Name { text: qsTr("Input") }
        Input {
            id: datasetInput
            text: (facts.run?.dataset_name || facts.run?.dataset || "—") + (facts.run?.revision_number ? "  r" + facts.run.revision_number : "  " + qsTr("revision unknown"))
            onClicked: facts.openDataset(facts.run.dataset)
        }
        Name { text: qsTr("Optimizer") }
        RowLayout {
            Layout.fillWidth: true
            Caption { color: Theme.text; text: facts.run?.model === facts.card?.id ? facts.card?.name ?? "" : facts.run?.model ?? "" }
            Digest { digest: facts.run?.build_digest ?? ""; copyable: true }
            Caption { visible: !!facts.run && !facts.run.build_digest; text: qsTr("build not recorded") }
            Item { Layout.fillWidth: true }
        }
        Name { text: qsTr("Profile") }
        Value { text: (facts.run?.profile_name ?? qsTr("Deleted profile")) + (facts.run?.config?.profile_revision ? "  v" + facts.run.config.profile_revision : "") }
        Name { visible: facts.overrides.length > 0; text: qsTr("This run") }
        Value { visible: facts.overrides.length > 0; text: facts.overrides.join("  ·  ") }
        Name { text: qsTr("Problem") }
        RowLayout {
            Layout.fillWidth: true
            Input {
                id: ownerInput
                visible: !!facts.run?.problem
                text: (facts.run?.problem_name ?? "") + "  " + (facts.run?.problem_revision ? "r" + facts.run.problem_revision : qsTr("filed later"))
                onClicked: facts.openProblem(facts.run.problem)
            }
            ProblemPicker {
                visible: !!facts.run && !facts.run.problem && !facts.run.experiment_id
                Layout.fillWidth: true
                app: facts.app
                problems: facts.problems
                filing: ({op: "problem.file", args: {kind: "run", target: facts.run?.id ?? ""}})
                onChosen: facts.filed()
            }
            Caption { visible: !!facts.run?.experiment_id && !facts.run?.problem; text: qsTr("Unfiled") }
        }
        Name { visible: experimentInput.visible; text: qsTr("Experiment") }
        Input {
            id: experimentInput
            visible: !!facts.run?.experiment_id
            text: facts.run?.experiment_name ?? qsTr("Open experiment")
            onClicked: facts.openExperiment(facts.run.experiment_id)
        }
        Name { visible: sourceInput.visible; text: qsTr("Formulation") }
        Input {
            id: sourceInput
            visible: !!facts.run?.formulation_file
            opens: !!facts.run?.formulation_digest
            text: (facts.run?.formulation_file ?? "") + "  " + (facts.run?.formulation_digest ? facts.run.formulation_digest.slice(0, 8) : qsTr("version not recorded"))
            onClicked: facts.openSource(facts.run.formulation_digest, facts.run.formulation_file)
        }
        // The independent check, never folded into the solver's own score.
        Name { visible: check.visible; text: facts.run?.formulation_file ? qsTr("Checked") : qsTr("Rescored") }
        ColumnLayout {
            id: check
            readonly property bool mismatch: !!facts.run?.judged_score && !facts.run.experiment_id
                && (facts.run.score !== facts.run.judged_score || facts.run.feasible !== facts.run.judged_feasible)
            readonly property var by: facts.run?.config?.formulation_check ?? null
            Layout.fillWidth: true
            visible: !!facts.run?.check_pending || !!facts.run?.judged_score || !!facts.run?.judge_error
            Value {
                color: check.mismatch || facts.run?.judge_error ? Theme.coral : Theme.text
                text: {
                    const r = facts.run
                    if (r?.check_pending) return qsTr("Checking…")
                    if (r?.judge_error) return qsTr("Unknown · %1").arg(r.judge_error.error)
                    if (!r?.judged_score) return ""
                    if (check.by) return qsTr("%1 · %2 %3 · Original: %4 · Domain: %5").arg(check.by.file).arg(check.by.sense).arg(r.judged_score).arg(check.by.original_feasibility).arg(check.by.domain_feasibility)
                    return (check.mismatch ? qsTr("Score mismatch · ") : "") + (r.judged_feasible ? qsTr("Feasible") : qsTr("Infeasible"))
                }
            }
            ScoreReadout { visible: !!facts.run?.judged_score && !check.by && !facts.run?.check_pending && !facts.run?.judge_error; value: facts.run?.judged_score ?? ""; pixelSize: Theme.sizeMeta }
        }
        Name { visible: !!facts.run?.initial_score; text: qsTr("Started at") }
        ScoreReadout { visible: !!facts.run?.initial_score; value: facts.run?.initial_score ?? ""; pixelSize: Theme.sizeMeta }
        Name { visible: !!facts.run?.previous?.score; text: qsTr("Previous") }
        ScoreReadout { visible: !!facts.run?.previous?.score; value: facts.run?.previous?.score ?? ""; pixelSize: Theme.sizeMeta }
    }

    RowLayout {
        Layout.fillWidth: true
        Layout.bottomMargin: Theme.space(2)
        visible: (facts.run?.analysis?.length ?? 0) > 0
        StudioButton {
            visible: !!facts.explained
            kind: "quiet"
            text: qsTr("All costs")
            onClicked: { entity.clear(); facts.unexplain() }
        }
        TextField {
            id: entity
            Layout.fillWidth: true
            placeholderText: qsTr("Explain a shift, person, visit…")
            Accessible.name: qsTr("Explain an entity")
            onAccepted: if (text.trim() !== "") facts.explain({entity: text.trim()})
        }
    }
    Repeater {
        model: facts.explained ? [] : (facts.run?.analysis ?? []).filter(c => facts.costly(c.score)).sort(facts.worse)
        delegate: AbstractButton {
            id: cost
            required property var modelData
            Layout.fillWidth: true
            implicitHeight: facts.line
            focusPolicy: Qt.TabFocus
            hoverEnabled: true
            text: modelData.name
            Accessible.name: qsTr("Explain %1").arg(modelData.name)
            onClicked: facts.explain({constraint: modelData.name})
            Keys.onReturnPressed: clicked()
            Keys.onEnterPressed: clicked()
            background: Rectangle {
                color: cost.hovered ? Theme.hover : "transparent"
                border.color: cost.visualFocus ? Theme.mint : "transparent"
                Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Theme.separator }
            }
            contentItem: RowLayout {
                spacing: Theme.space(3)
                Caption { Layout.fillWidth: true; Layout.minimumWidth: 0; color: Theme.text; text: cost.modelData.name }
                Meta { visible: cost.modelData.match_count !== undefined; font.family: "JetBrains Mono"; text: (cost.modelData.match_count ?? "") + " ×" }
                ScoreReadout { value: facts.amount(cost.modelData.score); pixelSize: Theme.sizeMeta }
            }
        }
    }
    // The engine's own matches for one constraint or one entity.
    Caption {
        Layout.fillWidth: true
        visible: !!facts.explained?.partial
        color: Theme.amber
        wrapMode: Text.Wrap
        elide: Text.ElideNone
        text: qsTr("Some rules saved only a sample. Other matches may exist.")
    }
    Caption { visible: !!facts.explained && !facts.explained.constraints?.length; text: qsTr("No recorded match found.") }
    Repeater {
        model: facts.explained?.constraints ?? []
        delegate: ColumnLayout {
            id: why
            required property var modelData
            Layout.fillWidth: true
            Layout.bottomMargin: Theme.space(3)
            spacing: 0
            RowLayout {
                Layout.fillWidth: true
                Layout.preferredHeight: facts.line
                Text { Layout.fillWidth: true; Layout.minimumWidth: 0; color: Theme.text; font.pixelSize: Theme.sizeUi; font.weight: Font.DemiBold; elide: Text.ElideRight; textFormat: Text.PlainText; text: why.modelData.name }
                Meta {
                    font.family: "JetBrains Mono"
                    readonly property int shown: why.modelData.matches?.length ?? 0
                    readonly property var all: facts.explained?.entity ? why.modelData.matching_count : why.modelData.match_count ?? why.modelData.recorded_count
                    text: shown === all ? shown + " ×" : qsTr("%1 of %2").arg(shown).arg(all ?? "?")
                }
                ScoreReadout { value: facts.amount(why.modelData.score ?? ""); pixelSize: Theme.sizeMeta }
            }
            Repeater {
                model: why.modelData.matches ?? []
                delegate: AbstractButton {
                    id: hit
                    required property var modelData
                    Layout.fillWidth: true
                    implicitHeight: 28
                    focusPolicy: Qt.TabFocus
                    hoverEnabled: true
                    text: said.text
                    onClicked: facts.locate((modelData.entities ?? []).map(e => String(e.id)))
                    Keys.onReturnPressed: clicked()
                    Keys.onEnterPressed: clicked()
                    ToolTip.visible: hovered && said.truncated
                    ToolTip.delay: 400
                    ToolTip.text: said.text
                    background: Rectangle {
                        color: hit.hovered ? Theme.hover : "transparent"
                        border.color: hit.visualFocus ? Theme.mint : "transparent"
                        Rectangle { width: 1; height: parent.height; color: Theme.separator }
                    }
                    contentItem: RowLayout {
                    Caption {
                        id: said
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        leftPadding: Theme.space(2)
                        text: (hit.modelData.entities ?? []).map(e => e.label && e.id != null && e.label !== String(e.id) ? e.label + " (" + e.id + ")" : e.label ?? e.id).join("  ·  ")
                    }
                    ScoreReadout { value: facts.amount(hit.modelData.score ?? ""); pixelSize: Theme.sizeMeta }
                    }
                }
            }
        }
    }

    AbstractButton {
        id: more
        checkable: true
        Layout.topMargin: Theme.space(5)
        Layout.fillWidth: true
        implicitHeight: facts.line
        focusPolicy: Qt.TabFocus
        hoverEnabled: true
        text: qsTr("Details")
        Accessible.role: Accessible.Button
        Accessible.name: text
        Accessible.description: checked ? qsTr("Expanded") : qsTr("Collapsed")
        Keys.onReturnPressed: toggle()
        Keys.onEnterPressed: toggle()
        background: Rectangle {
            color: "transparent"
            border.color: more.visualFocus ? Theme.mint : "transparent"
            Rectangle { width: parent.width; height: 1; color: Theme.separator }
        }
        contentItem: Text {
            verticalAlignment: Text.AlignVCenter
            color: more.hovered || more.checked ? Theme.text : Theme.muted
            font.pixelSize: Theme.sizeUi
            text: (more.checked ? "▾  " : "▸  ") + more.text
        }
    }
    ColumnLayout {
        Layout.fillWidth: true
        visible: more.checked
        spacing: Theme.space(2)
        component Stored: RowLayout {
            id: stored
            property string label
            property string digest
            property bool opens: false
            Layout.fillWidth: true
            Name { text: stored.label }
            TextEdit {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                readOnly: true
                selectByMouse: true
                activeFocusOnTab: true
                Accessible.name: stored.label
                color: stored.digest ? Theme.text : Theme.faint
                font.family: facts.app.monoFamily
                font.pixelSize: Theme.sizeMeta
                textFormat: TextEdit.PlainText
                wrapMode: TextEdit.WrapAnywhere
                text: stored.digest || qsTr("Not recorded")
                Keys.forwardTo: [storedMenu]
                TextActions { id: storedMenu; editor: parent as TextEdit }
            }
            IconButton { visible: stored.opens && !!stored.digest; glyph: "maximize-2"; text: qsTr("Open %1").arg(stored.label); onClicked: facts.openSource(stored.digest, "") }
        }
        Stored { label: qsTr("Run"); digest: facts.run?.id ?? "" }
        Stored { label: qsTr("Source input"); digest: facts.run?.source_digest ?? ""; opens: true }
        Stored { label: qsTr("Prepared input"); digest: facts.run?.prepared_digest ?? ""; opens: true }
        Stored { label: qsTr("Input"); digest: facts.run?.input_digest ?? "" }
        Stored { label: qsTr("Build"); digest: facts.run?.build_digest ?? "" }
        Stored { label: qsTr("Plan"); digest: facts.run?.plan_digest ?? "" }

        Caption { visible: !facts.stats; text: qsTr("Search statistics not measured") }
        Repeater {
            model: facts.stats ? (facts.stats.selectors ?? []).concat([Object.assign({}, facts.stats, {label: qsTr("Total")})]) : []
            delegate: ColumnLayout {
                id: mover
                required property var modelData
                Layout.fillWidth: true
                spacing: Theme.space(1)
                Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: Theme.separator }
                Value { text: mover.modelData.label ?? "" }
                GridLayout {
                    Layout.fillWidth: true
                    columns: 4
                    columnSpacing: Theme.space(3)
                    rowSpacing: 0
                    Repeater {
                        model: [[qsTr("Tried"), "moves_evaluated"], [qsTr("Accepted"), "moves_accepted"], [qsTr("Not doable"), "moves_not_doable"],
                                [qsTr("Rejected"), "moves_acceptor_rejected"], [qsTr("Ignored"), "moves_forager_ignored"], [qsTr("Generated"), "moves_generated"],
                                [qsTr("Applied"), "moves_applied"], [qsTr("Moves/s"), "moves_per_second"]]
                            .filter(f => typeof mover.modelData[f[1]] === "number")
                            .reduce((all, f) => all.concat([{text: f[0], number: false}, {text: facts.count(mover.modelData[f[1]]), number: true}]), [])
                        delegate: Meta {
                            required property var modelData
                            Layout.fillWidth: true
                            horizontalAlignment: modelData.number ? Text.AlignRight : Text.AlignLeft
                            color: modelData.number ? Theme.text : Theme.muted
                            font.family: modelData.number ? facts.app.monoFamily : facts.app.bodyFamily
                            text: modelData.text
                        }
                    }
                }
            }
        }
        Repeater {
            model: facts.stats?.phases ?? []
            delegate: RowLayout {
                id: phase
                required property var modelData
                Layout.fillWidth: true
                Value { text: phase.modelData.phase_type }
                Meta { font.family: facts.app.monoFamily; text: qsTr("%1 steps  %2 ms").arg(facts.count(phase.modelData.steps)).arg(facts.count(phase.modelData.elapsed_ms)) }
            }
        }
    }
}
