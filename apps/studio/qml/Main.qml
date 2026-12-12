import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import ai.solverforge.studio

// PLAN §8: quiet conversation, precise instruments. Graphite surfaces, one
// accent, square structural panels, one-pixel separators, 4px spacing.
ApplicationWindow {
    id: root

    property string section: "projects"
    readonly property bool hasProject: controller.projectPath !== ""

    color: Theme.canvas
    font.family: controller.bodyFamily
    font.pixelSize: Theme.sizeUi
    height: 900
    minimumHeight: 600
    minimumWidth: 960
    title: hasProject ? qsTr("%1 — SolverForge Studio").arg(controller.projectName)
                      : qsTr("SolverForge Studio")
    visible: true
    width: 1440

    AppController {
        id: controller

        Component.onCompleted: controller.initialize()
    }

    FolderDialog {
        id: folder

        title: qsTr("Open project")
        onAccepted: controller.openProject(selectedFolder)
    }

    AppearancePopup {
        id: appearance

        anchors.centerIn: Overlay.overlay
        controller: controller
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        RowLayout {
            Layout.fillHeight: true
            Layout.fillWidth: true
            spacing: 0

            // Left rail: Sessions and Projects; project destinations below.
            Rectangle {
                Layout.fillHeight: true
                Layout.preferredWidth: 248
                color: Theme.rail

                ColumnLayout {
                    anchors.fill: parent
                    spacing: 0

                    Item {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 56

                        Image {
                            id: lockup

                            Accessible.name: qsTr("SolverForge")
                            Accessible.role: Accessible.Graphic
                            anchors.left: parent.left
                            anchors.leftMargin: Theme.space(2)
                            anchors.verticalCenter: parent.verticalCenter
                            fillMode: Image.PreserveAspectFit
                            height: 40
                            mipmap: true
                            source: "../assets/brand/horizontal-dark.svg"
                            sourceSize.height: 80
                            width: 160
                        }

                        Text {
                            anchors.baseline: lockup.verticalCenter
                            anchors.baselineOffset: 5
                            anchors.left: lockup.right
                            anchors.leftMargin: -Theme.space(5)
                            color: Theme.muted
                            font.pixelSize: Theme.sizeUi
                            text: qsTr("Studio")
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 1
                        color: Theme.separator
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.margins: Theme.space(3)
                        spacing: 2

                        NavItem {
                            Layout.fillWidth: true
                            selected: root.section === "sessions"
                            text: qsTr("Sessions")
                            onClicked: root.section = "sessions"
                        }

                        NavItem {
                            Layout.fillWidth: true
                            selected: root.section === "projects"
                            text: qsTr("Projects")
                            onClicked: root.section = "projects"
                        }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.space(3)
                        Layout.rightMargin: Theme.space(3)
                        spacing: 2
                        visible: root.hasProject

                        Text {
                            Layout.bottomMargin: Theme.space(1)
                            Layout.fillWidth: true
                            Layout.leftMargin: Theme.space(3)
                            Layout.topMargin: Theme.space(3)
                            color: Theme.faint
                            elide: Text.ElideRight
                            font.pixelSize: Theme.sizeMeta
                            font.weight: Font.Medium
                            text: controller.projectName
                        }

                        Repeater {
                            model: [
                                { key: "models", label: qsTr("Models") },
                                { key: "datasets", label: qsTr("Datasets") },
                                { key: "profiles", label: qsTr("Profiles") },
                                { key: "runs", label: qsTr("Runs") },
                                { key: "experiments", label: qsTr("Experiments") },
                                { key: "artifacts", label: qsTr("Artifacts") }
                            ]

                            delegate: NavItem {
                                required property var modelData

                                Layout.fillWidth: true
                                selected: root.section === modelData.key
                                text: modelData.label
                                onClicked: root.section = modelData.key
                            }
                        }
                    }

                    Item {
                        Layout.fillHeight: true
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 1
                        color: Theme.separator
                    }

                    NavItem {
                        Layout.fillWidth: true
                        Layout.margins: Theme.space(3)
                        text: qsTr("Appearance")
                        onClicked: appearance.open()
                    }
                }
            }

            Rectangle {
                Layout.fillHeight: true
                Layout.preferredWidth: 1
                color: Theme.separator
            }

            // Center: header, conversation and the anchored composer.
            ColumnLayout {
                Layout.fillHeight: true
                Layout.fillWidth: true
                spacing: 0

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 56
                    color: Theme.canvas
                    visible: root.hasProject

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: Theme.space(6)
                        anchors.rightMargin: Theme.space(6)
                        spacing: Theme.space(3)

                        Text {
                            Accessible.role: Accessible.Heading
                            color: Theme.text
                            font.pixelSize: Theme.sizeTitle
                            font.weight: Font.DemiBold
                            text: controller.projectName
                        }

                        Rectangle {
                            Layout.preferredHeight: 22
                            Layout.preferredWidth: revision.implicitWidth + Theme.space(4)
                            border.color: Theme.separator
                            border.width: 1
                            color: Theme.surface
                            radius: Theme.radius
                            visible: controller.projectRevision !== ""

                            Text {
                                id: revision

                                Accessible.name: qsTr("Revision %1").arg(controller.projectRevision)
                                anchors.centerIn: parent
                                color: Theme.muted
                                font.family: controller.monoFamily
                                font.pixelSize: Theme.sizeMeta
                                text: controller.projectRevision.slice(0, 12)
                            }
                        }

                        Text {
                            color: Theme.faint
                            font.pixelSize: Theme.sizeMeta
                            text: controller.projectFiles === 1 ? qsTr("1 formulation file")
                                                                : qsTr("%1 formulation files").arg(controller.projectFiles)
                        }

                        Item {
                            Layout.fillWidth: true
                        }

                        StudioButton {
                            kind: "quiet"
                            text: qsTr("Open project…")
                            onClicked: folder.open()
                        }
                    }

                    Rectangle {
                        anchors.bottom: parent.bottom
                        color: Theme.separator
                        height: 1
                        width: parent.width
                    }
                }

                Item {
                    Layout.fillHeight: true
                    Layout.fillWidth: true

                    // First launch: what Studio is and the three ways in.
                    ColumnLayout {
                        anchors.centerIn: parent
                        spacing: Theme.space(4)
                        visible: !root.hasProject
                        width: Math.min(520, parent.width - Theme.space(16))

                        Image {
                            Accessible.ignored: true
                            Layout.preferredHeight: 56
                            Layout.preferredWidth: 56
                            mipmap: true
                            source: "../assets/brand/symbol-dark.svg"
                            sourceSize.height: 112
                            sourceSize.width: 112
                        }

                        Text {
                            Accessible.role: Accessible.Heading
                            Layout.fillWidth: true
                            color: Theme.text
                            font.pixelSize: Theme.sizeHero
                            font.weight: Font.DemiBold
                            text: qsTr("Bring a model. Keep it answerable.")
                            wrapMode: Text.WordWrap
                        }

                        Text {
                            Layout.fillWidth: true
                            color: Theme.muted
                            font.pixelSize: Theme.sizeBody
                            lineHeight: 1.35
                            text: qsTr("Open a folder with your formulation, or start from the dispatch example. Modeling, native solves and history work without a backend.")
                            wrapMode: Text.WordWrap
                        }

                        RowLayout {
                            Layout.topMargin: Theme.space(2)
                            spacing: Theme.space(2)

                            StudioButton {
                                kind: "primary"
                                text: qsTr("Try the dispatch example")
                                onClicked: controller.tryDispatch()
                            }

                            StudioButton {
                                kind: "secondary"
                                text: qsTr("Open project…")
                                onClicked: folder.open()
                            }
                        }

                        Text {
                            Layout.fillWidth: true
                            color: Theme.coral
                            font.pixelSize: Theme.sizeUi
                            text: controller.projectStatus
                            visible: controller.projectStatus !== ""
                            wrapMode: Text.WordWrap
                        }
                    }

                    // Project open, no conversation yet.
                    Column {
                        anchors.centerIn: parent
                        spacing: Theme.space(2)
                        visible: root.hasProject

                        Text {
                            anchors.horizontalCenter: parent.horizontalCenter
                            color: Theme.muted
                            font.pixelSize: Theme.sizeBody
                            text: qsTr("Ask about the model, a run or a decision.")
                        }

                        Text {
                            anchors.horizontalCenter: parent.horizontalCenter
                            color: controller.projectStatus === "" ? Theme.faint : Theme.coral
                            font.pixelSize: Theme.sizeMeta
                            text: controller.projectStatus === ""
                                  ? qsTr("Answers cite the formulation, the run and the judge.")
                                  : controller.projectStatus
                        }
                    }
                }

                // Anchored multiline composer.
                Rectangle {
                    Layout.bottomMargin: Theme.space(4)
                    Layout.fillWidth: true
                    Layout.leftMargin: Theme.space(6)
                    Layout.maximumWidth: 960
                    Layout.alignment: Qt.AlignHCenter
                    Layout.preferredHeight: Math.max(96, composer.implicitHeight + 52)
                    Layout.rightMargin: Theme.space(6)
                    border.color: composer.activeFocus ? Theme.mint : Theme.separator
                    border.width: 1
                    color: Theme.surface
                    radius: Theme.radius

                    TextArea {
                        id: composer

                        anchors.bottom: send.top
                        anchors.left: parent.left
                        anchors.margins: Theme.space(3)
                        anchors.right: parent.right
                        anchors.top: parent.top
                        Accessible.name: qsTr("Message")
                        background: null
                        color: Theme.text
                        font.pixelSize: Theme.sizeBody
                        placeholderText: qsTr("Ask about the model, a run, or a decision…")
                        placeholderTextColor: Theme.faint
                        selectedTextColor: Theme.mintInk
                        selectionColor: Theme.mint
                        wrapMode: TextArea.Wrap
                    }

                    Text {
                        anchors.left: parent.left
                        anchors.leftMargin: Theme.space(4)
                        anchors.verticalCenter: send.verticalCenter
                        color: Theme.faint
                        font.pixelSize: Theme.sizeMeta
                        text: qsTr("Connect a Hermes backend to send messages.")
                    }

                    StudioButton {
                        id: send

                        anchors.bottom: parent.bottom
                        anchors.margins: Theme.space(2)
                        anchors.right: parent.right
                        enabled: false
                        implicitHeight: 30
                        kind: "primary"
                        text: qsTr("Send")
                    }
                }
            }
        }

        // Status bar: backend, execution host, jobs (PLAN §8).
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 28
            color: Theme.rail

            Rectangle {
                anchors.top: parent.top
                color: Theme.separator
                height: 1
                width: parent.width
            }

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: Theme.space(4)
                anchors.rightMargin: Theme.space(4)
                spacing: Theme.space(5)

                StatusItem {
                    label: qsTr("Hermes")
                    value: qsTr("offline")
                }

                StatusItem {
                    filled: true
                    label: qsTr("Host")
                    tone: Theme.mint
                    value: controller.executionHost
                }

                StatusItem {
                    filled: controller.activeJobs > 0
                    label: qsTr("Jobs")
                    tone: controller.activeJobs > 0 ? Theme.amber : Theme.faint
                    value: controller.activeJobs
                }

                Item {
                    Layout.fillWidth: true
                }

                Text {
                    Accessible.name: qsTr("Project folder")
                    Layout.maximumWidth: 640
                    color: Theme.faint
                    elide: Text.ElideMiddle
                    font.family: controller.monoFamily
                    font.pixelSize: Theme.sizeMeta
                    text: controller.projectPath
                }
            }
        }
    }
}
