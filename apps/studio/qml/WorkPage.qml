pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

FocusScope {
    id: page
    required property WorkDeck deck
    property string origin
    property string destinationName
    property string guidance
    property string contextNote
    property var facts: []
    property bool guarded: false
    property bool form: guidance.length > 0
    property bool showInspectorToggle: form
    property bool ownHeader: false
    property int inset: Theme.space(6)
    property int topInset: ownHeader ? 0 : inset
    property alias body: panel.contentItem
    property alias nested: childDeck
    property Item previousFocus
    readonly property bool activePage: deck.current === page
    signal opened()
    signal closed()

    parent: deck
    anchors.fill: parent
    visible: activePage
    function open() {
        if (activePage) return
        deck.leave()
        previousFocus = Window.window?.activeFocusItem ?? null
        deck.current = page
        scroll.contentY = 0
        forceActiveFocus()
        opened()
    }
    function close() {
        if (!activePage) return
        childDeck.leave()
        deck.current = null
        if (previousFocus?.visible && previousFocus.enabled) previousFocus.forceActiveFocus()
        previousFocus = null
        closed()
    }
    Keys.onEscapePressed: event => {
        event.accepted = !guarded && !childDeck.current
        if (event.accepted) close()
    }
    ColumnLayout {
        anchors.fill: parent
        visible: !childDeck.current
        spacing: 0
        PageHeader {
            visible: !page.ownHeader
            Crumb { text: page.origin; Layout.maximumWidth: page.width * 0.4; elide: Text.ElideMiddle; current: page.guarded; onClicked: page.close() }
            Meta { text: "›" }
            Crumb { text: page.destinationName; Layout.fillWidth: true; Layout.minimumWidth: 0; elide: Text.ElideMiddle }
            StudioButton { text: qsTr("Back"); kind: "quiet"; enabled: !page.guarded; onClicked: page.close() }
            InspectorToggle { visible: page.showInspectorToggle }
        }
        InspectorSplit {
            available: page.form
            minimumCanvas: 610
            primary: Flickable {
                id: scroll
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: ScrollBar {}
                contentWidth: width
                contentHeight: Math.max(height, panel.height + page.topInset + page.inset)
                Control {
                    id: panel
                    x: page.inset
                    y: page.topInset
                    padding: 0
                    width: Math.max(0, scroll.width - 2 * x)
                    height: page.form ? implicitContentHeight : Math.max(0, scroll.height - y - page.inset)
                    background: Rectangle { color: Theme.surface }
                }
            }
            details: ScrollView {
                id: contextScroll
                rightPadding: Theme.space(3)
                bottomPadding: 0
                clip: true
                contentWidth: availableWidth
                ColumnLayout {
                    width: contextScroll.availableWidth
                    spacing: Theme.space(3)
                    Meta { text: page.contextNote; color: Theme.mint; Layout.fillWidth: true; elide: Text.ElideMiddle }
                    Caption { text: page.guidance; Layout.fillWidth: true; wrapMode: Text.Wrap; elide: Text.ElideNone }
                    Repeater {
                        model: page.facts
                        delegate: ColumnLayout {
                            id: fact
                            required property var modelData
                            Layout.fillWidth: true
                            spacing: Theme.space(1)
                            Rule {}
                            Meta { text: fact.modelData[0]; Layout.fillWidth: true }
                            Caption { text: String(fact.modelData[1]); Layout.fillWidth: true; wrapMode: Text.WrapAnywhere; elide: Text.ElideNone; textFormat: Text.PlainText; color: Theme.text }
                        }
                    }
                }
            }
        }
    }
    WorkDeck { id: childDeck }
}
