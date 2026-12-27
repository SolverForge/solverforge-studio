# Check an exported model in Studio

Choose the direction of the handoff:

- **Out of Studio:** [export an optimizer](#export-a-completed-optimizer-run) to solve new instances without the desktop.
- **Into Studio:** [check a saved solution](#check-a-saved-solution) against an LP or MPS, or [check a SolverForge run](#check-a-solverforge-run-with-auxiliary-variables) using a decision mapping.

Exporting writes files. Building compiles the source. Checking evaluates a
specific plan. None of these steps deploys a service.

## Export a completed optimizer run

Choose **Export… → Optimizer…** on a saved run. Review the selected files for a registered model. By default the folder contains source, the locked build, `README.md`, model and license information, `mapping.json`, the v1 request and event schemas, scripts and `SHA256SUMS`. The mapping relates table paths and constraint levels to the engine description. For a registered project it also points to the planning variables in `model/solverforge.app.toml`.

Include run data only when the recipient may see the instance and solution. This adds effective settings and saved results in `model.json`, the original solve request, an evaluation request and a malformed regression case. Run `sh replay.sh` in the folder to verify the build and reproduce the saved evaluation. A matching score is not a feasibility check. Run `sh check-plan.sh evaluate.json` separately: exit 0 means feasible, 2 means infeasible, and other failures leave the verdict unknown. Neither command deploys anything.

For a new instance, copy `solve.json` to `new.json` and change the input
without changing the model identifier. Run `sh solve.sh new.json` from the
export directory. Supply one solve request, not an evaluation request or a
stream of events. A completed solve and a checked plan are separate results.

## Run a solver you already use

`studio-check` exchanges files or pipes with a separate solver process. This example needs Bash, GNU date, jq and GLPK 5.0 on PATH. From this directory, with Studio's `bin` on PATH:

```bash
set -eo pipefail
work=$(mktemp -d)
jq -n '{seconds:1}' > "$work/settings.json"
studio-check ../../../samples/van-loading/load.lp solver-request "$work/settings.json" |
  bash glpk-solver.sh | tee "$work/events.jsonl" |
  studio-check ../../../samples/van-loading/load.lp solver-check "$work/settings.json" > "$work/report.json"
jq -e 'select(.outcome.status == "completed") | .candidates[.outcome.selected]' "$work/report.json"
```

The example returns six minutes. To replay, feed the saved events to `solver-check` on stdin with the same model and settings. The checker validates the mathematics. A business verdict still requires a separate judge.

For a different solver, replace the middle command. Read one JSON request with `source` (UTF-8 LP or MPS), `format`, `digest` (SHA-256), ordered `columns`, `sense` and `settings`. Return one newline-terminated JSON object per event. Echo `version` (`studio-solver/1`) and `request` (identity of those inputs), add nondecreasing integer `elapsed_ms` and a `data` object:

| `data.event` | Other fields in `data` |
|---|---|
| `progress` | `message` |
| `candidate` | `values` in request order including auxiliaries, `objective` |
| `complete` | `selected`: zero-based candidate number, null only without an incumbent |
| `failure` | `code`, `message` |

End with exactly one completion or failure. Keep diagnostics on stderr. A successful check means the stream was valid: inspect `outcome.status` for `completed`, `no_incumbent` or `failed`. A bad intermediate assignment rejects the entire stream. Limits: 16 MiB each for source and output, 4,096 events and 256 candidates. Solver-reported times are not independent budget measurements.

## A benchmark that misses an overload

![Regression replay in Check with the original overload visible above Van 3](../../../assets/screens/replay.webp)

On Linux, after building HiGHS, run `bash ci/scenario-a.sh` from the repository root. It runs two SolverForge builds against the same `load.lp` and independent checker. With C-101 fixed to Van 2 both builds take six extra minutes. Free that crate and the faulty build puts both crates on Van 3 to save all six minutes. The van already holds 99 crates. Its limit is 100.

The corrected build rejects that exact assignment and returns the six-minute plan. The directory printed at startup keeps the original and corrected plans, the checker’s report and the file hashes. Compare `seeded-free.json` with `corrected-free.json` to see the changed decision, or the two `*-replay.json` files to see how each build evaluates the same overload.

## Trace a crate back to its equation

Copy [load.lp](../../../samples/van-loading/load.lp) and [load.lp.mapping.json](../../../samples/van-loading/load.lp.mapping.json) into the same project folder. Open **Formulation**, select `load.lp` and choose **Solve original**. In the flow diagram, select C-101. The matrix selects column `b2` in row `dispatch101`. Choose **Source** in the Inspector to see line 5: `dispatch101: b2 + b3 = 1`. Select C-100 beside line 4 to return to its constraint.

The coefficient tells you how much one unit of the selected variable contributes to the row. Activity is the sum across the whole row for this assignment. Here it must equal one: the crate has to travel on exactly one van. A violation of zero means the row is satisfied. Use the arrow keys to inspect adjacent cells and the zoom controls to change how many columns fit on screen.

## Check a saved solution

Keep the model and its HiGHS solution together. For `converted.mps`, run `highs --solution_file converted.mps.sol converted.mps` before opening the folder. Studio captures the UTF-8 `.sol` file (up to 1 MiB) with the model. Studio refreshes after a chat turn. For external edits, choose **Refresh project files**.

Choose **Formulation → Assignment → Check .sol file**. A plain UTF-8 list with one `column_name value` per line also works. The objective and `# Rows` are optional. Studio matches each primal value by column name, including auxiliary variables. It rejects missing, duplicate or unknown columns and nonfinite values. It recalculates the constraints and objective without solving. A feasible assignment does not establish optimality or validate unmapped business rules.

Choose **Use result values** to edit a copy in the Inspector, then **Check assignment** to test your changes. For integer models, **Solve from values** starts from a feasible assignment and allows every variable to change. **Complete with … fixed** keeps the entered values fixed instead.

For a large model, choose **Variables** or **Constraints** in the Inspector. Type parts of a name separated by spaces and press Enter. For example, `m030 s1 coffee` finds the coffee assignments for member M030 in slot s1 across dates. **Next** and **Previous** move the selection in both the Inspector and the matrix. Press Escape in the search field to clear it.

## Check a SolverForge run with auxiliary variables

In the formulation, choose **Check a plan…** and select the dataset and its finished run. **Complete auxiliaries** fixes the decisions from that run and lets HiGHS choose only the auxiliary variables listed in the mapping. If any columns are unmapped, Studio names them and disables the check.

In `crew-finish.lp`, Ada wires and Ben handles plumbing. The two jobs start together and take one and six minutes. The earliest possible `finish` is six minutes for those assignments. That bound applies only to those decisions. The SolverForge score appears separately.

To check a recorded finish time, choose **Assignment → Use result values**, set `finish` to `9` in the Inspector, enter `6` as the claimed objective and choose **Check assignment**. Nine minutes satisfies both constraints. Studio flags the claim because this assignment costs nine, even though a six-minute completion exists.

## Correct a decision without changing a saved run

In the formulation, choose **Check a plan…**, then the matching dataset and **Evaluate displayed assignment**. If the checks disagree, choose **Save discrepancy** before editing. You can reopen it from **Regressions → Replay with SolverForge**.

Choose **Edit decisions** to copy the displayed choices into the Inspector. In the crew example, the LP allows Ben to do the wiring and Ada to do the plumbing. SolverForge reports two `skill_match` violations. Choose `ada` for `wire` and `ben` for `pipe`, then **Check edits**. Studio checks the new assignment against both models and keeps the finish time you supplied. The saved solve and the original discrepancy stay unchanged.

When both checks pass, choose **Save checked edits as new dataset**, then **Open corrected dataset**. The new dataset inherits the original settings and tags. Its lineage points to the original dataset. Choose **Evaluate** to score the saved assignments without moving them, or **Solve** to start a new search.

## Check an assignment from GLPK

Run the MathProg model in its usual environment. For example, with GLPK 5.0’s `examples/assign.mod`, run:

```sh
glpsol -m assign.mod --wfreemps assign.mps --wglp assign.mps.glp --write assign.mps.sol
```

Open the folder containing all three outputs. In **Formulation**, select `assign.mps` and choose **Assignment → Check .sol file**. The eight assignments cost 76 in total. **Solve original** separately computes the optimum for the exported MPS.

GLPK numbers the columns in its plain solution file. Studio reads the `.glp` file to match those numbers to names. Keep the two files from the same run together. Studio accepts basic LP and integer solutions, with each sidecar limited to 1 MiB. **Provenance** shows both hashes.

To inspect the MathProg source beside the matrix, list `assign.mod` and its SHA-256 in `assign.mps.export.json` under `inputs`. Studio captures declared `.mod` and `.dat` files with the same base name as the LP or MPS in that folder. Each must be a regular UTF-8 file up to 1 MiB. In **Provenance**, select the file and choose **Inspect input**. The Inspector shows the captured copy, even if the file on disk has since changed. Reopen the folder to capture changes and compare them with the declared hashes.

Check the objective direction before comparing results. GLPK can write a maximization problem to free MPS without `OBJSENSE`, which readers may interpret as minimization. If the directions disagree, Studio keeps the model open for inspection and blocks the solve. Correct the export in a copy and reopen the folder.

## When the cheapest assignment uses unqualified people

GLPK’s `assign.mod` minimizes assignment cost and assumes any agent can do any task. For this exercise, add a separate qualification requirement in SolverForge. Register the [crew-tasks model](../../../crates/service/tests/fixtures/custom/crew-tasks) and use **Import…** to load [qualifications.json](qualifications.json) for that model.

1. Copy [assign.mps.mapping.json](assign.mps.mapping.json) beside the GLPK export and reopen the folder. The mapping is tied to the exact GLPK 5.0 output above. If the digest differs, inspect the export and verify each row and column before updating the mapping.
2. Check the `.sol` file. Under **Check a plan…**, select the qualifications dataset, choose **Evaluate displayed assignment**, then **Save discrepancy**. The assignment costs 76 and satisfies the source equations. Tasks 1 and 2 require skills their assigned agents lack.
3. Choose **Edit decisions**. The link `assign.mps:18` opens the equation for task 1. Assign `agent5` to `task1` and `agent1` to `task2`. **Check edits** reports a cost of 99 and a score of `0hard/0soft`. Save the corrected dataset. **Regressions → Replay with SolverForge** still shows the original failure.
4. To see incomplete coverage, copy `assign.mps` to `partial.mps` and the mapping to `partial.mps.mapping.json`. Remove the `task8` decision from the copy. Reopen the folder and choose **Solve original** on `partial.mps`. The mathematical optimum is still 76. Studio lists the eight unmapped columns and disables the SolverForge assignment check.

The mapping sets `"continuous": true` on each decision because GLPK declares nonnegative continuous variables. Their sum must equal one. Studio only translates a row with exactly one 1 and all other entries 0. Try fixing `x[1,1]` to `0.5` and choosing **Complete with 1 fixed** on the full model. The resulting split is mathematically feasible, but Studio won’t round it into a staff assignment.

## Record how the model was generated

Run the exporter yourself in a project folder. For example, copy `load.lp` there and run `highs --write_model_file converted.mps load.lp`. Put `converted.mps.export.json` next to the result. Open the folder in Studio and select **Formulation → converted.mps → Provenance**.

This example records an actual Linux HiGHS export. Compute both hashes over the bytes you used (`sha256sum converted.mps load.lp`); output formatting and line endings can change the hashes.

```json
{
  "schema": "studio-export/1",
  "source_sha256": "a4329369b827fd23bb0583e64d54dbc568cfa9d7f5d54b2e79dc50c0bf07866b",
  "generator": "HiGHS 1.12.0",
  "working_directory": ".",
  "environment": "Linux x86_64",
  "arguments": ["--write_model_file", "converted.mps", "load.lp"],
  "units": "minutes",
  "inputs": [{"name": "load.lp", "sha256": "ebf794d680b41c84fd089e83a94b9b8c884e2b762a7232b02e7e9e98766146f5"}]
}
```

The declaration is a regular UTF-8 JSON file up to 1 MiB. `units` and `assumptions` (an array of strings) are optional. Use a short description of the runtime, never an environment dump. Exclude credentials and sensitive arguments: Studio retains the declaration in the revision. Arguments are separate strings and exclude the executable.

Studio checks the source digest before displaying the declaration. It compares each named input with the same name in the captured revision. A file outside the snapshot is marked **Not captured**, even if present on disk. A changed input is flagged separately from the result of replaying an assignment against the exported model. Studio never follows input paths or runs the declared command. Matching bytes do not establish that the declared command produced the model.

## Optimizer handoff checklist

An export contains:

- the selected source and lockfiles;
- the model card, assumptions and mapping;
- versioned input and output schemas;
- the chosen profile and termination;
- the checker and regression cases;
- build instructions, licenses and a manifest with a hash per file.

Targets are a native CLI, a library or a service. Credentials, private data and chat are left out by default. The export builds and runs from its own README, reproduces a known result, rejects invalid input and plans, and its results can be imported back into Studio and checked. Exported, built, checked and deployed are different states; deployment is a separate operation.
