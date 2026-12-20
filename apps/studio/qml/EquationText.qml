pragma ComponentBehavior: Bound
import QtQuick
import ai.solverforge.studio

// A row of a formulation, typeset: variables in mathematical italic with
// their indices lowered, relations as proper symbols, in STIX Two Math.
// "van3: a3 + b3 <= 1" reads 𝑎₃ + 𝑏₃ ≤ 1. The source text stays the
// accessible name, so nothing is lost to screen readers or copying.
Text {
    id: equation

    /// LP-style text; a leading "name:" label is dropped.
    property string expression: ""

    function constraint(row: var, variable: var): string {
        const body = (row.terms ?? []).map((term, i) => {
            const coefficient = term[1]
            const sign = coefficient < 0 ? (i ? " − " : "−") : (i ? " + " : "")
            const magnitude = Math.abs(coefficient)
            return sign + (magnitude === 1 ? "" : magnitude + " × ") + variable(term[0])
        }).join("") || "0"
        const lo = row.lower, hi = row.upper
        if (lo != null && lo === hi) return body + " = " + hi
        if (hi == null) return lo == null ? body : body + " >= " + lo
        return (lo == null ? "" : lo + " <= ") + body + " <= " + hi
    }

    function italic(letter: string): string {
        const code = letter.charCodeAt(0)
        if (letter === "h") return "\u210E"
        if (code >= 97 && code <= 122) return String.fromCodePoint(0x1D44E + code - 97)
        if (code >= 65 && code <= 90) return String.fromCodePoint(0x1D434 + code - 65)
        return letter
    }
    function typeset(source: string): string {
        const body = source.replace(/^\s*[A-Za-z_][\w.]*\s*:\s*/, "").trim()
        const escaped = body.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
        return escaped
            .replace(/&lt;=/g, " ≤ ").replace(/&gt;=/g, " ≥ ").replace(/=&lt;/g, " ≤ ").replace(/=&gt;/g, " ≥ ")
            .replace(/(^|[^≤≥])=(?!=)/g, "$1 = ").replace(/&lt;/g, " &lt; ").replace(/&gt;/g, " &gt; ")
            .replace(/\*/g, " ")
            .replace(/\b([A-Za-z])([A-Za-z]*)(\d*)\b/g, (whole, first, rest, index) =>
                rest.length > 1 ? whole
                    : equation.italic(first) + (rest ? equation.italic(rest) : "") + (index ? "<sub>" + index + "</sub>" : ""))
            .replace(/\s+/g, " ")
            .replace(/ ([+\-≤≥=]) /g, " $1&nbsp;")
    }

    color: Theme.text
    font.family: Theme.math
    font.pixelSize: Theme.sizeMath
    text: typeset(expression)
    textFormat: Text.RichText
    Accessible.role: Accessible.StaticText
    Accessible.name: expression
}
