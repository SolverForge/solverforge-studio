# SolverForge Studio · Product plan

**The practitioner owns the mathematics. SolverForge does the search. Studio makes the result answerable to the original model.**

Native desktop · Rust + Qt Quick via CXX-Qt · [What it looks like](../../README.md).

This file defines the product. Section 9 records the completed implementation sequence. [WORK.md](WORK.md) describes the development process. Read `docs/agents/drift-guard.nisaba` at the start of each session.

## 1. Why Studio exists

At Optimization4All on 11 December 2026 (Q&A 00:53:56–01:00:04), Siva Visvesvaran described a practical trust problem. His colleagues know how to write mathematics, devise metaheuristics and inspect a formulation. If an agent builds a fast implementation they cannot read, how can they tell it solves the problem they wrote down? His answer: keep the validated model in the language the practitioner trusts, and test the faster implementation against it.

**Code is getting cheaper. Correctness isn't.** Studio gives an operations researcher the engineering capacity to try an idea, check it and ship it without first becoming a Rust programmer. When they already know which moves, decomposition or relaxation they want, Studio treats those as requirements.

The persistent unit is a **project**: the practitioner's folder. A project outlives every conversation, provider, build and failed experiment. Studio never requires converting a model into a universal language.

### Requests Studio must handle

| The practitioner asks | Studio delivers |
|---|---|
| "This model takes 45 minutes. Can I get a feasible answer in 30 seconds?" | Reproduce the baseline. Build a SolverForge optimizer for the same problem. Return the best checked result within the deadline. Keep the existing method if it wins. |
| "Change the removal move and compare it with what I have." | The change as reviewed source, a build with a recorded identity, a correctness check against the original, then a comparison on their datasets with what the search did. Failures stay in the record. |
| "A technician called in sick. Keep everything already dispatched. I have five seconds." | Freeze committed decisions, preview the changes, replan, check every commitment, report the real end-to-end time. |
| "Reproduce this paper." | Bind the paper's data, preprocessing and assumptions to an experiment. Keep chosen datasets held out until the final run. Separate reported, reproduced and differing values. |
| "Hand this optimizer to engineering." | A folder with source, locked dependencies, input and output schemas, the checker and regression cases that builds and runs without Studio or an agent. |

## 2. The loop

Everything in Studio serves one loop. Anything that does not serve it does not belong in Studio.

1. **Bring.** Open the practitioner's folder: a formulation (LP or MPS), data and known solutions, or a SolverForge project. Original bytes are kept; nothing is rewritten.
2. **Check.** HiGHS reads the formulation. The judge recounts the business rules from a mapping file the practitioner can read. A disagreement shows the exact assignment and the exact inequality, in the practitioner's names.
3. **Build.** A generated SolverForge project, built and registered with its identity: source, lockfile, compiler, settings and binary hashes. Its moves and settings can be changed as reviewed source.
4. **Compare.** One Experiments destination: optimizer versions × the practitioner's datasets × repeats. It runs in parallel under one budget, checks every plan, and shows what each search did.
5. **Ship.** Export a folder that builds and runs without Studio. Plans it produces come back in and are checked.

Hermes works alongside through the same operations as the desktop. Hermes decides what the agent may do.

### The sample project: the extra crate

Studio ships one sample project, opened through the same screens as any user project. It shows the whole loop in a minute. It is data, not code.

![Check: conversation and live analysis](visuals/studio-load.webp)

Van 2 starts with 98 crates and Van 3 with 99. Each holds 100. Two more crates must be assigned: C-100 (`a`) and C-101 (`b`). Sending them with Van 2 costs 9 and 6 extra minutes respectively.

- Binary decisions `a2 + a3 = 1`, `b2 + b3 = 1`. Minimize `9 a2 + 6 b2` minutes.
- Remaining capacity: `a2 + b2 ≤ 2`, `a3 + b3 ≤ 1`. The faulty optimizer in the sample allows two more on Van 3.
- **The trap:** with C-101 fixed to Van 2, both return the same optimum, so a benchmark-only check passes. Releasing the pin and checking every assignment exposes the fault.

