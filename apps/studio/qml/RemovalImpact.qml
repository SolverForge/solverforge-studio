pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import ai.solverforge.studio

Caption {
    id: impact
    required property AppController app
    required property string kind
    required property string subject
    property int serial: 0
    property string pending: ""
    property var preview: null
    readonly property string token: preview?.impact_token ?? ""
    readonly property bool allowed: !!token && !preview?.protected_by.length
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
    Layout.fillWidth: true
    Layout.minimumWidth: 0
    textFormat: Text.PlainText
    wrapMode: Text.WrapAnywhere
    elide: Text.ElideNone
    color: allowed ? Theme.muted : Theme.coral
    text: !preview ? qsTr("Checking affected records…") : !preview.ok ? preview.error
        : preview.protected_by.length ? qsTr("In use: %1").arg(preview.protected_by.join(", "))
        : qsTr("Affected: %1").arg(Object.entries(preview.counts).map(([role, count]) => role + " × " + count).join(" · "))
}
