pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// What a run being put together sets for itself alone, beyond its row. The
// shared profile never changes; an empty field uses the profile's value.
Rectangle {
    id: panel
    required property AppController app
    property var draft: null
    property bool saving: false
    /// Whether the optimizer's plans have dates to freeze.
    property bool dated: false
    property string problemName: ""
    signal chose(var args)

    readonly property var solve: draft?.preview?.settings?.solve ?? ({})
    readonly property var own: draft?.overrides?.solve ?? ({})
    readonly property bool solving: draft?.evaluate !== true
    readonly property var changed: (draft?.changes ?? []).map(c => c.field)
    color: Theme.surface
    implicitHeight: fields.implicitHeight + 2 * Theme.space(3)

    function limit(key: string, value: var) {
        const overrides = JSON.parse(JSON.stringify(draft.overrides ?? {}))
        overrides.solve = overrides.solve ?? {}
        if ((overrides.solve[key] ?? null) === value) return
        if (value === null) delete overrides.solve[key]
        else overrides.solve[key] = value
        chose({overrides})
    }

    // ---- the profile this Problem prefers ------------------------------
    property int serial: 0
    property var preferred: null
    readonly property string pair: draft?.problem && draft?.preview?.model ? draft.problem + "\n" + draft.preview.model : ""
    onPairChanged: { preferred = null; ask() }
    function ask() { if (pair) send("targets", "problem.targets", {problem: draft.problem, kind: "model"}) }
    function send(kind: string, op: string, args: var) { app.workbench("settings:" + kind + ":" + (++serial), op, JSON.stringify(args)) }
    Connections {
        target: panel.app
        function onWorkbenchReply(tag: string, text: string) {
            const [family, kind, number] = tag.split(":")
            if (family !== "settings" || Number(number) !== panel.serial) return
            const reply = JSON.parse(text)
            if (kind === "prefer") { panel.ask(); return }
            if (reply.ok === true) panel.preferred = reply.items?.find(t => t.id === panel.draft?.preview?.model) ?? null
        }
    }

    component Name: Caption { Layout.fillWidth: true; Layout.minimumWidth: 0; Layout.preferredHeight: Theme.control; verticalAlignment: Text.AlignVCenter }
    component Entry: TextField {
        id: entry
        /// The value the run holds itself, and the one its profile gives.
        property string value: ""
        property string inherited: ""
        property bool different: false
        signal save()
        Layout.preferredWidth: 170
        enabled: !panel.saving
        horizontalAlignment: TextInput.AlignRight
        font.family: "JetBrains Mono"
        text: value
        placeholderText: inherited
        color: acceptableInput || !text ? Theme.text : Theme.coral
        onValueChanged: text = value
        onEditingFinished: save()
        Keys.onEscapePressed: { text = value; focus = false }
        Rectangle { width: 2; height: parent.height; color: Theme.amber; visible: entry.different }
    }

    GridLayout {
        id: fields
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: Theme.space(3)
        columns: 2
        columnSpacing: Theme.space(3)
        rowSpacing: Theme.space(2)

        Name { text: qsTr("Evaluate only") }
        CheckBox {
            Layout.alignment: Qt.AlignRight
            enabled: !panel.saving
            checked: !panel.solving
            Accessible.name: qsTr("Evaluate only")
            onClicked: {
                const wanted = checked
                checked = Qt.binding(() => !panel.solving)
                panel.chose({evaluate: wanted})
            }
        }
        Name { visible: panel.solving; text: qsTr("No improvement (s)") }
        Entry {
            objectName: "idleLimit"
            visible: panel.solving
            Accessible.name: qsTr("No improvement (s)")
            value: panel.own.unimproved_seconds ?? ""
            inherited: panel.solve.unimproved_seconds ?? ""
            different: panel.changed.includes("unimproved_seconds")
            validator: IntValidator { bottom: 1; locale: "C" }
            onSave: panel.limit("unimproved_seconds", text ? Number(text) : null)
        }
        Name { visible: panel.solving; text: qsTr("Queue priority") }
        SpinBox {
            id: priority
            Layout.preferredWidth: 170
            visible: panel.solving
            enabled: !panel.saving
            from: 0
            to: 10
            Accessible.name: qsTr("Queue priority")
            ToolTip.visible: hovered
            ToolTip.text: qsTr("10 first")
            readonly property int stored: panel.draft?.priority ?? 5
            value: stored
            onStoredChanged: value = stored
            // Several steps are one change.
            onValueModified: settle.restart()
            Timer { id: settle; interval: 500; onTriggered: if (priority.value !== priority.stored) panel.chose({priority: priority.value}) }
        }
        Name { visible: panel.dated; text: qsTr("Freeze before") }
        Entry {
            objectName: "freezeBefore"
            visible: panel.dated
            Accessible.name: qsTr("Freeze before")
            value: (panel.own.freeze_before ?? "").replace("T", " ")
            inherited: panel.solve.freeze_before?.replace("T", " ") ?? "YYYY-MM-DD HH:MM"
            different: panel.changed.includes("freeze_before")
            validator: RegularExpressionValidator { regularExpression: /[0-9]{4}-[0-9]{2}-[0-9]{2}[tT ][0-9]{2}:?[0-9]{2}/ }
            onSave: panel.limit("freeze_before", text ? text.replace(/^(.{10})[tT ]([0-9]{2}):?([0-9]{2})$/, "$1T$2:$3") : null)
        }
        StudioButton {
            readonly property string profile: panel.draft?.preview?.profile ?? ""
            readonly property bool clears: !!panel.preferred?.profile && panel.preferred.profile === profile
            Layout.columnSpan: 2
            Layout.maximumWidth: fields.width
            visible: !!panel.preferred
            kind: "quiet"
            text: clears ? qsTr("Use the model default for %1").arg(panel.problemName)
                         : qsTr("Prefer %1 for %2").arg(panel.draft?.preview?.profile_name ?? "").arg(panel.problemName)
            onClicked: panel.send("prefer", "problem.prefer", {problem: panel.draft.problem, model: panel.draft.preview.model, profile: clears ? "" : profile})
        }
    }
}