| C-100 | C-101 | Loads V2 / V3 | Trusted model | Faulty optimizer |
|---|---|---|---|---|
| 2 | 2 | 100 / 99 | 15 min | 15 min |
| 2 | 3 | 99 / 100 | 9 min | 9 min |
| 3 | 2 | 99 / 100 | 6 min | 6 min |
| 3 | 3 | 98 / 101 | Infeasible | 0 min |

![Selection follows the row into formulation and code](visuals/studio-model.webp)

Clicking `101 > 100` shows `99 + 1 + 1`, highlights both contributors and jumps to the mapped row. Studio never invents a single guilty crate. With C-100 locked, C-101 is the only movable one; without the lock, both repairs show with their costs.

**Repairing a plan and correcting a model are different actions.** A repair creates a child plan. A correction produces a reviewed source change and reruns the affected cases.

![Preview the move before applying](visuals/transfer-preview.webp)

The move preview shows an outline at the destination with the original still visible: "Van 3: 101 → 100 · Van 2: 98 → 99 · 6 additional minutes." Discard leaves the original digest unchanged. Apply creates a child with the pin, cause and check report.

The native HiGHS probe for the sample runs with `make case` and must match `observed.txt` exactly.

## 3. Architecture and ownership

```text
Qt Quick desktop ─ CXX-Qt view models ─ crates/agent ──── any Hermes gateway (by address)
                                          │                 sessions, skills, permissions
                                   session tools via agent
                                          │
                                   owner-only IPC ───┐
                                         crates/service: project truth
                         revisions · operations · runs · experiments · artifacts
                             │                     │                         │
                    engine/ (Studio's own)    workers/highs         crates/validation
                    stock + user models       HiGHS C API            the judge
                    search via SolverForge    checks · bounds        recount from the
                    full search telemetry     restricted repair      practitioner's mapping
```

**One authority for each fact.**

- Each harness owns its sessions, permissions, approvals, isolation and model access.
- The project service owns projects, revisions, runs, experiments and artifacts.
- SolverForge owns search and its own score.
- HiGHS owns mathematical results for one formulation.
- The judge decides whether an assignment satisfies the business rules, from the practitioner's mapping, without calling any optimizer's score.
- The UI shows these records. Agent text never writes a score or approves a change.

| Path | Owns | Must never own |
|---|---|---|
| `apps/studio/` | The executable, CXX-Qt objects and list models, QML, accessibility, window state, native dialogs | SQL, solver logic, credentials in QML |
| `crates/project/` | Typed IDs, revisions, candidates, check reports, comparison rules | Qt, network, process launch |
| `crates/service/` | SQLite, artifacts, command dispatch, event journal, run queue, resource limits, experiments, project operations | Scoring code, agent permissions |
| `crates/agent/` | Gateway discovery, address connection, sign-in, resume, capability checks | A second agent loop, provider setup, permission rules |
| `crates/validation/` | The judge: mapping recount, formulation checks, reduction of failing cases, the `studio-check` worker | Calling an optimizer's score function |
| `workers/highs/` | Safe wrapper over pinned HiGHS: reading, solving, bounds, completion, restricted repair | UI callbacks, shared handles across jobs |
| `engine/` | Studio's model host (`host/`), app (`app/`), the four stock models (`models/`), test model (`testkit/`), runtime pins (`runtime/`) | Reformulating a user's rules |
| `samples/van-loading/` | The sample project: `load.lp`, its mapping, data, the SolverForge model with the seeded fault | Code Studio depends on |

