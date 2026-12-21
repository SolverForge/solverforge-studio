# Studio · visual direction

The before/after captures below record how the design changed. Current screenshots live in the [README](../../../README.md) and the [guides](../plans.md).

Companion to PLAN §8. PLAN stays the authority; its §8 now carries the
materials, the type and colour rules, "records, not headlines" and the sigil.

Reference frames, rendered natively (`qml6`) in Lumen with the bundled fonts
and the Serio wallpaper: `plate-check.webp`, `plate-experiment.webp`; sources in
`plates/`. The app before this work, captured the same way at 1920×1080: `now/`;
the same screens after it: `after/`.

## 1. What stays

- **Serio under a graphite veil, frosted rail.** The identity. Kept.
- **The palette.** In OKLCH the four accents are coral 23°, amber 72°, mint
  172°, blue 262°, all at L 0.75–0.84, C 0.11–0.15: two near‑complementary
  pairs (mint↔coral, amber↔blue). That is why it already reads well; the rules
  below protect it.
- **Square panels, 5 px radius on controls only, one‑pixel separators, 4 px
  grid.**
- **Mona Sans / JetBrains Mono**, and the Theme size scale 12 · 14 · 15 · 18 · 24.
- **Load analysis, the route map, the roster, the command palette.** These are
  already instruments. The rest of the app is brought up to them.

## 2. What is wrong now

Measured on the live build in Lumen (`now/`), and in source.

| # | Defect | Where |
|---|---|---|
| D1 | **Fields take the platform palette.** Search and text fields, combos and spin boxes render white when the platform palette is light or absent. No owned field component exists; about 100 stock `TextField`, `ComboBox`, `SpinBox` and `CheckBox` instances use Basic styling. Windows in light mode will show the same. | `now/models`, `now/artifacts`, `now/plan-investigation` |
| D2 | **Empty destinations are a caption in a void.** "No experiments yet" in 12 px, top left, over 1,600 px of wallpaper. | `now/experiments-empty`, Sessions |
| D3 | **Lists are web tables.** Models and Datasets: name, grey description, columns. Artifacts leads with 64‑character hashes and repeats an "Inspect" button on every row. | `now/models`, `now/artifacts` |
| D4 | **Forms are label/field stacks with prose.** Plan investigation, Study editor (255‑character guidance strings), Settings rows, export and register pages. | `now/plan-investigation` |
| D5 | **Flat hierarchy.** One 18 px heading everywhere; `Theme.sizeHero` (24) is defined and never used, while two views hard-code 19 px; page titles repeat the breadcrumb. | all pages |
| D6 | **The composer is pre-filled with machine IDs**: revision, plan hash and project ID written into the draft as prose. | `now/chat` |
| D7 | **Scores are raw strings**: `0hard/0medium/-353495soft`. | Runs, Compare |
| D8 | **No typeset mathematics.** PLAN names STIX Two Math; it is not bundled. Equations show only as LP text. | Formulation, Check |
| D9 | **Data sits straight on the veil.** Dense lists read over the waterfall's texture. | Models, Datasets, Runs |
| D10 | **Route colours are an unrelated rainbow.** | Map |
| D11 | **Verdicts as trailing words** ("Original formulation · fail"), with no shape and no position of their own. | Check inspector |

## 3. Principles

1. **Records, not headlines.** A screen states the thing by its mapped name and
   its value: "Van 3 capacity  101 > 100". No sentences about the result, no
   narration of the process, no helper subtitles. If a fact needs a sentence,
   it is a value missing from the screen.
2. **Every number is an instrument reading.** Mono, at the size of its role,
   with its unit, next to the limit it is read against.
3. **Three materials.** *Veil* (canvas over Serio), *Glass* (rail), *Plate*
   (`surface`). Data sits only on plates; Serio shows only between them.
   Empty space is therefore where the wallpaper is, never behind text.
4. **Authorities stay apart.** HiGHS, the judge and SolverForge each get a
   position, a shape and a word. They are never merged into one verdict.
5. **Selection is the conversation's context.** What is selected travels into
   chat as typed tags, never as text.

## 4. Typography contract

| Role | Family | Size | Weight |
|---|---|---|---|
| Page title | Mona Sans | 24 | 600 |
| Section heading | Mona Sans | 18 | 600 |
| Body | Mona Sans | 15 | 400 |
| Interface, labels, buttons | Mona Sans | 14 | 400 / 500 |
| Meta | Mona Sans | 12 | 400 |
| Readouts, IDs, digests, code | JetBrains Mono | the role's size | 400 |
| Equations | STIX Two Math | 32 display, 18 inline | — |

