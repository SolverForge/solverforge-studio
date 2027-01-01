import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Shapes
import QtQuick.Dialogs
import QtQuick.Effects
import QtQuick.Controls.impl
import QtQuick.Templates as Templates
import ai.solverforge.studio

// Exercise the actual Studio scene graph and input path in a WebGL context.
ApplicationWindow {
    visible: true
    width: 960
    height: 640
    color: Theme.canvas
    CapacityVolume {
        anchors.fill: parent
        unit: "crates"
        bins: [{ id: "Truck", capacity: 1000, load: 1000,
                 items: Array.from({length: 1000}, (_, i) => ({id: "Crate-" + i, quantity: 1})) }]
        onPicked: (bin, entity) => {
            selection = entity
            console.info("studio: picked", bin, entity)
        }
    }
}