**Studio owns its engine.** `engine/` is Studio source: change it like any other Studio code. Its models remain SolverForge models: search runs through `SolverManager`, scoring is incremental, and models are generated with `solverforge new`/`generate`. User models are registered SolverForge CLI projects; Studio generates a small engine crate for each one over `engine/host`.

**Process model.** A per-user service starts on demand behind an owner-only Unix socket or Windows named pipe with peer checks. There is one writer per project. A solve keeps running after the desktop closes. A crash marks unrecoverable work interrupted, keeps the last saved best plan, and never charges a duplicate request twice.

**No Python, PyO3, web views or JavaScript shell.** A practitioner may bring a project in any language. Studio reads it, and with Hermes runs its own commands in its own environment, then checks the results.

## 4. Records, commands and Hermes

### Durable records

- **Project:** stable ID, name, folder, revision graph. Portable sources and inputs stay in the project; connection state, the job database, credentials and builds stay outside it. SQLite with transactions, foreign keys and schema versions. Blobs are stored by SHA-256 through a temporary file, checksum and atomic rename before any reference commits.
- **Revision:** immutable digest of formulation, mapping, data, source, checker and assumptions, with parents and typed changes. It hashes actual bytes, including uncommitted ones. Changing a rule marks later results stale without rewriting earlier verdicts.
- **Candidate:** instance digest, stable assignments, ordered lists, explicit unassigned set, pins and units. Row numbers are never identities. Each field links to its source row and rule where a mapping exists; missing mappings are visible.
- **Run:** revision, build identity, effective settings with their origins, seed, budget, trajectory, termination, best plan, search telemetry and check report. Queue wait, build, search, checking and end-to-end time are kept separate.
- **Experiment:** optimizer versions (model build + profile), datasets, repeats, judge, budget, which datasets are held out, and the results.
- **Finding:** a claim, its conditions, its evidence runs and what superseded it. Findings never depend on agent memory.

### Commands

Each operation has a typed input, output, stable error codes, progress events and one native control. The desktop and Hermes call the same operation and produce the same records.

- Writes carry an idempotency key per project and caller: the same key and body return the original receipt, and a changed body conflicts.
- Reads return current state.
- A stale write is refused with the current revision.
- `preview` returns an immutable proposed change with the original digest, check report and expiry.
- `apply` rechecks revision, parent and digest in one transaction.

Events are stored as `(job, attempt, sequence, monotonic time, kind, payload)`; clients replay after a cursor. Run states: `queued → running → judging → completed`, plus `invalid`, `failed`, `cancelled`, `interrupted`. Job status and the solver's own termination stay separate. "Cancelled with a best plan" is incomplete, not failed. "No plan yet" is not "infeasible".

### Harnesses

Hermes and Pi are peers. Bind each conversation permanently to its original owner. Keep concurrent chats independent, including drafts, pending actions and recovery. Index only Studio-created session metadata. Search by harness, project, model and text. Never transfer memory or automatically switch owners.

Ship Pi as an unmodified standalone executable. Rust uses one persistent JSONL RPC connection over stdio per active Pi conversation. Pi runs locally with the user’s account access; project trust controls startup resources, not tool reach. Studio neither adds policy nor equates Pi with a sandbox. Keep private agent data outside projects. Sign-in belongs to Pi. Keep existing service path, revision, receipt and resource checks for all callers.

### Hermes integration

