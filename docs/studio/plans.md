# Inspect a schedule or a route

Start with a dataset that ships with [Studio](../../README.md). You can inspect a
plan as it changes, compare it with a previous version and see which decisions
cost the most. To use your own model, see [Projects](projects.md).

<p align="center">
  <img src="../../assets/screens/models.webp" alt="Models lists the four ready models with constraint counts by level and the latest solve. The selected model's rules are below." width="800">
</p>

**Trends** charts one indicator over a model's finished solves and lists them
below with their input revision, profile version and build. Selecting a point
selects its row. Coral points are infeasible. Points are joined only when every
solve had the same input, build and scoring. Press Enter to open the run.

**Datasets** lists every input with its contents, source, Problem and number
of runs. The selected one is drawn below the table; press Enter to open it. A
held-out dataset is drawn only after you open it.

**New dataset** also works without choosing a model. Studio reads the file with
every installed model and names those that accept it. If several do, choose one.
If none does, each model's reason is shown and nothing is saved.

In an open dataset, use the scrollbar above wide tables or focus a row and
press Left or Right to scroll the columns. Press Enter to open the row.

In **Datasets → History and uses**, **Imported file** opens the bytes Studio
read, including the original formatting. **Source** opens the working JSON for
that revision. Inline JSON has no filename. Older imports without retained
bytes show only the working copy. A file change after preview requires a new
check, even when it only changes whitespace.

## Solve a scheduling or routing problem

Studio comes with four ready models: employee scheduling, task scheduling,
field service routing, and pick-up and delivery routing. Select one in
**Models** to read its rules below the table. **Profiles** compares limits,
weights and use, and shows everything the selected profile sets. Open the model. No input is selected. Choose a dataset under **Inputs**, or
use **New dataset**. The dataset shows its origin and input revision. Change
inputs by selecting another row. **Clear input** returns to the definition.

**New run** adds a row to **Runs** with what you have open. Choose its input,
optimizer build, profile, time limit and Problem in the row. Beside the plan,
set the no-improvement limit, queue priority and freeze time, or choose
**Evaluate only**. These apply to this run alone; the shared profile does not
change. An amber edge marks what differs from the run you repeated. A coral edge
marks what keeps the run from starting. Press **Solve** or Ctrl+Enter.

If the plan needs roads that are not on this computer, Studio shows their source
and size before you solve. Selecting a row never downloads anything.

Open a finished run to see its search history and plan together. The panel beside
them starts with what produced the run: input revision, optimizer build, profile
version and one-run settings. The costs follow, worst broken rule first. Select a
cost to list its matches, then a match to find it on the plan.

**Details** holds the full identifiers and the search statistics: how often each
move selector tried a change, how often the solver accepted it, which changes it
could not use, and the time spent in each phase. A number the run did not record
is left out.

## Replay a roster

In **Datasets**, select **A month of shifts** and choose **New run**. Set a time
limit and press **Solve**, then open the run.
Choose **Inspect plan** while the solver runs. Collapse the right inspector to
make room for more days, or drag its divider to resize it.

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
  <img src="../../assets/screens/roster.webp" alt="A roster held at 12.720 seconds. Search continued past the white marker. Two support shifts remain open on Monday." width="960">
</p>

Choose **Find a flagged shift** to jump to a rule violation on the roster.
**Run settings** shows the settings SolverForge used, including overrides
for this run, even if you've since edited the profile.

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
  <img src="../../assets/screens/run.webp" alt="An opened run: its score history and roster, with the input, optimizer, profile and limit it used and the cost of each rule beside them" width="800">
</p>

## Run it again on other data

**Runs** lists every run, with the selected one's search history, plan and
constraint costs below. Press `Ctrl+D` to repeat the selected run. A new row
appears with the same input, optimizer build, profile version, limit and
Problem, and every cell can change:

1. Click **Input**, or press Enter, and type part of a dataset's name. Each
   shows its origin and contents. Data the optimizer cannot read is dimmed.
   **New dataset…** adds a file and returns to this run with it.
2. Press Enter to choose it. An amber edge marks what differs from the original.
3. Press `Ctrl+Enter` to start.

<p align="center">
  <img src="../../assets/screens/repeat.webp" alt="Monday's run repeated at the top of Runs. Only the input changed, to Tuesday's roster, and has an amber edge." width="960">
</p>

The original run stays as it was. An unfinished row waits for you, also after a
restart; press Delete to discard it. If the build that made the old run is gone,
its cell is marked and Studio asks you to choose another. **New run** also starts
from an open model, dataset or profile. Right-click a run to rename it, mark it
for comparison, open its dataset or export its plan.

## Compare two runs

Use **Evaluate** to score a schedule somebody made by hand without changing
any assignments. In **Runs**, mark two or more with Space and press **Compare**
to see them in one table. It lists only what differs: the settings first, then
the costs that changed most, then the indicators. Mint is better than the first
run, coral is worse. Tick **Equal values** to see the rest, or mark another run
beside the table to add it.

