import QtQuick
import QtQuick.Layouts
import ai.solverforge.studio

// Road access is disclosed before anything is fetched: what is missing, where
// it comes from and what is sent.
Rectangle {
    id: notice
    /// The service's `workbench.roads` answer for one dataset.
    property var roads: null
    /// Offers to fetch the roads now, for a page that has not drawn the plan.
    property bool drawable: false
    readonly property bool needed: !!roads?.travels && (!roads.cached || !!roads.source?.modes)
    signal draw()
    signal networkSettings()

    visible: needed
    implicitHeight: words.implicitHeight + Theme.space(6)
    color: Theme.surface
    border.color: roads?.blocked ? Theme.amber : Theme.separator
    ColumnLayout {
        id: words
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: Theme.space(3)
        spacing: Theme.space(1)
        Caption {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            elide: Text.ElideNone
            color: notice.roads?.blocked ? Theme.amber : Theme.text
            text: notice.roads?.blocked ? (notice.roads?.due ? qsTr("Road downloads are off in Settings → Network")
                : qsTr("Solving uses the stored matrix. Drawing routes needs downloads in Settings → Network."))
                : notice.roads?.due ? qsTr("Travel times need local road data. Missing roads download automatically.") : qsTr("Drawing routes may download roads. Solving uses the stored matrix.")
            Accessible.role: Accessible.StaticText
            Accessible.name: text
        }
        Meta {
            Layout.fillWidth: true
            wrapMode: Text.WrapAnywhere
            elide: Text.ElideNone
            text: [notice.roads?.cached ? ""
                   : notice.roads?.source?.kind === "solverforge"
                   ? qsTr("Demo roads · %1 MiB from %2\nsha256 %3")
                     .arg(((notice.roads.source.bytes ?? 0) / 1048576).toFixed(1)).arg(notice.roads.source.url)
                     .arg(notice.roads.source.sha256)
                   : qsTr("OpenStreetMap · %1").arg(notice.roads?.source?.url ?? ""),
                   notice.roads?.source?.modes
                   ? qsTr("Fetch %1 roads around the dataset's places from %2")
                     .arg(notice.roads.source.modes.travel.join(", ")).arg(notice.roads.source.modes.url)
                   : ""].filter(line => line !== "").join("\n")
        }
        Meta { text: notice.roads?.attribution ?? "" }
        RowLayout {
            spacing: Theme.space(2)
            StudioButton { visible: notice.drawable && !notice.roads?.blocked; text: qsTr("Download and draw"); onClicked: notice.draw() }
            StudioButton { visible: !!notice.roads?.blocked; text: qsTr("Open network settings"); onClicked: notice.networkSettings() }
        }
    }
}