1. **Connect to any gateway.** Either local discovery through `hermes gateway attach`, or an address the user enters (`ws`, `wss`, `http`, `https`, any host). Sign-in is the gateway's own: session token or username and password; OAuth is refused clearly until supported. Remote tokens stay in memory by default. Only **Remember me** saves a verified token in OS credential storage for that gateway and profile. Never save a password. There is no SSH. The status bar shows gateway, profile, where solves run (always this computer) and connection state. Without a connection, everything local keeps working.
2. **Sessions.** Test real `session.create`, `prompt.submit`, streaming, tool progress, approval, clarification, cancellation and `session.resume`. Request, input, admission and session IDs stay distinct. An unanswered submission is resolved before anything is resent. A dropped connection never authorizes resending a write.
3. **Tools.** Like Hermes Desktop, Studio uses the tools the unmodified gateway already provides in the session workspace. No Hermes extension, Studio MCP server or profile edits. Hermes controls tool availability, isolation and approvals. Project operations stay in the Rust service. The ordinary terminal can use them where it can reach the project and service. A remote gateway does not imply access to local files. Switching tabs never redirects a pending operation.
4. **Persistence.** Sessions, drafts, attachments, search, rename and resumable work survive restarts. Switching profiles never mixes sessions. Deleting a session never deletes a project. Auto-resume is opt-in per project.
5. **Agent workflow.** Inspect the sources and findings, state the change and the hypothesis, propose a diff in a separate folder, build, run and check, and attach the evidence to a finding. The user reviews, accepts, revises or discards in the same screen. The trusted side (formulation, mapping, judge, parent model) is never edited to make a check pass.
6. **Integrity.** The same path checks apply to every caller, including symlinks. Imported projects, build scripts and tool output are treated as untrusted. Studio shows the real host, path, command and any data leaving the machine, and strips inherited secrets from child processes.

## 5. What Studio does

| Operations | Where in the desktop, and what must hold | Boundary tests |
|---|---|---|
| `status`, `models`, `model` | Engine status, catalog, descriptors, score levels, typed parameters | Wrong executable refused |
| `model_register`, `model_build`, `model_remove`, `variant_*` | Add a project, build with progress, show the build identity, refuse stale builds, branch and review variants | Failed build and version mismatch visible; removal keeps source files |
| `dataset_*`, `edits`, `changes` | Create, check without saving, edit, patch by ID, lineage, held-out mark | Exactly one source; stale or ambiguous writes refused |
| `profile_*` | Typed weights and settings, the default profile, JSON round trip | Unknown rules, wrong units and edits to Standard refused |
| `solve`, `evaluate`, `run`, `runs`, `cancel` | Background solves with priority, progress, search telemetry, stop keeping the best plan | A dead worker never stays "solving" |
| `explain`, `compare` | Constraint and entity matches, deltas, plans side by side | Scores under different weights are re-judged or refused |
| `fill`, `fill_apply` | Rank placements for an open item, apply one to a child | No implicit first choice; pins respected |
| `experiment_*`, `trends` | Optimizer versions × datasets × repeats, shared budget, live cells, search measurements, held-out final run, trends | Incompatible data refused; over-budget work never admitted |
| `check_*` | Formulation and mapping check, move preview, apply, discard, capture a regression | Unmapped decisions shown; a judge error is "unknown" |
| `export`, `export_optimizer` | One dataset or run; a complete optimizer folder | Missing plan, protected path, conflicting sources refused |

Cross-cutting rules:

- **Settings precedence:** model defaults, parent dataset, profile, one-off overrides, dataset settings; later wins, and the winning source is shown per field.
- **Limits:** 200 MiB per dataset file, 200 runs per experiment, 50 profiles per model, weights 0–1,000,000. Tested at the boundary and one past it.
- **Stock models:** employee scheduling, task scheduling, pickup and delivery routing, field service routing, plus any registered SolverForge CLI project. Every descriptor field is supported, not just the demo fields.
- **Roads:** the engine measures roads for new areas, keeps user travel matrices, and draws only real road geometry. A leg with no road is a visible gap with a reason, never a straight line. Downloads follow the global Network settings (offline, OpenStreetMap); there are no per-dataset grants.

## 6. Optimization engineering

### Keep and inspect the original

Studio starts from a folder, a formulation, a known solution, a hand-written heuristic, a paper or a Studio dataset. It keeps original bytes and records where they came from. It shows the formulation, variable domains, coefficient ranges, bounds, objective and assumptions, and separates equations read from a file from equations an agent inferred.