- No size off the scale, no letter‑spaced capitals, no width axis, no italic UI.
- Weights 400, 500 and 600 only.
- A readout takes the size of the line it sits in: the title's verdict number is 24 mono, a table cell is 14 mono.
- Mathematics uses the Unicode math alphabet (𝑎, 𝑏) in STIX Two Math, with real subscripts, never `a3`.
- Mona Sans is a variable font whose default instance is weight 200. Any code path that sets `font.variableAxes` must carry `wght`, or text falls back to ExtraLight. Seen in the plates; the app's `QFontDatabase` registration path is correct today.
- Bundle STIX Two Math (OFL) in `apps/studio/fonts` and register it in `fonts.rs`. Verify the faces that actually resolve on Linux and Windows.

## 5. Colour contract

| Token | Meaning |
|---|---|
| mint | pass, primary action, selection |
| coral | fail, over a limit |
| amber | attention, cost, a contributor |
| blue | pinned, fixed by the user, links |
| text / muted / faint | three levels of ink |
| canvas / rail / surface / raised / hover / separator | materials |

- Accents never become tinted fills (no alpha washes). Fills come from material tokens, accents draw edges, marks and readouts.
- **A new colour only when a function needs one**, derived by complementarity at the palette's own lightness and chroma. The first case is **held out** (PLAN §7): OKLCH 318°, which fills the widest hue gap (blue 262 → coral 23), gives `#D79FE9`.
- **Categorical series** (routes, vehicles, versions) use eight hues at L 0.80, C 0.12, taken from the same wheel: 23, 72, 122, 172, 217, 262, 318, 352. That gives `#FF9E99 #EDB161 #B1CA70 #5ED7B5 #4ED0F0 #93BEFF #DEA5F0 #F99DC6`. After eight, repeat with a dash pattern, never a new hue.

## 6. Components

Each one is a QML file in `apps/studio/qml/`. They replace stock controls and ad‑hoc layouts across every screen.

| Component | Replaces | Notes |
|---|---|---|
| app `palette` (Main) | stock control colours | Every palette role is set from Theme, so stock `TextField`, `ComboBox`, `SpinBox` and `CheckBox` render on graphite whatever the platform palette is. This fixes D1 at the root, so the four planned field components were cut. |
| `ScoreReadout` | `0hard/0medium/-353495soft` | neutral outlined H/M/S; aligned mono values, quiet zeros, negative scores in web red/amber/gold, neutral differences; expose level, meaning and value on hover and to screen readers |
| `Sigil`, `Digest` | bare digests | 5×5 mirrored mark from the digest's first hex digits, beside an 8‑character prefix; the full digest is the accessible name |
| `Witness` | "· fail" text | one authority: edge, shape (square fail, ring pass, triangle unknown), word, detail in mono |
| `Comb` | grey "98 loaded" lanes | one tick per unit, decade gaps, a capacity wall. Overflow is a coral band around every contributor, so no single item is blamed. |
| `EquationText` | LP text | the row typeset in STIX Two Math: mathematical italic variables, real subscripts, ≤ ≥ |
| `SpecRow` | label/value stacks | label, dotted leader, value (mono, with a sigil when it is a digest) |
| `ConstraintMix` | `127   56 / 3 / 68` | total in mono, a proportional bar and counts with the same level symbols as scores and search traces |
| `Meter` | budget text | segmented: one segment per run or wave, so cost can be counted |
| `RuleList` | condition paragraphs | one marked line per condition |
| Selection tags (Main) | IDs pasted into the draft | `scope` on the conversation: typed tags above the composer, sent ahead of the next message, cleared with × |
| `Vacancy` | "No X yet" captions | the destination's title and the operations that fill it, centred over the open wallpaper |

## 7. Screens, in loop order

1. **Check** (`plate-check`)
   - Title: the mapped constraint name plus a mono readout (`Van 3 capacity  101 > 100`), with the state word and shape on the right.
   - Three witnesses in a row.
   - Load: one comb per bin. The 3D volume stays behind Orbit/Table as the alternate view.
   - Equation plate below the combs.
   - Inspector: Repairs (move, cost, load deltas, Preview; pinned rows in blue with Unlock), Provenance as spec rows with sigils, then selection tags and the ask field.
   - Save regression is the one primary action.
2. **Formulation**
   - Every row typeset beside its source line.
   - Coefficient matrix cells shaded on the `surface → raised → hover` ramp by magnitude.
   - Residuals as readouts against bounds.
   - The decision-flow diagram keeps its form; its loads become combs.
   - Read‑from‑file and agent‑inferred equations get separate edges: solid for read, dashed for inferred.
3. **Experiments** (`plate-experiment`)
   - Composing is the matrix itself: versions × datasets × repeats, one square per run. Clicking a cell drops it.
   - Held‑out datasets use a violet header tick, neutral titles and an explicit use count.
   - The budget is steppers plus two meters (CPU, wall). The primary action carries the count ("Queue 20 runs").
   - Results reuse the matrix: each cell fills with its distribution strip and the paired difference in mono. Clicking a point opens its plan.
