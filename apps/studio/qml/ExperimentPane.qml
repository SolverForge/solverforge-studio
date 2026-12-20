pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

ColumnLayout {
    id: pane
    required property AppController app
    property string pending: ""
    property int serial: 0
    property var models: []
    property var card: null
    property var report: null
    property var datasets: []
    property var profiles: []
    property string error: ""
    property bool removing: false
    property bool frontierOnly: false
    readonly property var visibleCells: {
        const cells = report?.cells ?? []
        return frontierOnly ? cells.filter(cell => (cell.samples ?? []).some(sample => sample.frontier === true)) : cells
    }
    onFrontierOnlyChanged: results.positionViewAtBeginning()
    readonly property int total: datasets.length * profiles.length * repeats.value
    readonly property bool active: !!report && !!(report.statuses.queued || report.statuses.solving || report.awaiting_judge)
    signal closed()
    signal inspect(string modelId, string runId)
    spacing: Theme.space(3)

    function request(op: string, args: var) {
        error = ""
        pending = "trial:" + (++serial)
        app.workbench(pending, "workbench." + op, JSON.stringify(args))
    }
    function begin(id: string) {
        frontierOnly = false
        report = null
        card = null
        removing = false
        models = []
        name.clear()
        if (id) request("experiment", {experiment:id})
        else request("models", {})
    }
    function choose(id: string) {
        card = null
        datasets = []
        profiles = []
        request("model", {model:id})
    }
    function toggle(ids: var, key: string): var {
        return ids.includes(key) ? ids.filter(k => k !== key) : ids.concat(key)
    }
    Connections {
        target: pane.app
        function onWorkbenchReply(tag: string, text: string) {
            if (tag !== pane.pending) return
            pane.pending = ""
            const reply = JSON.parse(text)
            if (!reply.ok) { pane.error = reply.error; return }
            if (reply.deleted) { pane.closed(); return }
            if (reply.models) {
                pane.models = reply.models
                if (pane.models.length) { modelChoice.currentIndex = 0; pane.choose(pane.models[0].id) }
            } else if (reply.model) {
                pane.card = reply.model
                pane.datasets = reply.model.datasets.slice(0,1).map(d => d.id)
                pane.profiles = reply.model.profiles.filter(p => p.read_only).map(p => p.id)
                judge.currentIndex = Math.max(0, reply.model.profiles.findIndex(p => p.read_only))
            } else if (reply.experiment) pane.report = reply.experiment
        }
    }
    Timer {
        interval: 1000
        repeat: true
        running: pane.visible && pane.active && !pane.pending && !pane.error && !pane.removing
        onTriggered: pane.request("experiment", {experiment:pane.report.id})
    }
    RowLayout {
        visible: !!pane.report
        Item { Layout.fillWidth: true }
        StudioButton { visible: !!pane.report; enabled: !pane.pending; text: qsTr("Refresh"); onClicked: pane.request("experiment", {experiment:pane.report.id}) }
        StudioButton { visible: pane.active; enabled: !pane.pending; text: qsTr("Cancel solves"); onClicked: pane.request("experiment_cancel", {experiment:pane.report.id}) }
        StudioButton { visible: !!pane.report && !pane.active; enabled: !pane.pending; text: pane.removing ? qsTr("Keep") : qsTr("Delete…"); onClicked: pane.removing = !pane.removing }
        StudioButton { visible: pane.removing; enabled: !pane.pending; text: qsTr("Delete experiment and runs"); onClicked: pane.request("experiment_delete", {experiment:pane.report.id,confirmed:true}) }
    }
    Caption { visible: !!pane.error; text: pane.error; color: Theme.coral; Layout.fillWidth: true; wrapMode: Text.Wrap }
    RowLayout {
        visible: !pane.report
        ComboBox {
            id: modelChoice
            Layout.preferredWidth: 260
            model: pane.models
            textRole: "name"
            Accessible.name: qsTr("Model")
            onActivated: index => pane.choose(pane.models[index].id)
        }
        TextField { id: name; Layout.fillWidth: true; placeholderText: qsTr("Experiment name"); Accessible.name: placeholderText }
    }
    RowLayout {
        visible: !pane.report
        component Choices: ColumnLayout {
            id: choices
            required property string title
            required property var entries
            required property var selected
            signal picked(string key)
            Layout.fillWidth: true
            Layout.fillHeight: true
            Heading { text: choices.title }
            ListView {
                id: options
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                model: choices.entries
                ScrollBar.vertical: ScrollBar {}
                delegate: CheckBox {
                    required property var modelData
                    width: options.width
                    text: modelData.name
                    checked: choices.selected.includes(modelData.id)
                    onClicked: choices.picked(modelData.id)
                }
            }
        }
        Choices { title: qsTr("Datasets"); entries: pane.card?.datasets ?? []; selected: pane.datasets; onPicked: key => pane.datasets = pane.toggle(pane.datasets,key) }
        Choices { title: qsTr("Profiles"); entries: pane.card?.profiles ?? []; selected: pane.profiles; onPicked: key => pane.profiles = pane.toggle(pane.profiles,key) }
    }
    GridLayout {
        visible: !pane.report
        columns: 4
        Meta { text: qsTr("Compare under") }
        ComboBox { id: judge; model: pane.card?.profiles ?? []; textRole: "name"; Accessible.name: qsTr("Comparison profile"); Layout.fillWidth: true }
        Meta { text: qsTr("Repeats") }
        SpinBox { id: repeats; from: 1; to: 20; value: 1; editable: true; Accessible.name: qsTr("Repeats") }
        Meta { text: qsTr("Seconds per solve") }
        SpinBox { id: seconds; from: 1; to: 86400; value: 5; editable: true; Accessible.name: qsTr("Seconds per solve") }
        Meta { text: qsTr("Priority") }
        SpinBox { id: priority; from: 0; to: 10; value: 3; Accessible.name: qsTr("Priority") }
    }
    RowLayout {
        visible: !pane.report
        Layout.fillWidth: true
        spacing: Theme.space(6)
        Meter {
            Layout.fillWidth: true
            label: qsTr("Datasets %1  ×  Profiles %2  ×  Repeats %3").arg(pane.datasets.length).arg(pane.profiles.length).arg(repeats.value)
            used: pane.total
            limit: 200
            unit: qsTr("solves")
        }
        StudioButton {
            kind: "primary"
            text: pane.total > 200 ? qsTr("Limit: 200 solves") : qsTr("Queue %1").arg(pane.total)
            enabled: !pane.pending && pane.total > 0 && pane.total <= 200 && judge.currentIndex >= 0
            onClicked: pane.request("experiment_create", {name:name.text,datasets:pane.datasets,profiles:pane.profiles,judge:pane.card.profiles[judge.currentIndex].id,repeats:repeats.value,priority:priority.value,overrides:{solve:{seconds:seconds.value}}})
        }
    }
    Caption {
        visible: !!pane.report
        Layout.fillWidth: true
        text: !pane.report ? "" : qsTr("Comparison: %1  ·  %2  ·  %3 awaiting evaluation").arg(pane.report.judge_name ?? pane.report.judge).arg(Object.entries(pane.report.statuses).map(pair => pair[1] + " " + pair[0]).join("  ·  ")).arg(pane.report.awaiting_judge)
    }
    Caption {
        visible: !!pane.report?.judge_errors?.length
        Layout.fillWidth: true
        color: Theme.coral
        text: pane.report?.judge_errors?.[0]?.error?.error ?? ""
    }
    RowLayout {
        visible: !!pane.report
        Layout.fillWidth: true
        CheckBox {
            text: qsTr("Observed frontier only")
            checked: pane.frontierOnly
            onToggled: pane.frontierOnly = checked
        }
        Caption {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: qsTr("Frontier: no run is better on both score and time.")
        }
    }
    ListView {
        id: results
        visible: !!pane.report
        Layout.fillWidth: true
        Layout.fillHeight: true
        model: pane.visibleCells
        clip: true
        spacing: Theme.space(3)
        ScrollBar.vertical: ScrollBar {}
        header: Column {
            width: results.width
            Caption {
                width: parent.width
                visible: pane.frontierOnly && !pane.visibleCells.length
                wrapMode: Text.Wrap
                elide: Text.ElideNone
                text: pane.active ? qsTr("No timed feasible run yet. Results update as each run finishes.")
                                  : qsTr("No timed feasible runs.")
            }
            Repeater {
                model: pane.frontierOnly ? [] : pane.report?.ranking ?? []
                delegate: Heading {
                    required property var modelData
                    text: qsTr("%1.  %2   ·   %3/%4 feasible   ·   mean place %5").arg(modelData.place).arg(modelData.profile).arg(modelData.feasible).arg(modelData.finished).arg(modelData.average_place ?? "—")
                }
            }
        }
        delegate: ColumnLayout {
            id: cell
            required property var modelData
            width: results.width - Theme.space(5)
            Rule {}
            RowLayout {
                Caption { Layout.fillWidth: true; text: (pane.report?.dataset_names[ cell.modelData.dataset_id ] ?? cell.modelData.dataset_id) + "  ·  " + (pane.report?.profile_names[cell.modelData.profile_id] ?? cell.modelData.profile_id) }
                Meta { visible: !pane.frontierOnly; text: qsTr("%1/%2 evaluated").arg(cell.modelData.finished).arg(cell.modelData.runs) }
                StudioButton { visible: !pane.frontierOnly; text: qsTr("Open best"); enabled: !!cell.modelData.best; onClicked: pane.inspect(pane.report.model_id,cell.modelData.best.run_id) }
            }
            Meta { visible: !pane.frontierOnly && !!cell.modelData.best; text: qsTr("Best %1   ·   Median %2   ·   Worst %3   ·   %4 ms").arg(cell.modelData.best?.score ?? "—").arg(cell.modelData.median ?? "—").arg(cell.modelData.worst ?? "—").arg(cell.modelData.mean_elapsed_ms ?? "—") }
            Caption { visible: !pane.frontierOnly; Layout.fillWidth: true; wrapMode: Text.Wrap; text: (pane.report?.kpis ?? []).filter(k => cell.modelData.kpis[k.id] !== undefined).map(k => k.label + "  " + cell.modelData.kpis[k.id] + " " + k.unit).join("   ·   ") }
            Repeater {
                model: cell.modelData.samples ?? []
                delegate: RowLayout {
                    id: sample
                    required property var modelData
                    readonly property var record: modelData
                    visible: !pane.frontierOnly || record.frontier === true
                    Layout.fillWidth: true
                    StudioButton {
                        text: sample.record.repeat ? qsTr("Run %1").arg(sample.record.repeat) : qsTr("Open run")
                        Accessible.name: text + " · " + sample.record.run_id
                        onClicked: pane.inspect(pane.report.model_id, sample.record.run_id)
                    }
                    Caption {
                        Layout.fillWidth: true
                        wrapMode: Text.WrapAnywhere
                        color: sample.record.feasible === false ? Theme.coral : Theme.text
                        text: [sample.record.score ?? qsTr("No comparison score"), sample.record.status,
                            sample.record.elapsed_ms != null ? sample.record.elapsed_ms + " ms" : qsTr("Time unavailable"),
                            sample.record.feasible === false ? qsTr("Infeasible") : ""].filter(Boolean).join("  ·  ")
                    }
                    Meta { visible: sample.record.frontier === true; color: Theme.mint; text: qsTr("Observed frontier") }
                    StudioButton {
                        visible: !!sample.record.baseline_run
                        kind: "quiet"
                        text: qsTr("Δ %1 vs %2").arg(sample.record.delta ?? "—").arg(pane.report?.profile_names?.[pane.report.profiles[0]] ?? "")
                        Accessible.name: qsTr("Open paired baseline: %1").arg(text)
                        onClicked: pane.inspect(pane.report.model_id, sample.record.baseline_run)
                    }
                }
            }
        }
    }
}
