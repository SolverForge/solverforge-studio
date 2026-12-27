# Studio · visual direction

The before/after captures below record how the design changed. Current screenshots live in the [README](../../../README.md) and the [guides](../plans.md).

## Interaction and visual rules

**Quiet conversation, precise instruments.** Reading comfort comes from classic Hermes; the identity is Studio's own. The most striking object on screen is the data.

- **Scope:** This direction applies to every
  destination, dialog, inspector and detached window. A record keeps its identity,
  units, status and actions when it moves between views. Empty destinations name
  the work and offer the action that starts it; distinguish an empty collection
  from a filter with no matches, a pending request and a failed request.
- **Rail:** Sessions, Problems, Check, Formulations, Models, Datasets, Profiles, Runs, Experiments, Artifacts, Settings, always reachable.
  - Lists are newest first; directory, model and text are filters, never prerequisites.
  - Several directories stay open at once. A Problem has its own identity and versioned definition. It owns its formulations, runs and experiments; models, datasets and sessions are shared references.
  - Problems is a destination, never a global selector. Show scope in the relevant breadcrumb. Keep up to three recent conversations in the sidebar.
  - Workflows open in the workspace with breadcrumbs and Back. The breadcrumb names where a record belongs; the one Back, first in every page header, restores where the reader was, with filters, selection and scroll.
  - Context lives in a resizable, collapsible right inspector.
  - Sessions lists only Studio-created conversations, with independent, optional Directory and Problem controls.
  - There is one Experiments destination and no dashboard landing page.
  - Bottom bar: gateway, active jobs, budget.
- **Chat:** full chat, a draggable non-modal panel and a minimized status pill share one conversation and draft. Prose is selectable, with real tables, code diffs, typeset math and collapsible tool activity. Drafts and scroll position are kept per session.
- **Analysis:** resizable, detachable, closable; closing never cancels a job. Geometry is saved and restored safely across monitor changes.
- **Colour:** canvas `#141619`, rail `#101215`, surface `#1B1E22`, separators `#30353B`, text `#E9EDF1`, muted `#A6B0BB`, mint `#71DFBE`, amber `#FFBC64`, coral `#FF817D`, blue `#8FB7FF`. Status is always paired with words or shape.
  - Accents draw edges, marks and readouts; fills come from the materials, never an accent wash.
  - A new colour exists only for a function and is derived on the accents' own OKLCH wheel (hues 23, 72, 172, 262): held out is `#D79FE9` (318); categorical series are eight hues at L .80 C .12.
- **Materials:** veil (canvas over Serio), glass (rail), plate (surface). Data sits only on plates; the wallpaper shows between them.
- **Native, not a web page:** toolbars, tables, splitters and in-place editors fill the window. No page titles, section headings or labels above a panel; the sidebar already says where you are.
  - Records of one kind share one table, with the selected record drawn below it. Every table sorts by its headers and works from the keyboard.
  - A run being put together is a row of the Runs table with editable cells. An amber edge marks a value that differs from the run it came from; a coral edge marks the one that keeps it from starting.
  - Looking at a record never changes a run being put together.
- **Records, not headlines:** a screen names the thing and its reading ("Van 3 capacity 101 > 100"). No text that explains the interface or narrates the process; a condition list is one line per condition. Names, column headers, errors, confirmations and disclosures keep their words. Icon buttons give their name on hover and to screen readers.
- **State:** the octagon of the SolverForge mark. Its outline fills and empties while solving, closes when feasible, stays partly drawn when stopped or failed, and turns solid when infeasible. Shape carries the state before colour does.
- **Digests** show as a sigil (a mirrored 5×5 mark from the digest) beside an 8-character prefix.
- **Shape:** square panels, 5 px rounding on controls only, one-pixel separators, a 4 px spacing scale; no pills, ornamental headings or nested cards.
- **Type:** Mona Sans bundled and registered natively for the interface; a user-selected installed family replaces it. JetBrains Mono for code and aligned numbers; STIX Two Math for equations. Verify the fonts that actually resolve.
  - Sizes only from the scale: 12 meta, 14 interface, 15 body, 18 heading, 24 title, 32 display equation. Weights 400, 500, 600. No letter-spaced capitals.
  - Mona Sans is variable with a weight-200 default: any code that sets `font.variableAxes` must carry `wght`.
