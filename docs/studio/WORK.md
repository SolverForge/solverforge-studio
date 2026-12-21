# Studio development and verification

The sequence below records the completed [Studio plan](PLAN.md). For
current behavior, see the [README](../../README.md) and the [guides](plans.md). When this file and an
issue disagree, the issue wins for *what* to build and this file wins for *how*
to work. `docs/studio/PLAN.md` explains why the product exists; you only need
the sections an issue links to.

## 1. Order

Keep one active implementation branch. After local checks pass and a change
lands on `master`, start the next issue immediately. Monitor CI in the
background. Pending CI delays issue closure, not non-release development.

GitHub and Forgejo run `make dev-check` on pull requests, pushes to `master`
and manual dispatches. A feature-branch push alone starts no build. GitHub
cancels superseded checks on the same pull request. Forgejo also runs the
MSVC `studio-project` tests on `master` pushes. Use a manual Windows dispatch
with `qualify=true` for a native artifact. A `v*` tag starts GitHub's
distribution workflow and Forgejo's Linux and Windows builds. Forgejo checks
the Linux archive, installation, rollback and launch. GitHub runs the solve
and desktop tests that need a systemd user manager. Run `make pre-release`
locally on the exact commit being tagged.
Development CI does not replace the local checks below.

| Step | Issue | What the user gets |
|---|---|---|
| 1 | #7 | Less code, nothing visible breaks. |
| 2 | #1 | Studio owns its engine: the route map never draws a road that does not exist, and every run reports what the search did. |
| 2a | PR #9 | Rebase the design on the owned engine. Apply the same visual rules to every destination and secondary view. |
| 3 | #5 | Studio connects to any Hermes gateway by its address, and Hermes alone decides what the agent may do. |
| 4 | #8 | The Check screen works on any formulation with a mapping; the van case is a sample project. |
| 5 | #2 | One Experiments screen compares optimizer versions in parallel inside one budget, on Linux and Windows. |
| 6 | #3 | A user can change their optimizer's source, review it, build it and check it against the original. |
| 7 | #10 | Studio chats use the same tools as Hermes Desktop on an unmodified gateway. |
| 8 | #6 | The exported optimizer and the installed app are checked on Linux, then on Windows. |

When #6 is merged, stop (section 8).

## 2. Rules that are never broken

1. Do not hand-write solver loops or scoring code. Optimizers are generated
   SolverForge projects (`solverforge new`, `solverforge generate`). Search runs
   through SolverForge's own APIs.
2. Studio owns its engine (`engine/`). Fix engine behavior in the engine
   itself; never add a layer around it that repairs its output.
3. Inside a generated SolverForge project (the sample optimizer in
   `samples/van-loading/optimizer/`), edit only between the `@solverforge:begin` / `@solverforge:end`
   markers the generators own, and check with `solverforge check` in that
   folder.
4. The judge in `crates/validation` recounts business rules itself. It never
   calls a score function. A judge error means "unknown", never "pass".
5. Rust owns logic and storage. QML owns the screen. C++ only in
   `apps/studio/cpp/`. No Python, no web views.
6. Never delete a test, weaken an assertion, or add `#[ignore]` to make a
   check pass. Never remove a feature to make a check pass.
7. Never change the version, create a tag, publish a release or run a real
   `csemver` bump in this checkout.
