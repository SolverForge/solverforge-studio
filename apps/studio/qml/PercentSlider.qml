import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// A size in percent: a fader on 5% steps with its value read out in mono.
// Live sliders store every step; the others store once, on release.
RowLayout {
    id: control

    required property string name
    property int from: 50
    property int to: 200
    property int value: 100
    property bool live: false
    signal picked(int percent)

    spacing: Theme.space(2)

    Slider {
        id: fader

        Accessible.name: control.name
        Layout.preferredWidth: 200
        from: control.from
        to: control.to
        stepSize: 5
        snapMode: Slider.SnapAlways
        value: control.value
        onMoved: if (control.live) control.picked(Math.round(value))
        onPressedChanged: if (!pressed && !control.live && Math.round(value) !== control.value) control.picked(Math.round(value))
        // Arrow keys move without a press; store those steps too.
        Keys.onReleased: event => {
            if (!control.live && Math.round(value) !== control.value) control.picked(Math.round(value))
            event.accepted = false
        }
    }

    Text {
        Layout.preferredWidth: implicitWidth
        Layout.minimumWidth: metrics.width
        color: Math.round(fader.value) === 100 ? Theme.muted : Theme.text
        font.family: Theme.desktop?.monoFamily ?? ""
        font.pixelSize: Theme.sizeUi
        horizontalAlignment: Text.AlignRight
        text: Math.round(fader.value) + "%"

        TextMetrics {
            id: metrics
            font.family: Theme.desktop?.monoFamily ?? ""
            font.pixelSize: Theme.sizeUi
            text: "200%"
        }
    }
}
