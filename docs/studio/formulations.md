# Check a heuristic against an existing formulation

[Studio](../../README.md) can test a specific assignment even when solving the
whole problem takes too long. For a worked example with your own solver's
output, follow [Check an exported model](case/export.md).

Open a formulation that has a mapping and choose **Check a plan…**, then the
model and dataset. The page shows the file's version, how many of its variables
the mapping covers and what stays unknown. If a solve is no longer
in the recent list, enter its run ID and choose **Find solve**. Studio verifies
the saved plan digest, executable and input facts before checking the decisions.

Standalone runs use model scoring. To judge a matrix against the linked
formulation, review its file, owner and mapping in **Experiments** and select
**Use these formulation checks**. Terminal clients pass `accept_checks: true`
and the matching `experiment_plan` preview token to `experiment_create`.

The terminal commands `check_formulation_source` and `check_formulation_current`
read the captured file and its last review. Use `check_formulation_review` with
the project revision, filename, mode and a unique request ID. For a verified
candidate, `check_formulation_save` takes the returned review and artifact:
`link_only: true` preserves the starting plan; `false` saves a corrected copy.

Choose **Formulations → Open file…** and select an LP or MPS. Studio records
its directory snapshot with companion files. Use **Refresh** after changes. Put `model.lp.sol` beside `model.lp` to [check a
saved assignment](case/export.md#check-a-saved-solution). Set **Seconds** for
an original or warm-start solve: blank uses one second, `0.250` gives 250 ms,
`60` gives one minute and `3600` is the maximum. A limit is a budget, not proof
of optimality. Check the bound and termination status.
Open **Check** to choose a source directory when none is active. For a mapped
assignment, select the model and dataset explicitly. To check a solver result,
select the solve too. A saved check identifies its own target.

After a feasible check, of a finished solve or of edited decisions, **Link
check to** the dataset attaches the reviewed source and mapping to that exact
input revision. **Save checked edits as new dataset** instead creates a child with the corrected
assignment. A new review adds a choice without replacing earlier links.
If a dataset has several reviews, select one under **Budget** for that input.
Studio pins the selection for every repeat and the held-out stage. In the CLI,
pass `checks` to both planning and creation: map each dataset ID to the chosen
`inputs[].checks[].association.artifact` from the plan.
Review the named checks before queueing an experiment. A changed fact or
executable requires another check, even if the decision IDs still match.

**Runs** also lists formulation results. Select a row to see the file's version,
the dataset a check was about, and its mode, status, objective, bound and
business-rule verdict. The Problem column names the formulation's Problem. **Open stored version** reads
the saved source; **Verified report** opens the report artifact. A later review
of the same file does not replace these entries. An inspection alone is not a run.

## How SolverForge and HiGHS work together

Suppose your dispatch model minimizes delay. You want to try a faster way
to plan tomorrow's deliveries. If it comes back with a shorter delay, how
do you tell whether it found a better plan or missed a constraint?

**SolverForge runs the search you're developing.** Its model describes
crates, vans and the rules for loading them. SolverForge constructs a plan,
then tries moves such as transferring a crate or swapping two deliveries.
After each move it updates the affected parts of the score. That lets it
explore alternatives without recounting every load on every van. You can
change which moves it tries and compare the plans it finds in the same
amount of time. This is also how the built-in models run. They don't need
an LP file.

**HiGHS solves the mathematics you supplied.** It's a numerical solver for
linear, mixed-integer linear and convex quadratic optimization. Open an LP
or MPS file in **Formulation** and choose **Solve original** to establish
what your existing model can achieve. Even if time runs out before HiGHS
proves the minimum, it may establish a lower bound. If a valid plan costs
nine minutes and the bound is six, you could save at most three minutes.
You still don't know whether a six-minute plan exists.

The link between the two models is **the assignment itself**. A mapping
identifies which variables in your file mean "C-101 rides on Van 3." What
you hold fixed determines the question HiGHS answers:

- **Check the plan.** Fix every mapped decision to the value SolverForge
  chose. HiGHS can fill in auxiliary values such as arrival times, but it
  can't change vans to make the plan feasible. Studio reports unmapped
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
costs 99. In the dispatch example below, it's the original equations that
catch a mistake in the SolverForge model.

### Why the zero-delay plan fails

Van 3 already holds 99 crates and has room for one more. In the
[dispatch example](../../samples/van-loading/load.lp), a deliberately faulty
SolverForge model allows one extra crate. It puts both C-100 and C-101 on
Van 3 and reports zero delay. Scoring the plan again repeats the mistake.

The [mapping](../../samples/van-loading/load.lp.mapping.json) translates those choices
to `a3 = 1` and `b3 = 1`. The original capacity row says `a3 + b3 <= 1`.
HiGHS rejects the assignment. A separate check counts the physical load
directly from the manifest: 99 crates plus two makes 101, over the limit of
100. That count uses neither solver's score nor the LP equation.

<p align="center">
  <img src="../../assets/screens/loads.webp" alt="Van 3 holds 101 crates. The extra crate sits above the load limit in Check." width="800">
</p>

In **Check**, select the overload to identify both contributors. Under
**Formulation and source**, compare each assignment equation with the exact
line from the project snapshot. **Select item** returns to that contributor
in the diagram. **Back** restores the whole violation and the previous view.
Select the violated LP row to see its inequality. A business rule such as
overlapping boxes need not have an equivalent inequality in the original file.

## Repair the plan and keep the counterexample

![The original formulation assigns C-100 to Van 3 and C-101 to Van 2](../../assets/screens/formulation.webp)

The original optimum tells you which assignment to use today. Keep the
rejected assignment too: it distinguishes a corrected scoring rule from a
solver that happened to pick a feasible plan. [Replay the counterexample](case/export.md#a-benchmark-that-misses-an-overload).

Use **Assignments and restricted repairs** to compare moving C-100 for nine minutes with moving
C-101 for six. To ask an agent about the overload, include both crates and the
capacity row in the [conversation](projects.md#manage-conversations).
Neither crate alone caused the overload.

Keep C-100 on Van 3 and preview moving C-101 to Van 2. Van 2 goes from 98
to 99 crates and Van 3 from 101 to 100. The move costs six minutes. With
C-100 fixed, HiGHS also proves a lower bound of six minutes: no feasible
move under that restriction costs less.

<p align="center">
  <img src="../../assets/screens/preview.webp" alt="Transfer preview: moving C-101 to Van 2 takes the loads to 99 and 100 for six extra minutes, with Discard and Apply as child" width="800">
</p>

**Discard** leaves the plan as it was. **Apply** creates a plan that
remembers its parent, the reason for the change and the full validation report.
Use **Show original** to inspect the original without changing the active plan.
**Save regression** keeps the counterexample in the project, so the same mistake
gets caught again later.

Testing only the six-minute plan would miss the bug. Both models accept it.
Try all four assignments and the disagreement shows up in the last row:

| C-100 | C-101 | Original LP | Relaxed capacity |
|---|---|---|---|
| Van 2 | Van 2 | 15 min | 15 min |
| Van 2 | Van 3 | 9 min | 9 min |
| Van 3 | Van 2 | 6 min | 6 min |
| Van 3 | Van 3 | Infeasible | 0 min |

Run `make case` to reproduce the [four results](../../samples/van-loading/observed.txt).

## What a check establishes

### Keep and inspect the original

Studio starts from a folder, a formulation, a known solution, a hand-written heuristic, a paper or a Studio dataset. It keeps original bytes and records where they came from. It shows the formulation, variable domains, coefficient ranges, bounds, objective and assumptions, and separates equations read from a file from equations an agent inferred.

The mapping links each business ID to source variables, the optimizer's decision and the judge's rule, with source locations. Unmapped decisions, auxiliary variables, rounding and missing units are shown. A name match is not a mapping. A project without a mapping can still be inspected and solved; Studio shows exactly what cannot be checked.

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

### The extra crate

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
