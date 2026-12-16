# SolverForge Studio

<div align="center">

<img src="assets/studio-hero.png" alt="Cordelia optimizing at her desk, helped by the Studio mascots" width="720">

[![CI](https://github.com/SolverForge/solverforge-studio/actions/workflows/ci.yml/badge.svg)](https://github.com/SolverForge/solverforge-studio/actions/workflows/ci.yml)

</div>

A shift opens up tomorrow morning. Who can cover it without breaking a rest
rule, and what else would have to move? SolverForge Studio lets you try the
change against a copy of the roster, see who gains hours and keep the original
plan for comparison.

SolverForge Studio is a native desktop app for building and testing
optimizers. **SolverForge builds the plan and searches for improvements.**
You can start with a built-in model, change the rules or develop a search
strategy for your own problem. You can solve locally without an account.

If you’ve spent years getting a mathematical model right, keep it. Studio
uses [HiGHS](https://highs.dev/) to solve your original formulation and
check the decisions SolverForge makes against it. You can try a new search
strategy while keeping the same equations as a test of every plan it produces.
[See what happens when the two models disagree.](#how-solverforge-and-highs-work-together)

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
to keep the roster, its score and the time marker together while the curve
continues to grow. Click a saved point to revisit an earlier plan, then
**Follow latest** to catch up. If a saved plan is temporarily unavailable,
Studio keeps the previous drawing on screen. **Retry snapshot** asks for
the same instant again.
**Reached by** shows the first time SolverForge reported that score or better.
That can be earlier than the saved plan. Studio keeps score updates between
snapshots, so it can show when a run reached a target even if you can't open
a plan at that exact instant.

To see who changed shifts, select a saved point in **Inspect plan**, click
**Pin snapshot**, then move to another point and click **Compare snapshots**.
Filter the changes by shift, employee or change type. Click a row or use
the arrow keys and Enter to find the shift on the roster. Studio opens
the second snapshot unless the shift was removed. In that case it opens
the first snapshot and pins the second. **Back to replay** leaves the
original pin in place.

<p align="center">
  <img src="assets/screens/roster.webp" alt="A roster held at 8.622 seconds. Search continued past the white marker. Two early shifts are flagged and two support shifts remain open on Monday." width="960">
</p>

Choose **Find a flagged shift** to jump to a rule violation on the roster.
**Run settings** shows the settings SolverForge used, including overrides
for this run, even if you’ve since edited the profile.

Above the roster, each three-hour block shows the number of open shifts and
the number of people with overlapping shifts. Someone with three overlapping
shifts counts once in that block. Select a block to see half-hour marks.
Press Escape in the schedule to return to the full day.

Press Tab to reach the schedule. Up and Down move between occupied lanes.
Left and Right step through tasks. On an open shift, press Enter to rank
the people who could cover it.

When SolverForge finishes, the run shows the score, feasibility and elapsed
time. Click a constraint cost to see which shifts or visits contributed to it.
Type `Ada North` in the explain field to see the rules that affected her roster.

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

Search for **Workbench engine status** to see the running version, executable,
stock models and queue. In chat, type `/solverforge-workbench status`.
Replace `status` with `models` or `runs` to open that catalog. Studio handles
these commands locally, even when Hermes is offline.

Studio ships with the stock engine. If you need a separate copy, choose
**Install Workbench engine** or type `/solverforge-workbench install`.
Studio downloads the release from GitHub, checks its SHA-256 against the
reviewed value for your platform and uses the verified copy in your Studio
data folder. Repeat the command to repair a damaged copy. An explicit
`STUDIO_WORKBENCH_ENGINE` path takes precedence; unset it before installing.
From a terminal, `studio-service workbench status` returns JSON. The same
four commands work there. Put `--data-dir DIR` before `workbench` to select
a different Studio data folder.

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

## How SolverForge and HiGHS work together

Suppose your dispatch model minimizes delay. You want to try a faster way
to plan tomorrow’s deliveries. If it comes back with a shorter delay, how
do you tell whether it found a better plan or missed a constraint?

**SolverForge runs the search you’re developing.** Its model describes
crates, vans and the rules for loading them. SolverForge constructs a plan,
then tries moves such as transferring a crate or swapping two deliveries.
After each move it updates the affected parts of the score. That lets it
explore alternatives without recounting every load on every van. You can
change which moves it tries and compare the plans it finds in the same
amount of time. This is also how the built-in models run. They don’t need
an LP file.

**HiGHS solves the mathematics you supplied.** It’s a numerical solver for
linear, mixed-integer linear and convex quadratic optimization. Open an LP
or MPS file in **Formulation** and choose **Solve original** to establish
what your existing model can achieve. Even if time runs out before HiGHS
proves the minimum, it may establish a lower bound. If a valid plan costs
nine minutes and the bound is six, you could save at most three minutes.
You still don’t know whether a six-minute plan exists.

The link between the two models is **the assignment itself**. A mapping
identifies which variables in your file mean “C-101 rides on Van 3.” What
you hold fixed determines the question HiGHS answers:

- **Check the plan.** Fix every mapped decision to the value SolverForge
  chose. HiGHS can fill in auxiliary values such as arrival times, but it
  can’t change vans to make the plan feasible. Studio reports unmapped
  columns and disables this check if the mapping is incomplete.
- **Find a repair.** Fix only the commitments you must keep. HiGHS can now
  optimize the remaining decisions. If it proves the cheapest repair costs
  six minutes, that proof applies to the commitments you kept. It says
  nothing about what you could save by changing them.

Studio keeps the SolverForge score, the cost in your original units and
the independent business checks separate. That distinction matters in
both directions. In the GLPK `assign.mod` example with added skill requirements,
the mathematical optimum costs 76. It assigns two jobs to people who lack
the required skills. The SolverForge model catches that because it includes
qualifications, a rule the original equations omit. The corrected assignment
costs 99. In the dispatch example below, it’s the original equations that
catch a mistake in the SolverForge model.

### Why the zero-delay plan fails

Van 3 already holds 99 crates and has room for one more. In the
[dispatch example](docs/studio/case/load.lp), a deliberately faulty
SolverForge model allows one extra crate. It puts both C-100 and C-101 on
Van 3 and reports zero delay. Scoring the plan again repeats the mistake.

The [mapping](docs/studio/case/load.lp.mapping.json) translates those choices
to `a3 = 1` and `b3 = 1`. The original capacity row says `a3 + b3 <= 1`.
HiGHS rejects the assignment. A separate check counts the physical load
directly from the manifest: 99 crates plus two makes 101, over the limit of
100. That count uses neither solver’s score nor the LP equation.

<p align="center">
  <img src="assets/screens/loads.webp" alt="Van 3 holds 101 crates. The extra crate sits above the load limit, with the corresponding LP row below." width="800">
</p>

The inspector shows the count alongside the SolverForge score and the HiGHS
result. Select a crate to see its row in the LP, or select the row to find
the crate.

Choose **Discuss load** to open the project conversation. The load check
above the messages comes from the saved plan. Select **Van 3 · 101 > 100**
to see both contributing crates and the capacity equation alongside the chat.
Neither crate alone caused the overload. Unlock C-100 to compare moving it
for nine minutes with moving C-101 for six.

Keep C-100 on Van 3 and preview moving C-101 to Van 2. Van 2 goes from 98
to 99 crates and Van 3 from 101 to 100. The move costs six minutes. With
C-100 fixed, HiGHS also proves a lower bound of six minutes: no feasible
move under that restriction costs less.

<p align="center">
  <img src="assets/screens/preview.webp" alt="Transfer preview: moving C-101 to Van 2 takes the loads to 99 and 100 for six extra minutes, with Discard and Apply as child" width="800">
</p>

Discard leaves the plan exactly as it was. Apply makes a new child plan that
remembers its parent, the reason for the change and the full validation report.
Select either row in the conversation to inspect that plan. Viewing the
parent leaves the child active.
Save regression keeps the counterexample in the project, so the same mistake
gets caught again later.

Testing only the six-minute plan would miss the bug. Both models accept it.
Try all four assignments and the disagreement shows up in the last row:

| C-100 | C-101 | Your model | Faulty build |
|---|---|---|---|
| Van 2 | Van 2 | 15 min | 15 min |
| Van 2 | Van 3 | 9 min | 9 min |
| Van 3 | Van 2 | 6 min | 6 min |
| Van 3 | Van 3 | Infeasible | 0 min |

Run `make case` to reproduce the [four results](docs/studio/case/observed.txt).

## Bring your own scheduling or routing model

Choose **Models → Register a project** and point Studio at the folder that
contains `solverforge.app.toml` and `Cargo.toml`. Choose **Review project**,
check the resolved folder and warnings, then choose **Build and register**.
This runs project code on your machine, so use a project you trust.
You need Cargo and a working Rust
toolchain. The first build downloads dependencies unless you already have them.

The [crew assignment](crates/service/tests/fixtures/custom/crew-tasks) and
[route planning](crates/service/tests/fixtures/custom/route-visits) examples
show the project layout. Edit a rule in the source, then register the folder
again to rebuild. Your source stays in that folder. New runs use the new
build. Runs already queued keep the executable they started with, even if
you rebuild before they start solving.

To start from a description, connect the tools below, then choose **Models →
New model**. Name the project and describe the decisions and rules. **Create
and review** opens an editable draft in the new project's chat. Send it when
you’re ready. For example:

> I have twelve stewards and ten gates. Give each gate one steward and keep
> two people free. Check which SolverForge CLI the host accepts, generate the
> project in this folder, register it, then show me the first feasible plan.

Studio runs SolverForge 0.32.1, the scaffold target of SolverForge CLI 4.3.0.
The host accepts both the generated `0.32.1` requirement and an exact `=0.32.1`
pin. To use the same release outside Studio, run `cargo update -p solverforge
--precise 0.32.1` in your project and keep its `Cargo.lock`.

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
includes jobs started in chat.

In **Experiments**, choose datasets, profiles and a repeat count. Studio
evaluates each result under the same comparison profile. Click **Run 2**
to open the second repeat. The delta compares it with the second repeat of
the first profile on that dataset. Click the delta to open that baseline.
Repeats follow queue order. They do not imply matching random seeds.

Choose **Observed frontier only** to keep feasible runs where no other
measured run on that dataset was faster with an equal or better score, or
scored better in the same time. This describes the runs you tried. It
doesn't establish the best possible result.

Under **Artifacts**, paste part of a SHA-256 digest and click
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

Before an upgrade, back up the entire Studio data folder. On Linux the
default is `$XDG_DATA_HOME/solverforge-studio` or, if `XDG_DATA_HOME` is
unset, `~/.local/share/solverforge-studio`. Wait for jobs to finish and
stop the project service before copying it. The database refers to files
in that folder, so copying `service.db` alone loses the saved plans.

If the older build refuses the database version, reopen it with the newer
build. To inspect your backup with the older build, make a working copy and
start `bin/studio --data-dir /path/to/copy`. Keep the original folder intact.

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
make run              # builds and starts Studio
```

On builds with `make stage`, that command prints the path to the runnable
Linux app. To add Studio to your applications menu, run `install.sh` from
the same folder as `bin`.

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

## Give another engineer the optimizer

If your colleague only needs the plan, export it as JSON. To let them solve
another instance without Studio, open a completed run and choose **Export
optimizer**. You can export any of the four built-in models or a registered,
self-contained SolverForge CLI project that uses crates.io dependencies.
For a registered project, review the listed
Rust files, manifests, solver settings and licenses before including them.
Check for private data embedded in the code. Studio refuses symlinks in the
source tree, build scripts and local dependencies. If the code changed or
the run predates source tracking, register the project and run it again.

The default export includes the source and a Cargo lockfile. It leaves out
your dataset. To reproduce a particular run, select **Include private dataset,
saved plan and effective settings**. Check who can read the folder before
you share it. On Linux, run
`sh replay.sh` in the folder to check the saved score and feasibility, reject
malformed input and start a fresh solve. See `MODEL.md` for prerequisites.

For the built-in two-crate example, open **Load analysis → Export optimizer**
and choose a new folder. The CLI equivalent is `studio-service export-dispatch dispatch-kit`.
The folder contains the SolverForge source, locked dependencies and an
independent checker. Follow `MODEL.md` in that folder to build without Studio,
reproduce the six-minute plan and check why Van 3 rejects both crates together.
This command exports only the fixed example. It does not read your projects or chats.
To bring `fresh.json` back, choose **Load analysis → Import plan**. Select the
pin option only for a run made with `--pin-c101`. Studio checks the assignments
against the original LP, SolverForge and the independent crate count. It saves
the last verified import beside the active plan without replacing it.

For worked examples, see the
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
