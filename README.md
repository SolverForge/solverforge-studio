# SolverForge Studio

<div align="center">

<img src="assets/studio-hero.png" alt="Cordelia optimizing at her desk, helped by the Studio mascots" width="720">

[![CI](https://github.com/SolverForge/solverforge-studio/actions/workflows/ci.yml/badge.svg)](https://github.com/SolverForge/solverforge-studio/actions/workflows/ci.yml)

</div>

SolverForge Studio is a desktop app for planning problems: who works which
shift, which van takes which stop, which machine runs which job and when. Open
a model, solve it, see what the plan costs and why, then try another setting
and put the two runs side by side. It runs on Linux, Windows and macOS, and
everything stays on your machine.

If you already have an optimization model you trust, such as an LP file from a
paper or from your own team, Studio can also hold a faster implementation to
it. Every decision the fast engine makes gets rechecked against your model and
against the plain business rules.

<p align="center">
  <img src="assets/screens/models.webp" alt="The Models view listing pick-up and delivery routing, field service routing, task scheduling and employee scheduling, with constraint counts by level" width="800">
</p>

## Solve a scheduling or routing problem

Studio comes with four ready models: employee scheduling, task scheduling,
field service routing, and pick-up and delivery routing. Each one carries demo
datasets, so you can pick a model, choose a dataset and press Solve.

While it runs you watch the score improve. When it finishes you get the final
score, whether the plan is feasible, how long it took, and a list of what the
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
  <img src="assets/screens/loads.webp" alt="Load analysis: Van 3 over capacity at 101 of 100, with crates C-100 and C-101 flagged, the LP source on the left and the Van 3 capacity row in the inspector" width="800">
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

Models, Datasets, Runs, Experiments and Artifacts are always available, newest
first, whichever projects are open.

To let local Hermes work with Studio, choose what to share under **Settings →
Connections → Agent access**. Confirm the grant, then confirm registration
separately. Registration makes the tools available to every conversation in
that local Hermes profile.

- **One dataset** shares that dataset, its plans and its run history. The
  agent can evaluate it, queue solves of up to 60 seconds, inspect and explain
  results, label runs and cancel jobs. It gets no file access.
- **Workbench catalog** shares every model, dataset, profile and run: the same
  operations the Workbench pages offer. The agent can only read or write files
  inside the project folder. Before Studio builds a project, removes a model or
  deletes a dataset or profile, it asks you under **Waiting for you**. The
  status bar shows how many requests are waiting.

The Runs view updates while the agent works.

**Revoke access** blocks the next tool request, including retries. It does not
stop jobs you already started or remove the server entry from Hermes. A revoked
entry advertises no tools. The grant limits Studio tools, not unrelated shell
or filesystem permissions the backend already has.

Studio works fully without an agent. Solving, checking and history never need
one.

## Install

There is no tagged release yet. Every build on the `master` branch produces
installers for all three platforms: open the latest green
[CI run](https://github.com/SolverForge/solverforge-studio/actions/workflows/ci.yml)
and download the one you need from its Artifacts.

- Windows: `windows` holds an MSI installer and a portable ZIP. The MSI adds a
  Start menu entry and uninstalls cleanly, leaving your projects in place.
- macOS: `macOS` holds a DMG. The app is not notarized yet, so the first time
  you open it, right-click the app and choose Open.
- Linux: `linux` holds a tarball. Unpack it and run `bin/studio`. It uses the
  Qt 6.9 (or newer) that your distribution provides.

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

Studio is under active development. The dispatch check, the four ready models
with solving, explaining and comparing, and the agent connection work today.
Editing datasets and settings profiles, experiments across many runs, and
exporting an optimizer as a standalone program are next.

The four ready models come from
[hermes-solverforge-workbench](https://github.com/blackopsrepl/hermes-solverforge-workbench).

## License

Apache-2.0; see [LICENSE](LICENSE). Copyright 2026 Vittorio Distefano. The
license covers every revision of this repository, including the commits made
before the LICENSE file was added.

Redistributions keep the attribution in [NOTICE](NOTICE). The SolverForge and
SolverForge Studio names and logo are trademarks and are not licensed: a fork
or derived product ships under its own name.