- **Motion:** one in-place change, 140 ms OutCubic (`Theme.motion`); nothing flies in, no modals; reduced motion is instant.
- **Settings:** one destination, searchable.
  - Appearance;
  - Keyboard: every binding configurable, conflicts shown before saving;
  - Network: offline, OpenStreetMap;
  - Data: locations, sizes, import, cache clearing;
  - Connections: gateway address and sign-in, Hermes approval mode as Hermes reports it, auto-resume per directory;
  - About.

  Values apply immediately, show their source and reset per item.
- **Run controls** belong to the next run: profile, limits, priority. Reusable defaults live in the model's profiles.
- **Keyboard defaults** match Hermes Desktop: Ctrl+N new session, Ctrl+Shift+F session search, Ctrl+B sidebar, Ctrl+J chat pane, Ctrl+K or Ctrl+P palette. Ctrl+F searches the page. Studio keeps `/` page search and `g` navigation chords.

### Interaction

- **One selection, many views.** A selection is `(project, revision, run, entity kind, IDs, time, constraint)` with history. Select C-101, ask in chat, then ask for its inequality: every view follows. Agent focus requests use typed IDs checked against the current revision, never free text.
- **Scrub a solution, not a movie.** Dragging across the score plot shows the saved plan at that time; schedule, map, score and violations change together. Pin two instants to see only what changed.
- **Counterfactual edits.** Drag to propose a move, see the fresh check, apply or discard. A late result from an older drag never overwrites a newer one. Keyboard and table actions do the same.

| Surface | What must hold |
|---|---|
| Load | Shell, crates, selection, orbit, section, isolate; labelled **schematic** when only capacity is known |
| Map | Pan, zoom, isolate vehicle, numbered stops, linked timeline, unplanned visits; only real road geometry, with gaps where no road exists |
| Schedule | Virtualized lanes, open tasks, time off, precedence, overlaps, linked roster |
| Formulation and source | Indexed equations expanded to rows, sparse matrix, residuals, mapped source side by side |
| Experiments | Trajectories, time to target, distributions, paired differences, per-seed drill-down; clicking a point opens its plan |

**Map styles.** The route map always shows real geographic context (street tiles, real road geometry), in one of four styles chosen on the map itself and remembered for the catalog or directory:

1. **Original** — the street map as mapped;
2. **Schematic** — no basemap, stop points and route lines only (what Studio shows before any area is measured);
3. **Monochrome hacker** — dark monochrome basemap, bright outlines, terminal-green accents;
4. **Synthwave grid** — dark basemap over a neon perspective grid, coral and blue accents.

All four styles use the same stops, routes, gaps, selection and source links; only the background changes. A style is drawing only: it never changes what is solved, measured or checked.

Drawing uses the Qt scene graph with native RHI buffers, with picking on the same transform and an accessible table beside it. If accelerated rendering fails, interaction still works with a visible diagnosis. A static image is never a fallback.

**Speed:** at 1440×900 with 1,000 crates or 10,000 scheduled items, p95 frame time ≤ 33 ms while manipulating and p95 selection feedback ≤ 100 ms, with no solving or blocking disk work on the UI thread. Also tested at 1280×800 and 1920×1080 at 100, 150 and 200% scale, keyboard-only, with reduced motion and long labels.

### Linux review loop for every screen change

```sh
lumen-cli ensure studio-dev "$app --data-dir $TMPDIR/studio-review --project $project" --owner studio
lumen-cli accessibility studio-dev
lumen-cli tree studio-dev --all
lumen-cli frame studio-dev "$TMPDIR/before.png"
lumen-cli click studio-dev "$x" "$y"        # x, y from the live tree, never from a concept image
lumen-cli frame studio-dev "$TMPDIR/after.png"
lumen-cli feedback studio-dev
```

Never drive the user's own project. Check names, clipping, focus, fonts and the actual result. Windows needs its own native check.

