# Check a heuristic against an existing formulation

[Studio](../../README.md) can test a specific assignment even when solving the
whole problem takes too long. For a worked example with your own solver's
output, follow [Check an exported model](case/export.md).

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
capacity row in the [project conversation](projects.md#manage-conversations).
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
