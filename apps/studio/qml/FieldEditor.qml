pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// One value with the editor its kind calls for (PLAN §5.5): a tick, a
// choice, a number, a date, an object's fields, a list's items, or JSON
// for anything without a shape. Objects and lists nest editors of their
// own; a change reports the whole new value through `edited`.
ColumnLayout {
    id: field

    /// The column or parameter: kind, label, options, fields, unit, optional.
    required property var param
    property var value
    property bool changed
    /// The choices a reference column offers, by table id.
    property var choices: ({})
    signal edited(var value)

    readonly property string kind: param.kind ?? "text"
    readonly property string label: param.label ?? param.name ?? ""
    readonly property var options: param.reference
        ? (param.optional ? [{value: "", label: qsTr("none")}] : []).concat(choices[param.reference] ?? [])
        : (param.options ?? [])
    readonly property var fields: param.fields ?? []
    readonly property bool numeric: ["integer", "number", "minutes", "duration_minutes"].includes(kind)

    function blank(item: var): var {
        return item.kind === "boolean" ? false : item.kind === "object" ? ({})
             : ["integer", "number", "minutes"].includes(item.kind) ? 0
             : item.kind === "location" ? [0, 0] : item.kind === "list" ? []
             : (item.options?.length ?? 0) > 0 ? item.options[0].value : ""
    }
    // A field shows only when its condition holds on the object around it.
    function applies(inner: var, record: var): bool {
        return !inner.when || inner.when.values.includes((record ?? {})[inner.when.field])
    }

    spacing: Theme.space(1)

    // An editor inside this one: QML refuses a type that holds itself, so a
    // nested editor is loaded when it is needed, with its value kept live.
    component Nested: Loader {
        id: nested
        required property var param
        property var value
        signal edited(var value)
        Layout.fillWidth: true
        Component.onCompleted: setSource("FieldEditor.qml", {param: param, choices: field.choices, value: value})
        onLoaded: (item as FieldEditor).edited.connect(v => nested.edited(v))
        Binding { target: nested.item; property: "value"; value: nested.value; when: nested.status === Loader.Ready }
        Binding { target: nested.item; property: "param"; value: nested.param; when: nested.status === Loader.Ready }
    }

    // A tick.
    CheckBox {
        visible: field.kind === "boolean"
        checked: field.value === true
        Accessible.name: field.label
        onToggled: field.edited(checked)
    }

    // A choice: the model's options, or the rows a reference names.
    ComboBox {
        id: choice
        visible: field.kind !== "boolean" && field.options.length > 0
        Layout.preferredWidth: 320
        Accessible.name: field.label
        textRole: "label"
        valueRole: "value"
        model: field.param.optional && !field.param.reference && !field.options.some(o => o.value === "")
               ? [{value: "", label: qsTr("not set")}].concat(field.options) : field.options
        currentIndex: Math.max(0, model.findIndex(o => o.value === (field.value ?? "")))
        onActivated: field.edited(currentValue === "" && field.param.optional ? undefined : currentValue)
    }

    // A number, a date or a line of text.
    RowLayout {
        visible: field.kind !== "boolean" && field.options.length === 0
                 && !["object", "list", "json", "location", "array"].includes(field.kind)
        spacing: Theme.space(2)
        TextField {
            id: line
            Layout.preferredWidth: field.numeric ? 140 : 320
            Accessible.name: field.label
            readonly property string original: field.value == null || typeof field.value === "object" ? "" : String(field.value)
            text: original
            placeholderText: field.kind === "date_time" ? "YYYY-MM-DDTHH:MM" : field.kind === "date" ? "YYYY-MM-DD"
                             : field.param.default != null && typeof field.param.default !== "object" ? String(field.param.default) : ""
            validator: field.kind === "integer" || field.kind === "minutes" ? integers
                       : field.kind === "number" ? decimals : null
            color: acceptableInput ? Theme.text : Theme.coral
            onEditingFinished: {
                if (text === original) return
                const t = text.trim()
                if (t === "")
                    field.edited(undefined)
                else if (field.numeric)
                    field.edited(Number(t))
                else
                    field.edited(field.kind === "date_time" && t.length === 16 ? t + ":00" : t)
            }
            IntValidator { id: integers }
            DoubleValidator { id: decimals; notation: DoubleValidator.StandardNotation }
        }
        Meta { text: field.param.unit ?? ""; visible: text !== "" }
    }

    // A place: latitude and longitude.
    RowLayout {
        visible: field.kind === "location"
        spacing: Theme.space(2)
        Repeater {
            model: [qsTr("latitude"), qsTr("longitude")]
            delegate: TextField {
                required property string modelData
                required property int index
                Layout.preferredWidth: 120
                Accessible.name: field.label + " " + modelData
                validator: DoubleValidator { notation: DoubleValidator.StandardNotation }
                readonly property string original: Array.isArray(field.value) ? String(field.value[index]) : ""
                text: original
                onEditingFinished: {
                    if (text === original) return
                    const both = Array.isArray(field.value) ? field.value.slice() : [0, 0]
                    both[index] = Number(text)
                    field.edited(both)
                }
            }
        }
    }

    // An object: each of its fields that applies, with its own editor.
    Repeater {
        model: field.kind === "object" && field.fields.length > 0 ? field.fields : []
        delegate: RowLayout {
            id: part
            required property var modelData
            readonly property var record: field.value && typeof field.value === "object" && !Array.isArray(field.value) ? field.value : (field.param.default ?? {})
            visible: field.applies(modelData, record)
            spacing: Theme.space(2)
            Meta { Layout.preferredWidth: 110; Layout.alignment: Qt.AlignTop; Layout.topMargin: 8; text: part.modelData.label ?? part.modelData.name }
            Nested {
                param: part.modelData
                value: part.record[part.modelData.name] ?? part.modelData.default
                onEdited: v => {
                    const next = Object.assign({}, part.record)
                    if (v === undefined)
                        delete next[part.modelData.name]
                    else
                        next[part.modelData.name] = v
                    field.edited(next)
                }
            }
        }
    }

    // A list: one editor per item, with remove, and add.
    ColumnLayout {
        visible: field.kind === "list" && field.fields.length > 0
        spacing: Theme.space(1)
        readonly property var items: Array.isArray(field.value) ? field.value : (field.param.default ?? [])
        Meta { visible: parent.items.length === 0; text: qsTr("None") }
        Repeater {
            model: field.kind === "list" && field.fields.length > 0 ? parent.items : []
            delegate: RowLayout {
                id: entry
                required property var modelData
                required property int index
                spacing: Theme.space(2)
                Rectangle { Layout.preferredWidth: 1; Layout.fillHeight: true; color: Theme.separator }
                Nested {
                    param: Object.assign({}, field.fields[0], {label: (field.fields[0].label ?? field.fields[0].name) + " " + (entry.index + 1)})
                    value: entry.modelData
                    onEdited: v => {
                        const items = Array.isArray(field.value) ? field.value.slice() : []
                        items[entry.index] = v
                        field.edited(items)
                    }
                }
                StudioButton {
                    Layout.alignment: Qt.AlignTop
                    kind: "quiet"
                    text: qsTr("Remove")
                    onClicked: field.edited((Array.isArray(field.value) ? field.value : []).filter((_, i) => i !== entry.index))
                }
            }
        }
        StudioButton {
            text: qsTr("Add %1").arg(((field.fields[0]?.label ?? field.fields[0]?.name) ?? qsTr("item")).toLowerCase())
            onClicked: field.edited((Array.isArray(field.value) ? field.value : []).concat([field.blank(field.fields[0])]))
        }
    }

    // Anything without a shape: JSON, kept only while it parses.
    TextArea {
        id: raw
        visible: field.kind === "json" || field.kind === "array"
                 || ((field.kind === "object" || field.kind === "list") && field.fields.length === 0)
        Layout.preferredWidth: 420
        Accessible.name: field.label
        font.family: "JetBrains Mono"
        font.pixelSize: Theme.sizeMeta
        wrapMode: TextEdit.WrapAnywhere
        readonly property string original: field.value === undefined ? "" : JSON.stringify(field.value, null, 1)
        text: original
        property bool parses: true
        color: parses ? Theme.text : Theme.coral
        onEditingFinished: {
            if (text === original) {
                parses = true
                return
            }
            if (text.trim() === "") {
                parses = true
                field.edited(undefined)
                return
            }
            try {
                const v = JSON.parse(text)
                parses = true
                field.edited(v)
            } catch (e) {
                parses = false
            }
        }
    }
}