4. **Models · Datasets · Profiles · Runs**
   - Rows become specimens on a plate:
     - Models: name, a hard/medium/soft constraint-count bar, dataset count, last score readout.
     - Datasets: size readouts and lineage sigils.
     - Runs: a score sparkline and state shape.
   - Descriptions move to the inspector.
5. **Artifacts**
   - Kind and origin lead; then a sigil with the prefix and the size.
   - One inspect action on the selected row, not one button per row.
6. **Sessions and chat**
   - The composer uses selection tags instead of injected IDs.
   - The empty chat is a vacancy with the current selection's tags, ready to ask.
   - Tool activity collapses to one line per tool, with a state shape.
7. **Settings**
   - Each row is a name plus its control, with the value's source in meta ("default", "you") and a per-row reset.
   - Guidance strings are cut to nothing or to one short fact.
8. **Shell**
   - The project row in the rail gets its sigil and revision.
   - Page titles stop repeating the crumb.
   - The status strip shows gateway, jobs and a budget meter, as PLAN §8 asks.

**Copy pass, every screen.** Strings longer than one line are removed or turned into values. Current offenders are listed in §2 D4 (StudyEditor, SettingsView, WorkbenchView, RegisterPopup, ImportPopup, DispatchView).

## 8. Motion

- One curve and one duration for anything that moves in place: `OutCubic`, 140 ms, as the rail uses today.
- A readout that changes eases between values over 140 ms, so a scrubbed score stays readable.
- Selection draws a one‑pixel mint edge on every view that follows it. No connecting lines across panels.
- Nothing flies or scales in, and no modal is added. Previews appear inside the panel that owns them.
- Reduced motion turns all of it into an instant swap.

## 9. Status

The same direction applies to all screens. The shared plate, inspector,
workflow, breadcrumb and palette cover nested views and detached analysis.
Use the [issue sequence](../WORK.md) for the remaining feature-specific work.

| Area | Done here | Follow-up |
|---|---|---|
| Foundations | App palette from Theme (D1); STIX Two Math bundled and registered; `heldOut`, `series`, `sizeMath`, `motion` tokens; every literal font size and every letter‑spaced capital moved onto the scale | Wine check of the palette under a light Windows theme |
| Components | Sigil, Digest, Witness, Comb, EquationText, SpecRow, ScoreReadout, ConstraintMix, Meter, RuleList, Vacancy; parser and typesetting tests in `apps/studio/tests` | — |
| Check | Record title with mono reading and state shape; three witnesses; combs under the volume; instruments and source on plates; typeset inequality; provenance as spec rows with sigils | Repairs as rows with load deltas and the arrival shift; the substitution line (`99 + 1 + 1 = 101 > 100`) with each term linked |
| 3D load | Graphite anonymous load, mint identified, amber contributors, coral overflow as an outline; floor grid on schematic bins; the capacity rim drawn in text | Shading on the RHI path when accelerated rendering is present; contributor labels in the volume |
| Formulation | Coefficient nonzeros on the material ramp by magnitude; typeset constraints with bounds and signs | Link terms to source; read and inferred equations as solid and dashed edges |
| Experiments | Vacancy, selection product and solve-limit meter | The composing matrix of `plate-experiment` (versions × datasets × repeats), held‑out column, meters on the budget; results in the same matrix. Lands with PLAN issue #2 |
| Lists | Models as specimens (constraint mix, score readout) on plates; artifacts with sigils, binary sizes and the row as the action; run cards with score readouts | Datasets with lineage sigils; runs with a score sparkline; artifact kind and origin (the service does not report them yet) |
| Chat | Selection tags replace IDs injected into the draft | Tool activity as one line per tool with a state shape |
| Shell | Project row carries the revision's sigil | Status strip budget meter (PLAN §8 bottom bar) |
| Colour | Routes on the categorical series; plan overlays and tasks on material fills with accent edges; running border on Theme hues; floating chat on surface | — |
| Copy | 43 strings cut to a fact or turned into rule lists; no guidance paragraph left | Keep the grep: no `qsTr` over 90 characters except errors, confirmations, disclosures and accessible names |
| Motion | `Theme.motion` (140 ms OutCubic, 0 with reduced motion) on buttons, rail items, toggles and allocation bars | Readouts easing between values while scrubbing |
| Gates | qmllint 6.12 clean (29 warnings before): `QStringList`/`QString` members, the QQuickItem `state`/`data`/`resources` overrides, the `controller` id shadow, the untyped workspace object, and a qmllint path bug fixed in the Makefile | Frame sweep at 1280×800 / 1440×900 / 1920×1080 × 100/150/200 % |

## 10. Left out on purpose

- No new typefaces beyond STIX Two Math; Mona's width axis stays unused.
- No gradients, glows, glass on plates, pills, nested cards or illustrations.
- No onboarding tour or coach marks.
- No dashboard or landing page (PLAN §8).
