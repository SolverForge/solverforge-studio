pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// Chooses the Problem that new work belongs to, or files a finished record in
// one. A Problem can be named here, so neither ever means leaving the page.
ColumnLayout {
    id: picker

    required property AppController app
    property var problems: []
    /// The chosen Problem, or null for work that stays unfiled.
    property var value: null
    /// {op, args} to send with the chosen Problem; null only reports a choice.
    property var filing: null
    readonly property string label: filing ? qsTr("File in Problem…") : qsTr("Unfiled")
    signal chosen(var problem)

    property bool naming: false
    property string failure: ""
    property string pending: ""
    property var target: null

    function send(op: string, args: var) {
        failure = ""
        pending = (op === "problem.create" ? "problem-new:" : "problem-pick:") + Date.now() + Math.random()
        app.workbench(pending, op, JSON.stringify(args))
    }
    function pick(problem: var) {
        if (!filing) { chosen(problem); return }
        if (!problem) return
        target = problem
        send(filing.op, Object.assign({problem: problem.id}, filing.args))
    }
    /// Open the list, for an action that chooses from it elsewhere.
    function ask() {
        naming = false
        choice.forceActiveFocus()
        choice.popup.open()
    }
    spacing: Theme.space(1)

    Connections {
        target: picker.app
        function onWorkbenchReply(tag: string, text: string) {
            if (!picker.pending || tag !== picker.pending) return
            picker.pending = ""
            const reply = JSON.parse(text)
            if (!reply.ok) { picker.failure = reply.error; return }
            if (tag.startsWith("problem-new:")) {
                picker.naming = false
                picker.pick(reply.problem)
            } else picker.chosen(picker.target)
        }
    }
    ComboBox {
        id: choice
        Layout.fillWidth: true
        visible: !picker.naming
        enabled: !picker.pending
        Accessible.name: qsTr("Problem")
        model: [picker.label].concat(picker.problems.map(p => p.name), qsTr("New Problem…"))
        displayText: picker.value?.name ?? picker.label
        onActivated: index => {
            if (index > picker.problems.length) {
                picker.naming = true
                field.clear()
                field.forceActiveFocus()
            } else picker.pick(index ? picker.problems[index - 1] : null)
            currentIndex = Qt.binding(() => picker.problems.findIndex(p => p.id === picker.value?.id) + 1)
        }
        currentIndex: picker.problems.findIndex(p => p.id === picker.value?.id) + 1
    }
    RowLayout {
        visible: picker.naming
        TextField {
            id: field
            Layout.fillWidth: true
            Layout.minimumWidth: 80
            enabled: !picker.pending
            placeholderText: qsTr("Problem name")
            Accessible.name: placeholderText
            onAccepted: if (text.trim()) picker.send("problem.create", {name: text.trim()})
            Keys.onEscapePressed: { picker.naming = false; choice.forceActiveFocus() }
        }
        StudioButton { text: qsTr("Create"); enabled: !!field.text.trim() && !picker.pending; onClicked: field.accepted() }
    }
    Caption { Layout.fillWidth: true; visible: !!text; color: Theme.coral; wrapMode: Text.Wrap; elide: Text.ElideNone; text: picker.failure }
}