When the runs used different inputs, builds or scoring, or that was not
recorded, Studio says they are not comparable and shows no differences.

<p align="center">
  <img src="../../assets/screens/compare.webp" alt="Two runs of Monday's roster compared: only the profile differs, and the costs that changed most are listed first" width="800">
</p>

You can rename a run, cancel one mid-solve and keep the best plan found so
far, or export a solved plan as JSON. Solves wait in a queue, so you can start
several and keep working.

## Compare optimizer versions

An experiment protects its selected datasets, even before a held-out run.
Delete shows which records depend on the input. If an older library has lost
runs, open the experiment for the affected inputs and surviving observations.
Studio withholds the ranking, final stage and new findings.

1. In **Datasets**, select **Hold out for final runs** on any dataset you
   want to save for later. You can still open it and see how often it ran.
2. In **Experiments**, choose **New experiment**, then **Add input** and
   **Add version** in either order. Each version pairs a build with a profile.
   Inputs that don't fit your first choice stay listed but can't be chosen. Put
   the baseline first. To start from past runs, mark them in **Runs** and choose
   **Experiment with 2 runs**. Their inputs, versions and longest time limit are
   filled in. An experiment uses each profile as it is today, and the grid says
   if it has changed since the run. Under **Scoring profile**,
   choose the common profile for checking plans against the original model.
   If the dataset has a linked formulation and mapping, the judge checks it.
3. Set repeats and seconds per solve. Check the run count and estimated cost
   against the wall deadline, total CPU seconds, memory per run and disk limit.
   Each octagon represents one repeat. The violet columns wait for the final run.
4. Start the comparison. Studio detects CPUs available to the process, including
   affinity restrictions. Automatic scheduling uses that capacity. An explicit
   slot limit can reduce it. A run reserving several cores leaves fewer for
   other runs. With one available CPU, single-core runs proceed one at a time.
   **Stop** keeps results already recorded. Studio refuses to
   launch unbounded runs if the operating system cannot enforce the limits.
5. Select a repeat's octagon to see how every version searched that input, one
   strip each over the same seconds. Each strip keeps its own scale, because a
   search is scored by its own profile. Click a strip to open the plan saved
   there. **Details** shows the budget, averages, phase times and moves. Compare
   the same repeat on the same dataset against the baseline. Repeat numbers
   do not imply matching random seeds. Failed attempts count toward the total.
6. Choose **Run held-out datasets** when you're ready. The results stay
   separate from the working ranking. Open **What did you learn?** to review
   exceptions, budget spent and reproduction commands. Save a finding with
   its conditions or choose **Export Markdown** to share the report.

![Two profiles tried on Monday's and Tuesday's rosters. Each cell shows the plan's score, and the strips below show how both versions searched Monday's.](../../assets/screens/measurements.webp)

Read the status before comparing scores. Stopping a run can leave an incomplete
plan. If the service dies, a failed run can still have a saved score. Neither
status means the run completed normally. The CPU budget charged after an
interruption can include the full reservation, even when the process used less.

Choose **Observed frontier only** to keep feasible runs where no other
measured run on that dataset was faster with an equal or better score, or
scored better in the same time. This describes the runs you tried. It
doesn't establish the best possible result.

### How to read the comparison

- **Budget.** One budget per experiment: wall deadline, total CPU, memory per run and disk. The matrix and its cost are shown before starting. Runs reserve separate CPU slots, and each run's resources are reserved before launch and charged once. When the budget is spent, no run starts and partial results are kept. Linux uses cgroups through `systemd-run` and Windows uses Job Objects. Both pin runs to distinct cores. On macOS, the scheduler chooses the cores. Studio sets the worker thread count and CPU time limit, samples resident memory every 5 ms and stops the worker if it exceeds memory or wall time. Brief memory spikes between samples can escape detection. When enforcement is unavailable, the run is refused.
- **Checking.** Every plan is checked. With a formulation and mapping, the judge decides. Without one, the parent model re-scores the plan, labelled "scored by the original model".
- **Comparison rules.** Feasibility and unassigned work come first, then objective at matched budgets, then time to the same target. Per-dataset paired differences, sample counts and spread are shown; raw objectives are never averaged across unrelated scales. Failed attempts stay in the denominator. A best-known cost is not proof of optimality.
- **Search measurements** for every run: time to first feasible, feasibility over time, improvements per second, moves per second, rejections by move type, and time per phase. Missing values show "not measured", never zero.
- **Held-out datasets.** A dataset can be marked held out. It is left out of ordinary experiments and runs only in an explicit final run, which records when and how often it ran. Nothing is hidden from the user; the mark records intent and use.
- **Report.** "What did you learn?" opens a report with the change, matched results, exceptions, failed attempts, the diff, budget spent and commands to reproduce. A finding is saved only with its conditions and evidence.

## Follow a delivery across Milan