The mapping links each business ID to source variables, the optimizer's decision and the judge's rule, with source locations. Unmapped decisions, auxiliary variables, rounding and missing units are shown. A name match is not a mapping. A project without a mapping can still be inspected and solved; Studio shows exactly what cannot be checked.

### SolverForge leads construction and search

1. Generate an isolated CLI project, implement every placeholder, build, register, and expose it in the same catalog as the stock models. Score weights and search settings stay separate from business truth. The build identity is recorded, and Studio shows that the binary running contains the intended change.
2. **Check before measuring speed.** First score fixed plans without search and compare every rule with the judge, or with the parent model for a variant. Then run with SolverForge's `full_assert` mode, which compares incremental and fresh scores after every move. Only then search.
3. Practitioner-directed moves, replanning, decomposition and custom algorithms are reviewed source. External implementations run through a versioned file and process contract, and every output they produce is checked.

### HiGHS checks, bounds and repairs

One pinned native library with matching Rust bindings, behind a small owned module: one handle per job, destroyed exactly once, return codes checked separately from model status. LP and MIP first; convex QP only with a known analytic case. Integers are never relaxed silently.

| Operation | Procedure | What it may conclude |
|---|---|---|
| Target | Solve the original with recorded settings and limits; check the result | Optimal within stated tolerances when status and proof support it; otherwise best plan and bound separately |
| Check a plan | Rebuild the original variables, check domains and rows, pin decisions on a fresh copy | Whether a completion exists for these pins |
| Diagnose | Residuals, scale, conflicting pins; IIS only when supported | A demonstrated conflict, not a single blamed row |
| Relax | Clone, relax integrality explicitly, compare | A bound, never a feasible integer plan |
| Repair | Lock committed decisions, restrict the free part, solve within the remaining budget, re-check the whole plan | Optimal within the restriction at most; never a global bound |

Statuses stay distinct: optimal, infeasible, unbounded, infeasible or unbounded, time, node or iteration limit, interrupted, numeric failure, bad input, unknown. Bounds and gaps are shown in original units, and no percentage is shown when its denominator is near zero.

### The judge

The judge never calls an optimizer's score function. It prefers the practitioner's own checker or original model. A checker the agent wrote is labelled provisional until reviewed against examples. Studio keeps apart: agreement with the implementation, feasibility in the original mathematics, feasibility in the business rules, and quality. A judge error means **unknown**, never pass.

- **Arithmetic:** exact integers for counts and money; continuous residuals with absolute, relative and integrality tolerances.
- **Rejected input:** NaN, infinity, duplicates, unknown IDs and missing decisions.
- **Edge tests:** each side of every threshold, forbidden pairs, zero capacity, ties, objective sign, time zones and rounding.

For a mismatch, Studio saves the input, assignment, mapping, versions and the first differing term. It shrinks the case while the same disagreement holds, labels it "reduced", and saves it as a regression with one action.

## 7. Experiments and delivery

### One comparison

An experiment compares **optimizer versions** (a model build plus a profile) on **datasets** with **repeats**. All versions must accept the same data: the same model, or variants of the same parent with the same data schema.

- **Budget.** One budget per experiment: wall deadline, total CPU, memory per run and disk. The matrix and its cost are shown before starting. Runs execute in parallel on distinct cores, and each run's resources are reserved before launch and charged once. When the budget is spent, no run starts and partial results are kept. Limits are enforced by the operating system: cgroups through `systemd-run` on Linux, Job Objects on Windows. When enforcement is unavailable, the run is refused.
- **Checking.** Every plan is checked. With a formulation and mapping, the judge decides. Without one, the parent model re-scores the plan, labelled "scored by the original model".
- **Comparison rules.** Feasibility and unassigned work come first, then objective at matched budgets, then time to the same target. Per-dataset paired differences, sample counts and spread are shown; raw objectives are never averaged across unrelated scales. Failed attempts stay in the denominator. A best-known cost is not proof of optimality.
- **Search measurements** for every run: time to first feasible, feasibility over time, improvements per second, moves per second, rejections by move type, and time per phase. Missing values show "not measured", never zero.
- **Held-out datasets.** A dataset can be marked held out. It is left out of ordinary experiments and runs only in an explicit final run, which records when and how often it ran. Nothing is hidden from the user; the mark records intent and use.
- **Report.** "What did you learn?" opens a report with the change, matched results, exceptions, failed attempts, the diff, budget spent and commands to reproduce. A finding is saved only with its conditions and evidence.

