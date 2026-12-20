import QtQuick
import QtTest
import ai.solverforge.studio

TestCase {
    name: "Instruments"
    EquationText { id: equation }
    ScoreReadout { id: score }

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