Open **Datasets → Milan, two days**. The demo's roads come ready-made: Studio
downloads SolverForge's copy of the Milan network once (15.4 MiB, checked against
a pinned SHA-256) instead of asking the public Overpass service. Any other area
is fetched from Overpass and kept in the cache `solverforge-maps` keeps on disk,
and any cached area that covers the route will do, so you download a city once.
Cars and bicycles each get their own network. Measuring travel keeps a separate
plan for that input revision. Viewing a map does not edit the source. Dataset
export includes measured travel when available; the run keeps the exact plan
it evaluated, including parameter overrides. **History and uses** distinguishes
the editable rows from measured travel. Editing a route saves the new rows
separately from the matrix calculated for them.

With downloads off and nothing cached for the area, Studio says
`roads_unavailable` and leaves the network alone. **Open network settings**
lets you allow the one download; then go back to the dataset and solve.
### Keep an area offline

Open **Maps** from a route or **Settings → Network**, or go to **Settings → Data**.
The map inventory counts each file once even if several datasets share it. Use
**Rescan** after changing files outside Studio. **Show map** draws the stored roads
without requesting public tiles.

1. Find Milan and choose **Download** before travelling. With downloads enabled,
   Studio can also fetch missing roads when measuring a route. The transfer figure
   is compressed; the installed figure is the space used after unpacking.
2. Choose **Check offline**. This measures the dataset with the local networks,
   even if the plan already has travel times. Saved times can let you solve
   without the roads needed to draw the route. A filename alone cannot prove
   the roads are usable. Choose **Repair** after a failed check, or **Refresh roads**
   to replace an older copy. Cancelling discards the staged download.
3. Choose **Keep offline** on each network and travel mode you need. Remove
   Turin separately or clear only the street tiles. Check the affected datasets
   and bytes before confirming. Saved plans and travel matrices stay in place.
4. A storage limit is a cleanup target. Review the oldest unpinned files first;
   Studio never deletes them automatically. Kept files and unrelated leftovers
   can keep the total above the target. Set zero for no target.

**Load visible tiles** requests only the background images in view. An online
request can refresh a tile after seven days. It does not expire stored roads.

![One technician's day around Turin on cached roads, with numbered visits](../../assets/screens/turin.webp)

<p align="center">
  <img src="../../assets/screens/milan.webp" alt="Routes through Milan with pickup and delivery stops and the search history above the map" width="960">
</p>

In **Inspect plan**, choose a day and zoom in on a route. Switch to
**Timeline** to see how the stops fit into each driver's shift. **Map**
takes you back to the same day's routes.

Use the map menu or press **M** with the map focused to change the view.
**Original** shows streets, **Schematic** hides the background, **Mono**
highlights routes in green, and **Synthwave** adds a perspective grid. The
grid is decorative; read the scale below the map for distance. Studio remembers
the style for the shared catalog. Switching styles keeps the same plan and selection.

If a leg has no road path, the line stops. Select the warning to locate the
leg. An unreachable leg has no path between its road points. A leg with
unavailable geometry lacks enough road data to draw it.

<p align="center">
  <img src="../../assets/screens/timeline.webp" alt="Milan delivery shifts with stops placed by time of day" width="960">
</p>

## Find a run or rule

Press Ctrl+P anywhere to search everything: models, datasets,
constraints, runs and commands. The search forgives missing letters, so "rst
btwn" finds "Rest between shifts".

Search for **engine status** to see the running version, executable, stock models and queue.

Studio ships with its own model engine. Updating Studio updates the engine.

Choose a profile, time limits and priority for the next solve beside the dataset.
Use Profiles to change the default for one model. A
[Problem](projects.md) can prefer its own profile without changing that default.

Settings (Ctrl+,) covers the interface font and
density, every keyboard shortcut, whether Studio may download road maps,
where your data sits and how much room it takes. Each setting shows whether you changed it and resets on
its own.

<p align="center">
  <img src="../../assets/screens/palette.webp" alt="The command palette searching for 'rest shift', listing matching constraints from employee scheduling with the matched letters highlighted" width="800">
</p>

## Check a mapped plan

Open a folder with an LP or MPS and its matching `.mapping.json` file.
If several formulations have mappings, choose the file in **Check**. Each file keeps its own plan, selection, previews and saved regression. Pin any assignments that must stay fixed. Select a violation to see the items involved. Choose an item
and a different mapped resource, then **Preview move**. The original stays
visible until you **Apply** the checked child or **Discard** the preview.
Use **Save regression** to retain a failing case.

The service operations `check.inspect`, `check.focus`, `check.preview`,
`check.apply`, `check.discard` and `check.capture` correspond to the agent tools
`check_inspect`, `check_focus`, `check_preview`, `check_apply`, `check_discard`
and `check_capture` under the `solverforge_studio_` prefix. Specify `file` on every call when working with a non-default formulation. Supply the revision,
parent digest, item ID, destination ID, pinned item IDs and a request ID for a
preview. Apply or discard using its preview ID and digest, the same revision and
a new request ID. Reuse an ID only to retry the same request.