SolverForge's benchmarking against other solvers lives in `solverforge-bench`, not in Studio.

### Delivery

An export contains:

- the selected source and lockfiles;
- the model card, assumptions and mapping;
- versioned input and output schemas;
- the chosen profile and termination;
- the checker and regression cases;
- build instructions, licenses and a manifest with a hash per file.

Targets are a native CLI, a library or a service. Credentials, private data and chat are left out by default. The export builds and runs from its own README, reproduces a known result, rejects invalid input and plans, and its results can be imported back into Studio and checked. Exported, built, checked and deployed are different states; deployment is a separate operation.

## 8. Visual and interaction design

**Quiet conversation, precise instruments.** Reading comfort comes from classic Hermes; the identity is Studio's own. The most striking object on screen is the data.

- **Scope:** [The visual direction](direction/DIRECTION.md) applies to every
  destination, dialog, inspector and detached window. A record keeps its identity,
  units, status and actions when it moves between views. Empty destinations name
  the work and offer the action that starts it; distinguish an empty collection
  from a filter with no matches, a pending request and a failed request.
- **Rail:** Sessions, Projects, Check, Formulation, Models, Datasets, Profiles, Runs, Experiments, Artifacts, Settings, always reachable.
  - Lists are newest first; project, model and text are filters, never prerequisites.
  - Several projects stay open at once.
  - One collapsible sidebar has the project switcher on top and up to three recent Studio sessions below.
  - Workflows open in the workspace with breadcrumbs and Back.
  - Context lives in a resizable, collapsible right inspector.
  - Sessions lists only Studio-created conversations, with or without a project.
  - There is one Experiments destination and no dashboard landing page.
  - Bottom bar: gateway, active jobs, budget.
- **Chat:** full chat, a draggable non-modal panel and a minimized status pill share one conversation and draft. Prose is selectable, with real tables, code diffs, typeset math and collapsible tool activity. Drafts and scroll position are kept per session.
- **Analysis:** resizable, detachable, closable; closing never cancels a job. Geometry is saved and restored safely across monitor changes.
- **Colour:** canvas `#141619`, rail `#101215`, surface `#1B1E22`, separators `#30353B`, text `#E9EDF1`, muted `#A6B0BB`, mint `#71DFBE`, amber `#FFBC64`, coral `#FF817D`, blue `#8FB7FF`. Status is always paired with words or shape.
  - Accents draw edges, marks and readouts; fills come from the materials, never an accent wash.
  - A new colour exists only for a function and is derived on the accents' own OKLCH wheel (hues 23, 72, 172, 262): held out is `#D79FE9` (318); categorical series are eight hues at L .80 C .12.
- **Materials:** veil (canvas over Serio), glass (rail), plate (surface). Data sits only on plates; the wallpaper shows between them.
- **Records, not headlines:** a screen names the thing and its reading ("Van 3 capacity 101 > 100"). No slogans, no narration of the process, no helper paragraphs; a condition list is one line per condition.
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
  - Connections: gateway address and sign-in, Hermes approval mode as Hermes reports it, auto-resume per project;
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

**Map styles.** The route map always shows real geographic context (street tiles, real road geometry), in one of four styles chosen on the map itself and remembered per project:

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

## 9. Completed implementation sequence

