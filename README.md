# SolverForge Studio

<div align="center">

<img src="assets/studio-hero.png" alt="Cordelia optimizing at her desk, helped by the Studio mascots" width="720">

[![CI](https://img.shields.io/github/check-runs/SolverForge/solverforge-studio/master?label=Studio)](https://github.com/SolverForge/solverforge-studio/actions?query=branch%3Amaster)

</div>

**Build a fast optimizer. Then catch it when it cheats.**

Your mixed-integer program takes hours. Dispatch needs a plan in five minutes.
So you write a heuristic, and it comes back with a lower cost than the MIP ever
found. Great news, or a missing constraint?

Studio answers that question on your desk. It's a native app where you build
the heuristic with [SolverForge](https://solverforge.org/), run it on your own
instances, and hand every plan it produces to [HiGHS](https://highs.dev/) and an
independent checker that knows your original equations. When you're happy,
export the optimizer as source code and ship it without Studio.

You don't have to write the model yourself. Describe a bakery's morning in one
paragraph and Studio's coding agent writes the SolverForge model. The search
plans 80 shops in a minute, and HiGHS proves no plan could be more than 15%
shorter:

https://github.com/user-attachments/assets/26278dad-c02e-447c-80f8-f3bfc18df4e9

[See it catch a bad plan](#the-zero-minute-plan) · [Bring your own model](#bring-your-own-model) · [Compare strategies](#compare-search-strategies) · [Install](#install)

## The zero-minute plan

Choose **Van loading sample** from Search. Studio copies the
[sample](samples/van-loading/) once and reopens your copy from then on.

Van 3 has room for one more crate. A deliberately broken heuristic squeezes two
on board and reports **zero minutes of delay**. Ask it to score the plan again
and it happily agrees with itself.

![Check highlights the crate above Van 3's limit and reports the overload](assets/screens/loads.webp)

Studio doesn't ask the heuristic. In the [original LP](samples/van-loading/load.lp),
`a3` puts crate C-100 on Van 3 and `b3` puts C-101 there. The
[decision mapping](samples/van-loading/load.lp.mapping.json) turns the plan into
`a3 = 1` and `b3 = 1`, which breaks this row:

```text
van3: a3 + b3 <= 1
```

HiGHS rejects it. The checker counts the manifest on its own: 99 crates already
loaded, plus two, is **101 out of 100**.

| C-100 | C-101 | Original LP | Broken heuristic |
|:--|:--|--:|--:|
| Van 2 | Van 2 | 15 min | 15 min |
| Van 2 | Van 3 | 9 min | 9 min |
| Van 3 | Van 2 | **6 min** | **6 min** |
| Van 3 | Van 3 | **Infeasible** | **0 min** |

The two models agree on the six-minute plan, so testing that plan alone would
never have found the bug. You can [read the recorded results](samples/van-loading/observed.txt)
or run `make case` to replay all four assignments with HiGHS. No Qt required.

### Repair the plan

In **Check**, select **C-101**, pick **van-2** and click **Preview move**. Van 2
goes to 99 crates, Van 3 drops to 100, and the delivery takes six minutes
longer. With C-100 fixed, HiGHS proves there's no cheaper repair.

![After the transfer, both vans are within capacity](assets/screens/applied.webp)

**Apply** keeps both versions. The scoring bug is still there, though, so choose
**Save regression** too. The next build of the heuristic has to face the exact
plan it got wrong.

[How SolverForge and HiGHS split the work](docs/studio/formulations.md) ·
[The reverse case: the equations accept an unqualified crew](docs/studio/case/export.md#when-the-cheapest-assignment-uses-unqualified-people)

## Bring your own model

Got an LP or MPS file? Choose **Formulations → Open file…**, then
**Solve original**. Already solving it elsewhere?
[Check that solver's answer](docs/studio/case/export.md#check-a-saved-solution) instead.

The formulation and the heuristic are different models on purpose. An LP row
knows how many crates fit. It has no idea whether to move a crate, swap two
loads or rebuild a route. Those moves live in your SolverForge project, which
builds a plan and rescores only what each move touches.

- **You have a SolverForge project.** [Register its folder](docs/studio/projects.md)
  (the one with `solverforge.app.toml` and `Cargo.toml`). Every queued run keeps
  the build it started with.
- **You have a description.** Connect [Pi](docs/studio/projects.md#connect-pi) or [Hermes](docs/studio/projects.md#connect-hermes)
  in **Settings → Connections**, then choose **Models → New model**. The agent
  generates a SolverForge project, and you read the code before anything gets
  built. Each harness controls its own tools. Pi ships with Studio and runs as your account.

To check the heuristic against the formulation, map each business decision to a
variable in the original file. Studio points out anything unmapped. HiGHS can
fill in auxiliary values such as arrival times, but it never moves a crate to
make a plan pass. [See a mapping worked through](docs/studio/case/export.md#check-a-solverforge-run-with-auxiliary-variables).

Right-click a model to start a run. Once it finishes, right-click the run to
export its plan or mark it for comparison. From the keyboard, select a row and
press **Shift+F10** or the **Menu** key.

| Models | Runs |
|:---|:---|
| ![Context menu for Crew Tasks with New run and Show project folder](assets/screens/menu-model.webp) | ![Run menu with Mark to compare, Experiment with this run and Export plan](assets/screens/menu-run.webp) |

## Compare search strategies

Start with a question a run can answer. Say: does a new move cut driving time on
long routes without hurting the short ones?

![Delivery routes through Milan, with the search history above the map](assets/screens/milan.webp)

Solved Monday and need Tuesday? In [Runs](docs/studio/plans.md#run-it-again-on-other-data),
press `Ctrl+D` on Monday's run and change its input. The build, profile and time
limit stay the same.

![Monday's run repeated in Runs: only its input changed, to Tuesday's roster](assets/screens/repeat.webp)

In [Experiments](docs/studio/plans.md#compare-optimizer-versions), pick the builds
and profiles, preview the cost and start. Studio runs them side by side on the
same datasets under one CPU budget, sized to the cores it finds. Each plan goes
through the same check. Hold one dataset back for a final run, then export the
results as Markdown.

![Two profiles tried on Monday's and Tuesday's rosters, with each plan's score and how both searched Monday's](assets/screens/measurements.webp)

## Take the optimizer with you

If your colleague needs today's plan, export JSON. If they need tomorrow's,
choose **Export… → Optimizer…** on a finished run. You get the source and a Cargo
lockfile. Your data stays out unless you add it.
[What you can export, and how to replay it](docs/studio/projects.md#give-another-engineer-the-optimizer).

The van example has its own kit. Choose **Check → Export sample optimizer**, or
with Studio's `bin` directory on your path:

```sh
studio-service export-dispatch dispatch-kit
```

`dispatch-kit/MODEL.md` walks you through building it, reproducing the
six-minute plan and watching the bundled checker reject the overload.

## Install

Download the installer or archive from
[GitHub Releases](https://github.com/SolverForge/solverforge-studio/releases).
For `master`, [build from source](#build-from-source).

| Artifact | Then |
|:--|:--|
| `linux` | [Verify the archive](docs/studio/installation.md#install), extract it and run `bin/studio` or `./install.sh`. Needs Qt 6.9 or newer. |
| `windows` | [Verify the downloads](docs/studio/installation.md#windows), then run the MSI or open `studio.exe` from the portable ZIP. |

A model defines rules. A dataset supplies one starting plan. Opening a model
shows its rules without choosing an input. A run records the selected revision,
profile and result. Experiments compare versions on explicitly selected inputs.

No agent or account needed for a first look. In **Datasets**, select
**A month of shifts**, choose **New run** and press **Solve**. Open the run, then
**Inspect plan → Hold view** lets you study one shift while the search keeps going.

![A roster held partway through its search: two support shifts are still open on Monday](assets/screens/roster.webp)

[Installation, backups and rollback](docs/studio/installation.md) · [Replay a roster or follow a delivery](docs/studio/plans.md)

## Build from source

Install the [build dependencies](docs/studio/installation.md#build-from-source), then:

```bash
git clone https://github.com/SolverForge/solverforge-studio.git
cd solverforge-studio
make case     # builds HiGHS if needed and checks the four assignments above
make run      # builds and opens Studio
make install  # installs it for you, with a menu entry (make rollback undoes it)
```

## Guides

| Read | When you want to |
|:--|:--|
| [Studio Web](apps/studio/web/README.md) | Run the WebAssembly interface with Pi in one local container. |
| [Schedules and routes](docs/studio/plans.md) | Compare snapshots, explain a score, find a rule with Ctrl+P. |
| [Formulations](docs/studio/formulations.md) | Tell feasible, bounded and proven-optimal apart. |
| [Packing](docs/studio/case/packing.md) | Trace a broken rule back to the items that break it. |
| [Problems and agents](docs/studio/projects.md) | Register a model, connect an agent, share a reproducible run. |
| [Optimizer handoff](docs/studio/case/export.md) | Build outside Studio, replay the result, check a new plan. |
| [Architecture](docs/studio/installation.md#how-it-fits-together) | Follow a click from the Qt desktop to the Rust service and its workers. |

Contributing, or pointing a coding agent at the repo? Start with
[AGENTS.md](AGENTS.md), the [crate API map](WIREFRAME.md) and the
[visual direction](docs/studio/direction/DIRECTION.md). `make check` runs formatting, lint, tests
and the capacity example.

## License

Apache-2.0; see [LICENSE](LICENSE). Copyright 2026 Vittorio Distefano. The
license covers every revision of this repository, including the commits made
before the LICENSE file was added.

Redistributions keep the attribution in [NOTICE](NOTICE). The SolverForge and
SolverForge Studio names and logo are trademarks and are not licensed: a fork
or derived product ships under its own name.