## Design review history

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
| D8 | **No typeset mathematics.** STIX Two Math was not yet bundled. Equations show only as LP text. | Formulation, Check |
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
| Empty destination, conversation title | Mona Sans | 24 | 600 |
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
- **A new colour only when a function needs one**, derived by complementarity at the palette's own lightness and chroma. The first case is **held out**: OKLCH 318°, which fills the widest hue gap (blue 262 → coral 23), gives `#D79FE9`.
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
| `Octagon` | status dots and words | a run's state, named on hover |
| `IconButton` | text buttons in toolbars | one icon, its name and key on hover |
| `ResultPane`, `ResultFacts` | the scrolling run report | the search history and plan, with what produced them and their costs beside |
| `ComparePane`, `TrendsPane` | the full-value comparison and the solve list with its own buttons | what differs between runs, worst change first; one indicator over the solves behind it |
| `ModelTable`, `ProfileTable` | the model rows and grouped profile list | the shared table, with a model's rules or a profile's settings below it |
| `RecordTable`, `ColumnHead`, `DatasetsPane` | the grouped dataset list | the shared sortable table, and every input with the selected one drawn below it |
| `RunsPane`, `CellEditor` | the run list and the form beside a dataset | the table, its editable row and the picker that opens over a cell |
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
   - Composing is the matrix itself: versions × datasets × repeats, one octagon per run. Inputs and versions are added at its edges, in either order, with no model to choose first.
   - No version is ranked until every run is in and checked.
   - The list counts failed and missing runs in coral, beside those finished.
   - Searches sit below the matrix, one strip per version over shared seconds, never on one score axis: each is scored by its own profile.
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
   - Show the revision in the analysis header.
   - Page titles stop repeating the crumb.
   - The status strip shows gateway, jobs and a budget meter.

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

| Area | Done here | Follow-up |
|---|---|---|
| Foundations | App palette from Theme (D1); STIX Two Math bundled and registered; `heldOut`, `series`, `sizeMath`, `motion` tokens; every literal font size and every letter‑spaced capital moved onto the scale | Wine check of the palette under a light Windows theme |
| Components | Sigil, Digest, Witness, Comb, EquationText, SpecRow, ScoreReadout, ConstraintMix, Meter, RuleList, Vacancy; parser and typesetting tests in `apps/studio/tests` | — |
| Check | Record title with mono reading and state shape; three witnesses; combs under the volume; instruments and source on plates; typeset inequality; provenance as spec rows with sigils | Repairs as rows with load deltas and the arrival shift; the substitution line (`99 + 1 + 1 = 101 > 100`) with each term linked |
| 3D load | Graphite anonymous load, mint identified, amber contributors, coral overflow as an outline; floor grid on schematic bins; the capacity rim drawn in text | Shading on the RHI path when accelerated rendering is present; contributor labels in the volume |
| Formulation | Coefficient nonzeros on the material ramp by magnitude; typeset constraints with bounds and signs | Link terms to source; read and inferred equations as solid and dashed edges |
| Experiments | Vacancy, selection product and solve-limit meter | The composing matrix of `plate-experiment` (versions × datasets × repeats), held‑out column, meters on the budget; results in the same matrix. |
| Lists | Models as specimens (constraint mix, score readout) on plates; artifacts with sigils, binary sizes and the row as the action; run cards with score readouts | Datasets with lineage sigils; runs with a score sparkline; artifact kind and origin (the service does not report them yet) |
| Chat | Selection tags replace IDs injected into the draft | Tool activity as one line per tool with a state shape |
| Shell | Analysis header carries the revision | Status strip budget meter |
| Colour | Routes on the categorical series; plan overlays and tasks on material fills with accent edges; running border on Theme hues; floating chat on surface | — |
| Copy | 43 strings cut to a fact or turned into rule lists; no guidance paragraph left | Keep the grep: no `qsTr` over 90 characters except errors, confirmations, disclosures and accessible names |
| Motion | `Theme.motion` (140 ms OutCubic, 0 with reduced motion) on buttons, rail items, toggles and allocation bars | Readouts easing between values while scrubbing |
| Gates | qmllint 6.12 clean (29 warnings before): `QStringList`/`QString` members, the QQuickItem `state`/`data`/`resources` overrides, the `controller` id shadow, the untyped workspace object, and a qmllint path bug fixed in the Makefile | Frame sweep at 1280×800 / 1440×900 / 1920×1080 × 100/150/200 % |

## 10. Left out on purpose

- No new typefaces beyond STIX Two Math; Mona's width axis stays unused.
- No gradients, glows, glass on plates, pills, nested cards or illustrations.
- No onboarding tour or coach marks.
- No dashboard or landing page.
