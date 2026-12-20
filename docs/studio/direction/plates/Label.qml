import QtQuick

// The sketch loads Mona Sans through FontLoader, which lands on the variable
// font's 200 default; pinning wght to the requested weight restores the
// instance the app gets from QFontDatabase registration.
Text {
    color: Kit.text
    font.family: Kit.sans
    font.pixelSize: Kit.sizeUi
    font.variableAxes: font.family === Kit.sans ? ({ "wght": font.weight, "wdth": 100 }) : ({})
    textFormat: Text.PlainText
}
