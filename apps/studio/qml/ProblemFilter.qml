import QtQuick
import QtQuick.Controls

// Narrows a list that spans every Problem. It filters this list only.
ComboBox {
    id: filter
    property var problems: []
    /// "" for every record, "unfiled", or a Problem ID.
    property string value: ""
    function accepts(record: var): bool {
        return !value || (value === "unfiled" ? !record.problem : record.problem === value)
    }
    implicitWidth: 200
    Accessible.name: qsTr("Filter by Problem")
    model: [qsTr("All Problems"), qsTr("Unfiled")].concat(problems.map(p => p.name))
    readonly property int chosen: value === "" ? 0 : value === "unfiled" ? 1 : problems.findIndex(p => p.id === value) + 2
    currentIndex: chosen
    onActivated: index => {
        value = index === 0 ? "" : index === 1 ? "unfiled" : problems[index - 2].id
        currentIndex = Qt.binding(() => filter.chosen)
    }
}
