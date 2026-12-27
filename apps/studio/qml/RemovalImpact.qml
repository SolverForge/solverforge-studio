pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import ai.solverforge.studio

// What removing a record would take with it, or the records that prevent it.
// Each of those opens, since that is where the use can be ended.
ColumnLayout {
    id: impact
    required property AppController app
    required property string kind
    required property string subject
    property int serial: 0
    property string pending: ""
    property var preview: null
    readonly property string token: preview?.impact_token ?? ""
    readonly property bool allowed: !!token && !preview?.protected_by.length
    readonly property var blockers: preview?.blockers ?? []
    readonly property int most: 12
    signal follow(var link)
    function update() {
        preview = null
        pending = ""
        if (!subject) return
        pending = "impact:" + kind + ":" + subject + ":" + (++serial)
        app.workbench(pending, "workbench.impact", JSON.stringify({kind: kind, id: subject}))
    }
    onSubjectChanged: Qt.callLater(update)
    Connections {
        target: impact.app
        function onWorkbenchReply(tag: string, result: string) {
            if (!impact.pending || tag !== impact.pending) return
            impact.pending = ""
            impact.preview = JSON.parse(result)
        }
    }
    visible: !!subject
    spacing: Theme.space(1)
    Layout.fillWidth: true
    Layout.minimumWidth: 0
    Caption {
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        textFormat: Text.PlainText
        wrapMode: Text.WrapAnywhere
        elide: Text.ElideNone
        color: impact.allowed ? Theme.muted : Theme.coral
        text: !impact.preview ? qsTr("Checking affected records…") : !impact.preview.ok ? impact.preview.error
            : impact.blockers.length ? qsTr("In use")
            : qsTr("Affected: %1").arg(Object.entries(impact.preview.counts).map(([role, count]) => role + " × " + count).join(" · "))
        Accessible.role: Accessible.StaticText
        Accessible.name: text
    }
    Flow {
        Layout.fillWidth: true
        visible: impact.blockers.length > 0
        spacing: Theme.space(3)
        Repeater {
            model: impact.blockers.slice(0, impact.most)
            delegate: Crumb {
                required property var modelData
                width: Math.min(implicitWidth, impact.width)
                current: false
                elide: Text.ElideMiddle
                text: modelData.text
                onClicked: impact.follow(modelData)
            }
        }
        Caption { visible: impact.blockers.length > impact.most; text: qsTr("and %1 more").arg(impact.blockers.length - impact.most) }
    }
}
