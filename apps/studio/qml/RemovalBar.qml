import QtQuick
import QtQuick.Layouts
import ai.solverforge.studio

// Asks once more before a record in a list goes, with what goes with it. The
// record is never opened for this: opening held-out data is recorded.
Rectangle {
    id: bar

    required property AppController app
    required property string kind
    property string subject: ""
    property string question: ""
    signal confirmed(string token)
    signal kept()
    signal follow(var link)

    function ask(id: string, words: string) {
        question = words
        subject = id
        keep.forceActiveFocus()
    }
    function leave() {
        subject = ""
        kept()
    }

    visible: subject !== ""
    color: Theme.surface
    border.color: Theme.coral
    implicitHeight: row.implicitHeight + Theme.space(4)
    Keys.onEscapePressed: leave()
    RowLayout {
        id: row
        anchors.fill: parent
        anchors.margins: Theme.space(2)
        spacing: Theme.space(2)
        ColumnLayout {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            Layout.leftMargin: Theme.space(2)
            spacing: Theme.space(1)
            Caption {
                Layout.fillWidth: true
                color: Theme.coral
                wrapMode: Text.Wrap
                elide: Text.ElideNone
                text: bar.question
                Accessible.role: Accessible.AlertMessage
                Accessible.name: text
            }
            RemovalImpact { id: impact; app: bar.app; kind: bar.kind; subject: bar.subject; onFollow: link => bar.follow(link) }
        }
        StudioButton { text: qsTr("Delete"); enabled: impact.allowed; onClicked: bar.confirmed(impact.token) }
        StudioButton { id: keep; kind: "quiet"; text: qsTr("Keep it"); onClicked: bar.leave() }
    }
}