8. Never read, print or commit secrets (`.env`, tokens, keys, gateway credentials).
9. Nothing in these issues needs another person, a separate user account or
   another computer. Every check is done by building and running the
   software here. The only exception is Windows: Windows checks run on the
   Forgejo Windows runner (#2 part C, #6 part D).
10. Studio adds no agent permission of its own: no grants, no approval
    prompts, no refusals based on who calls. Each harness decides what its agent
    may do.
11. Every issue that changes what the user sees or how the parts connect also
    updates `WIREFRAME.md`, `assets/studio-architecture.svg` and the user
    documents it lists, in the same branch.
12. Apply PLAN §8 and [the visual direction](direction/DIRECTION.md) to every
    screen, including detached windows, dialogs and empty, loading, filtered,
    failure and recovery states. Use the same components for the same record.
    Test keyboard access, narrow layouts, reduced motion and long real data.
    Compare live captures with the design plates; a palette change alone is
    insufficient. Keep the existing road views and their geographic context.

    - #5: sessions, chat, tool activity and gateway settings.
    - #8: formulation source, linked terms, judgments and repair previews.
    - #2: experiment composition and results, held-out data and budget meters.
    - #3: version lineage, source changes, build records and comparison.
    - #10: inspect and run a model from chat; verify session isolation and reconnect.
    - #6: exported and installed workflows; repeat the full screen sweep.

## 3. Words used in the issues

- **Service**: the background program `studio-service`. It owns the project
  database and executes operations for the desktop and its chats.
- **Desktop**: the Qt app `studio` (`apps/studio`).
- **Project chat**: the existing Hermes tools in the session workspace.
  #10 replaces the global MCP adapter used by earlier issues.
- **Hermes gateway**: the Hermes program Studio chats with
  (`crates/agent`).
- **Judge**: the independent checker in `crates/validation`. It recounts
  the rules on a finished plan.
- **Engine**: Studio's model host and stock models (`engine/` after #1 part A).
  It runs every model through SolverForge and reports scores and telemetry.
- **Mapping**: the practitioner's `*.mapping.json` next to a formulation. It
  names resources, demands and rules; the judge recounts from it.
- **Experiment**: a comparison of optimizer **versions** (a model build plus a
  profile) on datasets with repeats, under one **budget** (wall time, CPU
  time, memory per run, disk).
- **Held out**: a mark on a dataset. Ordinary experiments leave it out; it
  runs only in an experiment's explicit final run. Nothing is hidden.
- **Sample project**: the two-van case, shipped as data in
  `samples/van-loading/` after #8.
- **Studies**: the retired CVRPLIB-only comparison. Use Experiments for all models.
- **Variant**: a copy of a registered model with edited source
  (`crates/service/src/workbench/handoff/variant.rs`,
  `apps/studio/qml/VariantEditor.qml`).

## 4. Set up the shell once per session

```bash
cd /srv/lab/dev/solverforge/solverforge-studio
unset QMAKE
export QMAKE=/usr/bin/qmake6
export LD_LIBRARY_PATH=$PWD/target/highs/lib
export PKG_CONFIG_PATH=$PWD/target/highs/lib/pkgconfig
test -f target/highs/lib/pkgconfig/highs.pc || bash ci/highs.sh
nisaba --quiet docs/agents/drift-guard.nisaba scan drift-guard/
```

Read the output of the last command. Those are settled decisions; follow
them.

## 5. The loop for one issue

Keep one active branch. Implement an issue’s parts in order as separate
commits on that branch. Run the focused checks for each part, then qualify
and merge the complete issue once. Close it only after its last part passes.

1. Start from an up-to-date `master`:
   ```bash
   git checkout master
   git pull --ff-only studio master
   git status --short          # must print nothing
   git checkout -b issue-<N>-<two-words>
   ```
2. Read the whole issue: `gh issue view <N> -R SolverForge/solverforge-studio`.
3. Do the steps in the issue in the order written. After each step:
   - run the test command the step names;
   - commit with a conventional message, for example
     `fix(studio): keep failed road legs out of route views`. The body says
     why, in one or two sentences. Add `Refs #<N>`.
   - tick nothing on GitHub yet.
4. If a step's check still fails after three honest attempts, stop. Write down
   the command, the full error and what you tried, and report it. Do not
   work around it by skipping, ignoring or deleting anything.
5. When every step is done, run the full gate once:
   ```bash
   make check
   ```
   Also run every extra command the issue's "Done when" list names. If
   `make check` fails after you changed QML properties of the bridge, run
   `cargo clean -p studio` and retry once.
6. Merge and publish:
   ```bash
   git checkout master
   git pull --ff-only studio master
   git rebase master issue-<N>-<two-words>     # only if master moved
   git checkout master
   git merge --ff-only issue-<N>-<two-words>
   git push studio master
   ~/.hermes/skills/software-development/operate-local-forgejo/scripts/push-branch.sh --remote git.local --branch master
   ```
   Never `git push` to `git.local` directly (it opens a browser login).
7. Track the exact `master` SHA in the background while implementing the
   next issue. Use `gh run list --commit <sha> -R SolverForge/solverforge-studio`
   and verify all jobs before closing the issue. If a job fails, fix the
   regression on the active branch and repeat steps 5 to 7. Do not fork a
   second workstream or publish a release with pending checks.
8. Close the issue with a short comment: what changed, the commit SHAs, and
   the commands you ran with their results.
   `gh issue close <N> -R SolverForge/solverforge-studio --comment "<text>"`
9. Delete the branch: `git branch -d issue-<N>-<two-words>`.

## 6. Tests that need extra setup

- Tests that start runs under OS limits (#2 part A onwards) need the
  systemd user manager on Linux. They exist on this machine. If such a test
  is marked `#[ignore]`, run it with
  `cargo test --locked -p studio-service --test workbench -- --ignored --test-threads 1`.
- `make acceptance` starts a disposable Hermes gateway with a private home and
  scripted loopback inference. It checks session visibility, retry and resume
  without using your profile or model credits. Set `HERMES_CLI` to the absolute
  path of the installed runtime executable if it is not discovered.
  Both `make acceptance` and `make pre-release` check approval denial with
  manual approvals enabled only in the temporary profile. The denied command
  must leave the fixture untouched.
- Screens: use Lumen to drive and capture the desktop on Linux (see the
  `lumen` skill). Save captures under `evidence/<short-sha>/<issue>/`.
  `evidence/` is not committed.

## 7. What "done" means

An issue is done when all of these are true:

- every checkbox in the issue is implemented, not just started;
- every command in its "Done when" list was run on the final branch and
  passed, and you pasted the result into the closing comment;
- `make check` passed on the exact commit that was merged;
- GitHub CI on `master` is green for that commit.

## 8. After the last issue

Stop. Do not bump versions, tag, or publish anything. Report:

- the merged commit for each issue;
- what each issue's closing comment says;
- anything you could not finish, with the exact error.

The owner then reviews `master` in a separate session.
