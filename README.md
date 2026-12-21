# SolverForge Studio

<div align="center">

<img src="assets/studio-hero.png" alt="Cordelia optimizing at her desk, helped by the Studio mascots" width="720">

[![CI](https://github.com/SolverForge/solverforge-studio/actions/workflows/ci.yml/badge.svg)](https://github.com/SolverForge/solverforge-studio/actions/workflows/ci.yml)

</div>

**Build a specialized optimizer and check its decisions against the mathematical model you already trust.**

Your mixed-integer program takes hours to solve. Dispatch needs a plan in five minutes. You try a heuristic and it comes back with a lower cost. Did it find a better plan, or did it miss a constraint?

SolverForge Studio is a native desktop app for developing and testing heuristics. Use [SolverForge](https://solverforge.org/) to search for better plans and [HiGHS](https://highs.dev/) to check them against your original equations. Compare strategies on your own instances, then export the optimizer as source code your team can build and run without Studio.

[See a failed check](#the-zero-minute-plan) · [Bring your own model](#bring-your-own-model) · [Install](#install) · [Build from source](#build-from-source) · [Studio walkthrough](docs/studio/README.md)

## The zero-minute plan

Choose **Projects → Open the sample project**. Studio copies the [sample](samples/van-loading/) once and reopens your copy on later visits.

Van 3 has room for one more crate. A deliberately faulty heuristic puts two
on board and reports **zero minutes of delay**. Run its scoring function again
and you get the same answer.

![Check highlights the crate above Van 3’s limit and reports the overload](assets/screens/loads.webp)

You can check the result right here. In the [original LP](samples/van-loading/load.lp),
`a3` means C-100 goes on Van 3 and `b3` means C-101 does. Both are binary.
The [decision mapping](samples/van-loading/load.lp.mapping.json) gives us `a3 = 1`
and `b3 = 1`. Here's the row they violate:

```text
van3: a3 + b3 <= 1
```

HiGHS rejects that assignment. An independent check counts the crates on the
manifest: 99 already on board, plus two, puts Van 3 at **101 out of 100**.

| C-100 | C-101 | Original LP | Faulty model |
|:--|:--|--:|--:|
| Van 2 | Van 2 | 15 min | 15 min |
| Van 2 | Van 3 | 9 min | 9 min |
| Van 3 | Van 2 | **6 min** | **6 min** |
| Van 3 | Van 3 | **Infeasible** | **0 min** |

Both models accept the six-minute plan. Testing that plan alone would have
missed the bug. [Inspect the recorded results](samples/van-loading/observed.txt)
or run `make case` from the repository to reproduce the four assignments with
HiGHS and a relaxed copy of the capacity row. You don't need Qt for this check.

### Repair the plan

In **Check**, select **C-101**, choose **van-2** and click **Preview move**.
Van 2 goes from 98 to 99 crates. Van 3 drops to 100. The move adds six minutes.
With C-100 fixed, HiGHS proves that no cheaper repair exists.

![After applying the transfer, both vans are within capacity](assets/screens/applied.webp)

Choose **Apply** to keep both versions. Fixing the assignment leaves the
faulty rule in place. **Save regression** keeps the overloaded plan so you can test the
next build of the heuristic against the case it got wrong.

[How SolverForge and HiGHS work together](docs/studio/formulations.md) ·
[Try the reverse case: the equations accept an unqualified crew](docs/studio/case/export.md#when-the-cheapest-assignment-uses-unqualified-people)

## Bring your own model

If you have an LP or MPS file, open its folder as a project and choose
**Formulation → Solve original**. You can also [check a solution from your current solver](docs/studio/case/export.md#check-a-saved-solution).

The formulation and the heuristic are separate models. An LP row tells you how
many crates fit. It doesn't tell SolverForge whether to move a crate, swap two
loads or rebuild a route. You make those choices in the SolverForge project.
SolverForge constructs a plan and updates the affected parts of its score as it
tries each move.

- **Already have a SolverForge project?** [Register the folder](docs/studio/projects.md)
  containing `solverforge.app.toml` and `Cargo.toml`. Each queued run keeps the
  build it started with.
- **Starting with a description?** Connect [Hermes](docs/studio/projects.md#connect-hermes)
  through **Settings → Connections**. Sign in by gateway address for chat,
  or leave it blank for local discovery. Connect the `studio` tool server once
  for the local Hermes profile. Hermes controls tool access. Choose **Models → New model**
  with local tools enabled. Review the prompt, then ask the agent to
  generate a SolverForge project. You can inspect the code before you build it.

To compare the two models, map business decisions to variables in the original
file. Studio flags missing mappings. When checking a mapped plan, HiGHS can
fill in auxiliary values such as arrival times, but it can't move a crate to
another van to make the answer fit. [See the mapping and a worked example](docs/studio/case/export.md#check-a-solverforge-run-with-auxiliary-variables).

## Compare search strategies

Start with a question you can answer from a run. For example, does a different
search strategy cut travel time on long routes without making short routes worse?

In [Experiments](docs/studio/plans.md#compare-optimizer-versions), choose the
builds and profiles to compare. Preview the cost of running them on the same
datasets, then start the parallel runs under one budget. Each plan faces the
same check. Keep a dataset aside for a final run and export the results as Markdown.

![Milan delivery routes with the search history above the map](assets/screens/milan.webp)

*In the bundled Milan example, switch between the map and the driver's timeline
to see where a route spends its time.*

Studio detects available CPUs and limits parallel runs to what the host can
support. On a single CPU, runs take turns. [Compare the saved runs](docs/studio/plans.md#compare-optimizer-versions)
to see which search phases improved the plan and how much budget was used.

![Windows 11 experiment report with two stopped runs, budget use and score history](assets/screens/windows-experiment.webp)

## Take the optimizer with you

Export JSON if your colleague needs today's plan. If they need to solve
tomorrow's instance, choose **Export optimizer** on a completed run. The default
export includes source and a Cargo lockfile. Your dataset stays private unless
you include it. [Check which projects you can export and how to replay a run](docs/studio/projects.md#give-another-engineer-the-optimizer).

For the fixed two-crate example, choose **Check → Export sample optimizer**
or run this with Studio's `bin` directory on your path:

```sh
studio-service export-dispatch dispatch-kit
```

The kit includes a separate checker. Follow `dispatch-kit/MODEL.md` to build it,
reproduce the six-minute plan and confirm that the checker rejects the overload.

## Install

For `master`, [build from source](#build-from-source). Development checks don't produce installers.
For a tagged version, sign in to GitHub and choose the matching
[Studio distribution run](https://github.com/SolverForge/solverforge-studio/actions/workflows/distribution.yml).

| Platform | Artifact | Launch |
|:--|:--|:--|
| Linux | `linux` | [Verify the archive](docs/studio/installation.md#install), extract it and run `bin/studio` or `./install.sh`. Requires Qt 6.9 or newer with Qt Quick. |
| Windows | `windows` | [Verify both downloads](docs/studio/installation.md#windows), then run the MSI or extract the portable ZIP and open `studio.exe`. |

![SolverForge Studio running on Windows 11 with the Projects window and Windows taskbar visible](assets/screens/windows.webp)

*The portable Windows build running in a Windows 11 VM. Open a folder to work on your own model, or open the sample to follow the example above.*

For a first run without an agent or a Studio account, open **Datasets → A month of shifts**, set a time limit and press **Solve**. Open **Inspect plan** and
choose **Hold view**. You can examine a shift while the search continues.

[Installation, backups and rollback](docs/studio/installation.md) · [Replay a roster or follow a delivery](docs/studio/plans.md)

## Build from source

On Linux, install the [build dependencies](docs/studio/installation.md#build-from-source), then run:

```bash
git clone https://github.com/SolverForge/solverforge-studio.git
cd solverforge-studio
make case  # Builds HiGHS if needed and checks the four assignments above
make run   # Builds and opens Studio
```

## Guides and source

| Read | When you want to |
|:--|:--|
| [Schedules and routes](docs/studio/plans.md) | Compare snapshots, explain a score or find a rule with Ctrl+P. |
| [Formulations](docs/studio/formulations.md) | Distinguish feasibility, a bound and a proof of optimality. |
| [Packing](docs/studio/case/packing.md) | Trace a rule back to the items that violate it. |
| [Projects and Hermes](docs/studio/projects.md) | Register a model, connect an agent or share a reproducible run. |
| [Optimizer handoff](docs/studio/case/export.md#export-a-completed-optimizer-run) | Build outside Studio, replay the result and check a new plan. |
| [Architecture](docs/studio/installation.md#how-it-fits-together) | Follow a request from the Qt desktop to the Rust service and its workers. |

Contributors and coding agents: start with [AGENTS.md](AGENTS.md), the
[crate API map](WIREFRAME.md) and the [product plan](docs/studio/PLAN.md).
Run `make check` for formatting, lint, tests and the capacity example.

## License

Apache-2.0; see [LICENSE](LICENSE). Copyright 2026 Vittorio Distefano. The
license covers every revision of this repository, including the commits made
before the LICENSE file was added.

Redistributions keep the attribution in [NOTICE](NOTICE). The SolverForge and
SolverForge Studio names and logo are trademarks and are not licensed: a fork
or derived product ships under its own name.