| Order | Issue | What the user gets |
|---|---|---|
| 1 | #7 Clear the ground | Less code, nothing visible breaks: retracted parity checklist, benchmark scripts, orphaned scripts and old permission tables removed |
| 2 | #1 Studio owns its engine | Road gaps drawn correctly at the source; full search telemetry from every model; four map drawing styles |
| 3 | #5 Any gateway; Hermes owns permissions | Connect by address with the gateway's sign-in; SSH and Studio's own permission rules gone |
| 4 | #8 Check any formulation | The Check screen works on any LP or MPS with a mapping; the van case becomes the sample project |
| 5 | #2 One comparison: Experiments | Compare optimizer versions on the user's datasets, in parallel, inside one budget, on Linux and Windows; Studies removed |
| 6 | #3 Author an optimizer | Change source, review it, build with identity, check it against its parent before comparing |
| 7 | #10 Project chat | Studio uses the existing Hermes tools in the project workspace |
| 8 | [#6 Ship and qualify](https://github.com/SolverForge/solverforge-studio/issues/6) | Standalone exports and installed Linux and Windows builds checked. Windows VM rendering above 33 ms accepted (software rendering, no GPU). No release. |

Each issue states what already exists, the steps with exact files and tests, and the commands that prove it is done. Every issue that changes code also updates `WIREFRAME.md`, the architecture diagram (`assets/studio-architecture.svg`) and the user documents it affects, in the same branch.

### Repository discipline

- Run `nisaba --quiet docs/agents/drift-guard.nisaba scan drift-guard/` at session start. Record changed decisions with `--supersedes`, then checkpoint and verify.
- Conventional commits with why-focused bodies. Gates run once on the final tree of a branch.
- `make check`, `make acceptance` and `make package` are the real entry points.
- Every crate inherits the workspace version and has its own lock updater in `csemver.toml`.
- A release happens only on explicit request: `csemver --dry-run`, then a rehearsal in a disposable clone (never a linked worktree), one coherent iteration per tag, gated on the exact commit shipped.

## 10. Release examination

On one commit:

- `make check` passes, Linux CI is green, and the Forgejo Windows build is green.
- Linux: an installable bundle. Windows: MSI and portable ZIP, signed through a free signing path, with verification documented. Each contains the Qt plugins, renderer assets, fonts, HiGHS, the engine, workers, notices and checksums.
- Update and rollback are tested on a copied database. A failed migration leaves the user's files untouched.

Every item is proven by building and running the installed software on this computer, and on the Forgejo Windows runner for Windows. Nothing needs outside people, separate accounts or another host.

- [ ] A fresh profile opens the sample project. The seeded fault is found even though the benchmark optimum agrees. The fault is corrected, and the source and judge hashes of the trusted side are unchanged.
- [ ] A practitioner project in its own toolchain is inspected, run, tested with another assignment and corrected without the user reading Rust. Both a complete mapping and an honest partial mapping are shown.
- [ ] An optimizer is built from a user project, changed as reviewed source, checked against its parent and compared in an experiment under a budget, with search measurements.
- [ ] Desktop and Hermes operations produce the same records, checks and history.
- [ ] Studio chats can inspect a model and run it without setup. Other Hermes chats on the same gateway receive no Studio tools. The profile stays unchanged.
- [ ] Studio connects to a gateway by address. Killing the client, switching profiles, dropping the connection, declining a tool and reopening lose no work, duplicate no write and never switch gateways.
- [ ] Every scientific surface supports selection, keyboard access, direct edits where meaningful and a link to its source, within the speed limits, on Linux and Windows.
- [ ] The exported optimizer builds and runs from its own README without Studio, the conversation or a model-provider account. It rejects an invalid plan, reproduces a known result, and its new results are checked back in Studio.

Every claim of done names the commit, the command and its output. A screenshot cannot certify an objective; a solver status cannot certify a business rule.
