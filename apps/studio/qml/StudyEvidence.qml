pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

WorkPage {
    id: sheet
    required property var report
    required property bool busy
    required property string notice
    property var history: []
    property var plan: null
    property string replaces: ""
    property string savedPath: ""
    signal request(string operation, var args)
    ownHeader: true
    inset: 0
    guarded: sheet.busy
    function begin() {
        savedPath = ""
        replaces = ""
        plan = null
        history = []
        claim.clear()
        conditions.clear()
        losses.clear()
        targetCost.clear()
        open()
        request("findings", {})
    }
    function inspect(ordinal: int) {
        const args = {review: report.review, ordinal: ordinal}
        if (targetCost.text.trim()) args.target = Number(targetCost.text)
        request("plan", args)
    }
    body: ColumnLayout {
        spacing: 0
        PageHeader {
            Crumb { text: qsTr("Investigation"); current: sheet.busy; onClicked: sheet.close() }
            Meta { text: "›" }
            Crumb { text: qsTr("Evidence") }
            Meta { text: "›" }
            Crumb { text: sheet.report?.candidate ?? ""; Layout.fillWidth: true }
            StudioButton {
                text: qsTr("Export report")
                enabled: !sheet.busy && !!sheet.report
                onClicked: sheet.request("export", {review:sheet.report.review, candidate:sheet.report.candidate, evidence:sheet.report.evidence})
            }
            StudioButton { text: qsTr("Back"); enabled: !sheet.busy; onClicked: sheet.close() }
            InspectorToggle { subject: qsTr("findings") }
        }
        TextField {
            Layout.fillWidth: true
            visible: !!sheet.savedPath
            Accessible.name: qsTr("Saved report path")
            readOnly: true
            selectByMouse: true
            text: sheet.savedPath
        }
        Caption { visible: !!sheet.notice; text: sheet.notice; color: Theme.coral; Layout.fillWidth: true; Layout.margins: Theme.space(3); wrapMode: Text.Wrap }
        InspectorSplit {
            Layout.margins: Theme.space(6)
            minimumSide: 420
            primary: ColumnLayout {
                spacing: Theme.space(2)
                Heading { text: qsTr("Observed frontier") }
                Caption {
                    Layout.fillWidth: true
                    color: Theme.muted
                    text: sheet.report ? qsTr("%1 valid of %2 attempted · %3 s CPU including setup and judge").arg(sheet.report.usage.valid).arg(sheet.report.usage.attempted).arg((sheet.report.usage.cpu_us / 1000000).toFixed(3)) : ""
                }
                Caption { text: qsTr("Checked cost and elapsed time within each case. Select a seed to inspect its final plan."); wrapMode: Text.Wrap; Layout.fillWidth: true }
                ListView {
                    id: points
                    Layout.minimumHeight: 72
                    Layout.preferredHeight: 135
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    clip: true
                    model: sheet.report?.observed_frontier ?? []
                    ScrollBar.vertical: ScrollBar {}
                    delegate: ItemDelegate {
                        id: point
                        required property var modelData
                        width: points.width - 16
                        enabled: !sheet.busy
                        highlighted: sheet.plan?.result.ordinal === modelData.ordinal
                        background: Rectangle {
                            color: point.highlighted ? Theme.raised : point.hovered ? Theme.hover : "transparent"
                            border.color: point.visualFocus ? Theme.mint : "transparent"
                            Rectangle { visible: point.highlighted; width: 3; height: parent.height; color: Theme.mint }
                        }
                        contentItem: Text {
                            text: point.text
                            color: point.highlighted ? Theme.mint : Theme.text
                            verticalAlignment: Text.AlignVCenter
                            elide: Text.ElideRight
                        }
                        text: qsTr("%1 · %2 · seed %3 · %4 · %5 s").arg(modelData.case.slice(0, 18)).arg(modelData.arm).arg(modelData.seed).arg(modelData.cost).arg((modelData.elapsed_us / 1000000).toFixed(3))
                        onClicked: { ordinal.text = String(modelData.ordinal); sheet.inspect(modelData.ordinal) }
                    }
                }
                RowLayout {
                    TextField { id: ordinal; placeholderText: qsTr("Trial number"); Accessible.name: placeholderText; Layout.fillWidth: true; validator: IntValidator { bottom: 1; top: 10000 } }
                    TextField { id: targetCost; placeholderText: qsTr("Target cost"); Accessible.name: placeholderText; Layout.fillWidth: true; validator: IntValidator { bottom: 0 } }
                    StudioButton { text: qsTr("Inspect trial"); enabled: !sheet.busy && ordinal.acceptableInput && (!targetCost.text || targetCost.acceptableInput); onClicked: sheet.inspect(Number(ordinal.text)) }
                }
                Caption {
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    color: Theme.mint
                    text: sheet.plan ? qsTr("Trial %1 · %2 · checked cost %3 · global bound and gap unavailable").arg(sheet.plan.result.ordinal).arg(sheet.plan.trial.arm).arg(sheet.plan.result.cost) : qsTr("No trial selected")
                }
                Caption {
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    visible: !!sheet.plan?.master
                    text: sheet.plan?.master ? qsTr("%1 routes from %2 seeds · fallback %3 · restricted bound %4 · pool gap %5 · %6 ms · %7").arg(sheet.plan.master.routes_available).arg(sheet.plan.master.sources.length).arg(sheet.plan.master.fallback_cost).arg(sheet.plan.master.restricted_bound ?? "—").arg(sheet.plan.restricted_start_gap == null ? "—" : (sheet.plan.restricted_start_gap * 100).toFixed(2) + "%").arg(sheet.plan.master.master_ms).arg(sheet.plan.master.mixed ? qsTr("Mixed start consumed") : qsTr("Single parent start consumed")) : ""
                }
                Canvas {
                    id: plot
                    Layout.fillWidth: true
                    Layout.preferredHeight: 94
                    property var steps: sheet.plan?.output?.trace?.filter(t => t[1] === 0) ?? []
                    property int selectedStep: -1
                    readonly property real endMs: Math.max(1, steps[steps.length - 1]?.[0] ?? 0)
                    readonly property var current: steps[selectedStep] ?? null
                    readonly property var snapshot: selectedStep >= 0 && selectedStep < (sheet.plan?.checked_snapshots ?? 0)
                                                    ? sheet.plan.output.snapshots[selectedStep][1] : null
                    readonly property string description: !current ? qsTr("Trace unavailable")
                        : (snapshot ? qsTr("Checked cost %1 · reported at %2 ms") : qsTr("Reported cost %1 at %2 ms · Showing final routes"))
                            .arg(current[2]).arg(current[0])
                    visible: steps.length > 0
                    activeFocusOnTab: true
                    Accessible.role: Accessible.Slider
                    Accessible.name: description
                    Accessible.onIncreaseAction: nextStep(1)
                    Accessible.onDecreaseAction: nextStep(-1)
                    function nextStep(delta: int) {
                        selectedStep = Math.min(steps.length - 1, Math.max(0, selectedStep + delta))
                    }
                    Keys.onLeftPressed: nextStep(-1)
                    Keys.onRightPressed: nextStep(1)
                    onStepsChanged: { selectedStep = steps.length - 1; requestPaint() }
                    onSelectedStepChanged: requestPaint()
                    onActiveFocusChanged: requestPaint()
                    MouseArea {
                        anchors.fill: parent
                        cursorShape: Qt.CrossCursor
                        function seek(px: real) {
                            const t = px * plot.endMs / Math.max(1, width - 2)
                            let i = plot.steps.length - 1
                            while (i > 0 && plot.steps[i][0] > t) --i
                            plot.selectedStep = i
                        }
                        onPressed: mouse => { plot.forceActiveFocus(); seek(mouse.x) }
                        onPositionChanged: mouse => { if (pressed) seek(mouse.x) }
                    }
                    onPaint: {
                        const c = getContext("2d")
                        c.clearRect(0, 0, width, height)
                        if (!steps.length) return
                        const end = endMs
                        const low = steps[steps.length - 1][2]
                        const range = Math.max(1, steps[0][2] - low)
                        c.strokeStyle = Theme.mint
                        c.lineWidth = 2
                        c.beginPath()
                        steps.forEach((s, i) => {
                            const x = s[0] * (width - 2) / end
                            const y = height - 4 - (s[2] - low) * (height - 8) / range
                            if (i) c.lineTo(x, height - 4 - (steps[i-1][2] - low) * (height - 8) / range)
                            c.lineTo(x, y)
                        })
                        c.stroke()
                        if (current) {
                            const x = current[0] * (width - 2) / end
                            const y = height - 4 - (current[2] - low) * (height - 8) / range
                            c.fillStyle = activeFocus ? Theme.blue : Theme.muted
                            c.fillRect(x, 0, 1, height)
                            c.fillRect(Math.min(width - 6, Math.max(0, x - 3)), y - 3, 6, 6)
                        }
                    }
                }
                Caption {
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    visible: !!sheet.plan
                    text: plot.description + (plot.current ? qsTr(" · Drag or use arrow keys") : "")
                        + (sheet.plan?.target == null ? "" : sheet.plan.checked_target_reported_ms != null
                           ? qsTr(" · Checked target at reported %1 ms").arg(sheet.plan.checked_target_reported_ms)
                           : sheet.plan.reported_target_ms != null ? qsTr(" · Target reported at %1 ms (unchecked)").arg(sheet.plan.reported_target_ms)
                           : qsTr(" · Target not observed"))
                }
                ScrollView {
                    Layout.minimumHeight: 48
                    Layout.preferredHeight: 150
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    clip: true
                    TextArea {
                        readOnly: true
                        Accessible.name: plot.snapshot ? qsTr("Checked routes at selected point") : qsTr("Checked final routes")
                        wrapMode: TextEdit.WrapAnywhere
                        text: (plot.snapshot ?? sheet.plan?.output?.routes)?.map((r, i) => (i+1) + "   " + r.join(" → ")).join("\n") ?? (typeof sheet.plan?.output === "string" ? sheet.plan.output : "")
                    }
                }
            }
            details: ColumnLayout {
                spacing: Theme.space(3)
                Heading { text: qsTr("Project findings") }
                Caption { Layout.fillWidth: true; wrapMode: Text.Wrap; text: sheet.report?.study.contract.hypothesis || qsTr("No hypothesis recorded") }
                TextField { id: claim; Layout.fillWidth: true; Accessible.name: placeholderText; placeholderText: qsTr("What did you learn?") }
                TextField { id: conditions; Layout.fillWidth: true; Accessible.name: placeholderText; placeholderText: qsTr("Family, scale and conditions") }
                TextField { id: losses; Layout.fillWidth: true; Accessible.name: placeholderText; placeholderText: qsTr("Losses and counterevidence") }
                RowLayout {
                    StudioButton {
                        kind: "primary"
                        text: sheet.replaces ? qsTr("Save replacement") : qsTr("Save finding")
                        enabled: !sheet.busy && !!sheet.report && claim.text.trim().length > 0 && conditions.text.trim().length > 0 && losses.text.trim().length > 0
                        onClicked: sheet.request("save_finding", {review: sheet.report.review, candidate: sheet.report.candidate, evidence: sheet.report.evidence, claim: claim.text, conditions: conditions.text, counterevidence: losses.text, supersedes: sheet.replaces})
                    }
                    StudioButton { visible: !!sheet.replaces; text: qsTr("Cancel"); onClicked: sheet.replaces = "" }
                }
                ListView {
                    id: findings
                    Layout.fillHeight: true
                    Layout.fillWidth: true
                    clip: true
                    model: sheet.history
                    spacing: Theme.space(4)
                    ScrollBar.vertical: ScrollBar {}
                    delegate: ColumnLayout {
                        id: note
                        required property var modelData
                        width: findings.width - 16
                        readonly property bool retired: sheet.history.some(item => item.supersedes === modelData.artifact)
                        Caption { Layout.fillWidth: true; wrapMode: Text.WrapAnywhere; color: note.retired ? Theme.muted : Theme.text; text: note.modelData.claim + "\n" + note.modelData.conditions + "\n" + note.modelData.counterevidence }
                        Caption { Layout.fillWidth: true; wrapMode: Text.WrapAnywhere; text: note.modelData.candidate + " · " + note.modelData.promotion + " · " + note.modelData.report.slice(0, 16) }
                        StudioButton { text: note.retired ? qsTr("Superseded") : qsTr("Supersede"); enabled: !note.retired; onClicked: { sheet.replaces = note.modelData.artifact; claim.text = note.modelData.claim; conditions.text = note.modelData.conditions; losses.text = note.modelData.counterevidence } }
                    }
                }
            }
        }
    }
}
