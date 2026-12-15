# SolverForge Studio

<div align="center">

<img src="assets/studio-hero.png" alt="Cordelia optimizing at her desk, helped by the Studio mascots" width="720">

[![CI](https://github.com/SolverForge/solverforge-studio/actions/workflows/ci.yml/badge.svg)](https://github.com/SolverForge/solverforge-studio/actions/workflows/ci.yml)

</div>

A shift opens up tomorrow morning. Who can cover it without breaking a rest
rule, and what else would have to move? SolverForge Studio lets you try the
change against a copy of the roster, see who gains hours and keep the original
plan for comparison.

Studio is a native desktop app for scheduling, routing and checking optimization
models. You can run the solver locally without an account. If you have an LP
model of your own, you can check a proposed assignment against its equations
and inspect the rows that failed.

[Install Studio](#install) or [build it from source](#build-from-source).
For a first run, open **Datasets → A month of shifts**, set a time limit and
press **Solve**. Open **Inspect plan** while it runs.

<p align="center">
  <img src="assets/screens/models.webp" alt="The Models view listing pick-up and delivery routing, field service routing, task scheduling and employee scheduling, with constraint counts by level" width="800">
</p>

## Solve a scheduling or routing problem

Studio comes with four ready models: employee scheduling, task scheduling,
field service routing, and pick-up and delivery routing. Each one carries demo
datasets, so you can pick a model, choose a dataset and press Solve.

The roster changes as the solver finds better assignments. Choose **Hold view**
to read one without stopping the solve. Click a saved point in the search
history to revisit the plan behind that score, then **Follow latest** to catch up.

<p align="center">
  <img src="assets/screens/roster.webp" alt="A live monthly roster showing open shifts, rest periods and the hard, medium and soft scores above the schedule" width="960">
</p>

When the solve finishes you get the final score, whether the plan is
feasible, how long it took, and a list of what the
plan still costs, constraint by constraint, with the number of matches for each.
Click a cost to see the exact shifts or visits behind it. Type a name into the
explain field ("Ada North", a vehicle, a visit) to see every rule that touches
it.

<p align="center">
  <img src="assets/screens/run.webp" alt="A finished employee scheduling solve: score, feasibility, elapsed time, the score history chart and the cost of each constraint" width="800">
</p>

Evaluate scores a plan exactly as it stands, without solving, which is how you
check a schedule somebody made by hand. Tick two or more runs and press Compare
to see their scores, indicators and constraint costs in one table, with the
values that differ from the first run in amber.

<p align="center">
  <img src="assets/screens/compare.webp" alt="Two runs compared: a 60 second solve against the untouched demo plan, with assigned shifts, hours, cost and fairness side by side" width="800">
</p>

You can rename a run, cancel one mid-solve and keep the best plan found so
far, or export a solved plan as JSON. Solves wait in a queue, so you can start
several and keep working.

### Follow a delivery across Milan

Open **Datasets → Milan, two days**. If the travel times aren't cached,
Studio shows the download size and the road data source. If you're offline,
**Open network settings** takes you to the switch. Return to the dataset,
allow the download and start a solve.

<p align="center">
  <img src="assets/screens/milan.webp" alt="Routes through Milan with pickup and delivery stops and the search history above the map" width="960">
</p>

In **Inspect plan**, choose a day and zoom in on a route. Switch to
**Timeline** to see how the stops fit into each driver's shift. **Map**
takes you back to the same day's routes.

<p align="center">
  <img src="assets/screens/timeline.webp" alt="Milan delivery shifts with stops placed by time of day" width="960">
</p>

### Find a run or rule

Press Ctrl+P (⌘P on macOS) anywhere to search everything: models, datasets,
constraints, runs and commands. The search forgives missing letters, so "rst
btwn" finds "Rest between shifts".

Choose a profile, time limits and priority for the next solve beside the dataset.
Use Profiles to change the default for one model.

Settings (Ctrl+,) covers the interface font and
density, every keyboard shortcut, whether Studio may download road maps,
where your data sits and how
much room it takes. Each setting shows whether you changed it and resets on
its own.

<p align="center">
  <img src="assets/screens/palette.webp" alt="The command palette searching for 'rest shift', listing matching constraints from employee scheduling with the matched letters highlighted" width="800">
</p>

## Check a fast optimizer against your own model

Fast optimizers get their speed by specializing. Somebody reformulates a
constraint, tunes a move, or folds an assumption into a data structure, and
the result can drift away from the model it was meant to solve. A benchmark
often misses it, because the drifted version can still hit the same optimum.

Studio's dispatch example shows how that happens. Open it and Studio inspects
it right away: two vans that each hold 100 crates, one already over capacity.

<p align="center">
  <img src="assets/screens/loads.webp" alt="Van 3 holds 101 crates. The extra crate sits above the load limit, with the corresponding LP row below." width="800">
</p>

The violation names both crates that cause it, since neither is more to blame
than the other. Click a crate and its row lights up in the LP source; click a
row in the source and the crate is selected back. The inspector keeps three
verdicts apart. One is whether the plan is feasible under your formulation,
solved by HiGHS. Another is whether it respects the business rules, recounted
by a separate judge that never sees either solver's answer. The last is whether
the fast implementation's own score agrees with both.

To fix it, choose a crate to move. Studio previews the transfer before
anything changes: Van 2 goes from 98 to 99, Van 3 from 101 to 100, at six
extra minutes of delay.

<p align="center">
  <img src="assets/screens/preview.webp" alt="Transfer preview: moving C-101 to Van 2 takes the loads to 99 and 100 for six extra minutes, with Discard and Apply as child" width="800">
</p>

Discard leaves the plan exactly as it was. Apply makes a new child plan that
remembers its parent, the reason for the change and the full validation report.
Save regression keeps the counterexample in the project, so the same mistake
gets caught again later.

The example is small enough to check by hand. Van 2 starts with 98 crates and
Van 3 with 99. Moving C-100 costs 9 minutes and C-101 costs 6. A faulty build
of the optimizer finds the same 6 minute optimum as the trusted LP, so a
benchmark passes it. Studio tries all four assignments instead:

| C-100 | C-101 | Your model | Faulty build |
|---|---|---|---|
| Van 2 | Van 2 | 15 min | 15 min |
| Van 2 | Van 3 | 9 min | 9 min |
| Van 3 | Van 2 | 6 min | 6 min |
| Van 3 | Van 3 | Infeasible | 0 min |

The faulty build scores the last row at 0 minutes, which puts 101 crates in a
van that holds 100. Studio runs this check on every build of the optimizer and
flags that row.

## Bring your own scheduling or routing model

Choose **Models → Register a project** and point Studio at the folder that
contains `solverforge.app.toml` and `Cargo.toml`. Registration builds Rust code
on your machine, so use a project you trust. You need Cargo and a working Rust
toolchain. The first build downloads dependencies unless you already have them.

The [crew assignment](crates/service/tests/fixtures/custom/crew-tasks) and
[route planning](crates/service/tests/fixtures/custom/route-visits) examples
show the project layout. Edit a rule in the source, then register the folder
again to rebuild. Your source stays in that folder.

To start from a description, connect the tools below, then choose **Models →
New model**. Name the project and describe the decisions and rules. **Create
and review** opens an editable draft in the new project's chat. Send it when
you’re ready. For example:

> I have twelve stewards and ten gates. Give each gate one steward and keep
> two people free. Check which SolverForge CLI the host accepts, generate the
> project in this folder, register it, then show me the first feasible plan.

Studio hosts SolverForge 0.32.2. SolverForge CLI 4.3.0 generates a compatible
`0.32.1` Cargo requirement. An exact `=0.32.1` pin excludes the host release.

## Work with an agent

Projects lists the folders you’ve added. Open as many as you like; each keeps
its formulation, revision history and conversations while you work in another.
Switch projects at the top of the sidebar. The three most recent Studio chats
stay within reach. Open **Sessions** (`Ctrl+J`) to search all your Studio
conversations, pin a favorite or filter by project. Other [Hermes](https://hermes-agent.nousresearch.com)
conversations stay out of the list.

Choose **HUD** to keep chatting while you work. Drag the title to move the chat
or the bottom-right corner to resize it. **Minimize** leaves a status pill you
can click to restore the chat. **Full chat** expands the same conversation.

**New session** uses the filtered project. With **All projects** or **No project**
selected, it starts a conversation without a project. Turn on automatic resume in
**Settings → Connections** for each project where you want it. When Hermes asks
for approval or asks you a question, answer in the conversation. Type `/` to run
one of your Hermes skills or read-only commands such as `/help`. **Stop** ends
the running turn, and **Rename** changes the conversation's title in Hermes and
in the list. Closing a conversation leaves the
project and its runs intact.

The sidebar works with or without a project open. **Datasets** and **Profiles**
list records from all models. Search for a model name to narrow the list.
Click the same sidebar icon again to return from a detail view. **Runs**
includes jobs started in chat. **Experiments** groups runs so you can compare
settings. Under **Artifacts**, paste part of a SHA-256 digest and click
**Inspect**. Studio verifies the whole file before showing the first 32 KiB.

Under **Settings → Connections → SolverForge tools**, connect the open project
to your local Hermes profile. Every conversation in that profile can use the
full catalog. The project identifies the investigation and resolves relative
paths. Runs appear in Studio whether started in chat or from the workspace.

Hermes owns tool enablement and agent policy. The switch changes the connection
in Hermes; it does not cancel existing jobs. Manage remote connections on the
remote host. With command approvals off, Studio adds no separate agent prompts.
Every caller still needs a current revision for edits and a matching digest
to apply a checked preview.

Old registrations that passed a Studio grant stop working on upgrade. Remove
those entries in Hermes and reconnect the project explicitly.

Studio works fully without an agent. Solving, checking and history never need
one.

## Install

For a build from `master`, open the latest successful
[CI run](https://github.com/SolverForge/solverforge-studio/actions/workflows/ci.yml)
and download the artifact for your platform.

- Windows: `windows` holds an MSI installer and a portable ZIP. The MSI adds a
  Start menu entry and uninstalls cleanly, leaving your projects in place.
- macOS: `macOS` holds a DMG. The app is not notarized yet, so the first time
  you open it, right-click the app and choose Open.
- Linux: unpack the `linux` tarball and run `./install.sh` inside the extracted
  folder. Open **SolverForge Studio** from your applications menu. For a
  portable launch, run `bin/studio` instead. Both use your distribution's
  Qt 6.9 or newer.

To update on Linux, close Studio and run `./install.sh` from the new bundle.
To switch back, close Studio and run
`~/.local/opt/solverforge-studio/current/install.sh rollback`. This switches
the application binaries only. It leaves projects and the database in place.

On Linux, keep the `bin` and `share` folders together. The service uses the
host sources under `share` to build custom models. To check a download before
unpacking it, run `sha256sum -c *.tar.gz.sha256` in the download folder.

## Build from source

You need Rust, Qt 6.9, CMake and a C++ compiler.

```bash
git clone https://github.com/SolverForge/solverforge-studio.git
cd solverforge-studio
bash ci/highs.sh      # builds HiGHS 1.12.0 into target/highs
make check            # formatting, lints and tests
make package          # the app, ready to run, in dist/
```

`make msi WIN_STAGE=<dir>` builds the Windows installer from a deployed
Windows tree, and `bash packaging/macos.sh` builds the macOS app and DMG.

## How it fits together

<p align="center">
  <img src="assets/studio-architecture.svg" alt="Studio architecture: the Qt Quick desktop and gateway client above the project service, which owns the SQLite history and artifact store and spawns the studio-dispatch worker; the worker drives pinned HiGHS and the generated SolverForge model while the independent judge recounts the business rules without access to either solver" width="800">
</p>

A small per-user service owns every project. It keeps an immutable history of
revisions over content-addressed files, and the desktop and the agent both go
through it. Checking runs in a separate worker process with a time limit: it
gets the exact stored formulation and answers with a report. The judge lives
next to the worker and never reads solver output.

- `apps/studio`: the desktop app, Qt Quick over a CXX-Qt bridge.
- `crates/service`: the project service, with SQLite history, stored
  artifacts, replayable events and per-user IPC (a Unix socket, or a named pipe
  limited to the current user on Windows).
- `crates/validation`: the judge, the mapping from business IDs to LP
  variables and rows, and the `studio-dispatch` worker.
- `workers/highs`: a safe Rust wrapper over HiGHS 1.12.0.
- `workers/solverforge/dispatch`: the dispatch model, generated with the
  SolverForge CLI. SolverForge does all construction and search.
- `workers/workbench`: the engine behind the four ready models.
- `crates/agent`: the Hermes client, with sessions, approvals and recovery.

Contributors and coding agents start with [AGENTS.md](AGENTS.md) for the
engineering rules and [WIREFRAME.md](WIREFRAME.md) for the public API of each
crate. [`docs/studio/PLAN.md`](docs/studio/PLAN.md) describes the whole product.

## Status

You can edit datasets, save profiles, compare runs and export a solved plan as
JSON. A standalone optimizer that runs outside Studio is still on the
[implementation plan](docs/studio/PLAN.md). For worked examples, see the
[packing check](docs/studio/case/packing.md) and [model export notes](docs/studio/case/export.md).

The four ready models come from
[hermes-solverforge-workbench](https://github.com/blackopsrepl/hermes-solverforge-workbench).

## License

Apache-2.0; see [LICENSE](LICENSE). Copyright 2026 Vittorio Distefano. The
license covers every revision of this repository, including the commits made
before the LICENSE file was added.

Redistributions keep the attribution in [NOTICE](NOTICE). The SolverForge and
SolverForge Studio names and logo are trademarks and are not licensed: a fork
or derived product ships under its own name.
