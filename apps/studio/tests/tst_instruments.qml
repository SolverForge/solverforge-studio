import QtQuick
import QtTest
import ai.solverforge.studio

TestCase {
    name: "Instruments"
    EquationText { id: equation }
    ScoreReadout { id: score }
    ScoreLevel { id: symbol; tier: "hard" }

    function test_level_identity() {
        compare(Theme.levelColor("hard"), Qt.color("#ef4444"))
        compare(Theme.levelColor("medium"), Qt.color("#f59e0b"))
        compare(Theme.levelColor("soft"), Qt.color("#fbbf24"))
        for (const tier of ["hard", "medium", "soft"]) {
            symbol.tier = tier
            verify(symbol.Accessible.name.toLowerCase().startsWith(tier))
            compare(symbol.implicitWidth, symbol.size)
            tryCompare(symbol.children[0], "status", Image.Ready)
            verify(symbol.children[0].source.toString().endsWith("level-" + tier + ".svg"))
        }
        symbol.tier = "custom"
        compare(symbol.Accessible.name, "custom")
        compare(symbol.explanation, "")
    }

    function test_level_state() {
        score.value = "-1hard/-2medium/-353495soft"
        for (const tier of ["hard", "medium", "soft"]) {
            const number = findChild(score, "amount-" + tier)
            compare(number.color, Theme.levelColor(tier))
            symbol.tier = tier
            symbol.amount = number.text
            verify(symbol.Accessible.name.endsWith(" · " + number.text))
            compare(symbol.children[0].color, Theme.muted)
            score.difference = true
            compare(number.color, score.ink)
            score.difference = false
        }
        symbol.amount = ""
        score.value = "0hard/+1medium/-2soft"
        compare(findChild(score, "amount-hard").color, Theme.muted)
        compare(findChild(score, "amount-medium").color, score.ink)
    }

    InspectorSplit {
        id: split
        width: 690
        height: 260
        minimumStackHeight: 540
        primary: Item {}
        details: Item { property string draft: "" }
    }

    function test_compact_inspection() {
        verify(split.compact)
        verify(!split.expanded)
        compare(split.primary.height, split.height)
        split.inspecting = true
        verify(split.expanded)
        compare(split.details.height, split.height - 2 * split.inset)
        split.details.draft = "pending edit"
        split.width = 1200
        verify(!split.compact)
        verify(!split.stacked)
        split.width = 690
        split.inspecting = false
        compare(split.primary.height, split.height)
        compare(split.details.draft, "pending edit")
    }

    function test_scores() {
        score.value = "-1hard/0medium/-2.5soft"
        compare(score.levels.length, 3)
        compare(score.levels[0].amount, "-1")
        compare(score.levels[1].level, "medium")
        compare(score.levels[2].amount, "-2.5")
        for (const raw of ["", "—", "..hard", "0hard/", "1.2.3soft", "<b>"]) {
            score.value = raw
            compare(score.levels.length, 0)
            compare(score.Accessible.name, raw)
        }
    }

    function test_constraint() {
        const variable = i => "x" + i
        const row = {terms: [[1, -1], [2, 1], [3, -2]], lower: 0, upper: 7}
        compare(equation.constraint(row, variable), "0 <= −x1 + x2 − 2 × x3 <= 7")
        compare(equation.constraint({lower: 0, upper: 0}, variable), "0 = 0")
        compare(equation.constraint({lower: 0, upper: null}, variable), "0 >= 0")
        compare(equation.constraint({lower: null, upper: 0}, variable), "0 <= 0")
        equation.expression = "capacity: h2 <= 7 & <img>"
        verify(equation.text.includes("ℎ<sub>2</sub>"))
        verify(equation.text.includes("≤"))
        verify(!equation.text.includes("<img>"))
        compare(equation.Accessible.name, equation.expression)
    }
}
