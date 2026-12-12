import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// PLAN §8: quiet conversation, precise instruments. Graphite canvas, square
// structural panels, one-pixel separators, 4px spacing scale, no pills.
ApplicationWindow {
    id: root

    readonly property color canvas: "#141619"
    readonly property color rail: "#101215"
    readonly property color surface: "#1B1E22"
    readonly property color separator: "#30353B"
    readonly property color text: "#E9EDF1"
    readonly property color muted: "#A6B0BB"
    readonly property color mint: "#71DFBE"

    height: 900
    title: qsTr("SolverForge Studio")
    visible: true
    width: 1440

    font.pixelSize: 14

    AppController {
        id: controller

        Component.onCompleted: controller.initialize()
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        RowLayout {
            Layout.fillHeight: true
            Layout.fillWidth: true
            spacing: 0

            // Left rail: Sessions and Projects (PLAN §8).
            Rectangle {
                Layout.fillHeight: true
                Layout.preferredWidth: 220
                color: root.rail

                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 16
                    spacing: 4

                    Label {
                        Accessible.role: Accessible.Heading
                        Accessible.name: qsTr("Studio")
                        color: root.text
                        font.pixelSize: 15
                        font.weight: Font.DemiBold
                        text: qsTr("SolverForge Studio")
                    }

                    Item {
                        Layout.preferredHeight: 8
                    }

                    Repeater {
                        model: [
                            { label: qsTr("Sessions"), section: "sessions" },
                            { label: qsTr("Projects"), section: "projects" }
                        ]

                        delegate: Button {
                            required property var modelData

                            Layout.fillWidth: true
                            Accessible.name: modelData.label
                            flat: true
                            horizontalPadding: 8
                            leftPadding: 8
                            text: modelData.label

                            contentItem: Label {
                                color: root.text
                                horizontalAlignment: Text.AlignLeft
                                text: parent.text
                                verticalAlignment: Text.AlignVCenter
                            }

                            background: Rectangle {
                                color: root.surface
                            }
                        }
                    }

                    // Project sections appear once a project is open.
                    Label {
                        color: root.muted
                        font.pixelSize: 12
                        text: controller.projectPath === "" ? "" : qsTr("This project")
                    }

                    Repeater {
                        model: controller.projectPath === ""
                               ? []
                               : [qsTr("Models"), qsTr("Datasets"), qsTr("Profiles"),
                                  qsTr("Runs"), qsTr("Experiments"), qsTr("Artifacts")]

                        delegate: Button {
                            required property string modelData

                            Layout.fillWidth: true
                            Accessible.name: modelData
                            flat: true
                            horizontalPadding: 8
                            leftPadding: 16
                            text: modelData

                            contentItem: Label {
                                color: root.muted
                                horizontalAlignment: Text.AlignLeft
                                text: parent.text
                                verticalAlignment: Text.AlignVCenter
                            }

                            background: Rectangle {
                                color: "transparent"
                            }
                        }
                    }

                    Item {
                        Layout.fillHeight: true
                    }
                }
            }

            Rectangle {
                Layout.fillHeight: true
                Layout.preferredWidth: 1
                color: root.separator
            }

            // Center: quiet conversation with an anchored multiline composer.
            Rectangle {
                Layout.fillHeight: true
                Layout.fillWidth: true
                Accessible.name: qsTr("Conversation")
                Accessible.role: Accessible.Pane
                color: root.canvas

                ColumnLayout {
                    anchors.fill: parent
                    spacing: 0

                    ColumnLayout {
                        Layout.fillHeight: true
                        Layout.fillWidth: true
                        Layout.leftMargin: 24
                        Layout.rightMargin: 24
                        Layout.topMargin: 24
                        spacing: 8

                        Label {
                            Accessible.role: Accessible.Heading
                            Accessible.name: qsTr("Welcome")
                            color: root.text
                            font.pixelSize: 16
                            text: controller.projectPath === ""
                                  ? qsTr("Open a project, or start from an example")
                                  : qsTr("Project: %1").arg(controller.projectName)
                        }

                        Label {
                            Layout.fillWidth: true
                            color: root.muted
                            text: qsTr("Modeling, native solves, inspection and history work without a backend.")
                            wrapMode: Text.WordWrap
                        }

                        RowLayout {
                            spacing: 8

                            Button {
                                Accessible.name: qsTr("Open project")
                                text: qsTr("Open project")
                                onClicked: controller.openProject(controller.projectPath)
                            }

                            Button {
                                Accessible.name: qsTr("Try dispatch example")
                                text: qsTr("Try dispatch")
                                onClicked: controller.tryDispatch()
                            }

                            Button {
                                Accessible.name: qsTr("Connect backend")
                                text: qsTr("Connect backend")
                                onClicked: controller.connectBackend()
                            }
                        }

                        Item {
                            Layout.fillHeight: true
                        }
                    }

                    // Anchored multiline composer; drafts persist per session later (S01).
                    Rectangle {
                        Layout.fillWidth: true
                        Layout.margins: 16
                        Layout.preferredHeight: 88
                        color: root.surface
                        border.color: root.separator
                        border.width: 1

                        TextArea {
                            id: composer

                            anchors.fill: parent
                            anchors.margins: 8
                            Accessible.name: qsTr("Message SolverForge")
                            color: root.text
                            placeholderText: qsTr("Ask about the model, a run, or a decision…")
                            placeholderTextColor: root.muted
                            selectionColor: root.mint
                            wrapMode: TextArea.Wrap
                        }
                    }
                }
            }
        }

        // Bottom bar: backend and execution host, active jobs (PLAN §8).
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 28
            color: root.rail

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 16
                anchors.rightMargin: 16
                spacing: 16

                Label {
                    Accessible.name: qsTr("Backend state")
                    color: root.muted
                    font.pixelSize: 12
                    text: qsTr("Backend: %1").arg(controller.backendState)
                }

                Label {
                    Accessible.name: qsTr("Execution host")
                    color: root.muted
                    font.pixelSize: 12
                    text: qsTr("Host: %1").arg(controller.executionHost)
                }

                Label {
                    Accessible.name: qsTr("Active jobs")
                    color: root.muted
                    font.pixelSize: 12
                    text: qsTr("Jobs: %1").arg(controller.activeJobs)
                }

                Item {
                    Layout.fillWidth: true
                }

                Label {
                    color: root.muted
                    font.pixelSize: 12
                    text: controller.projectPath
                }
            }
        }
    }
}
