# SolverForge Studio

<div align="center">

<img src="assets/studio-hero.png" alt="Cordelia optimizing at her desk, helped by the Studio mascots" width="720">

[![CI](https://github.com/SolverForge/solverforge-studio/actions/workflows/ci.yml/badge.svg)](https://github.com/SolverForge/solverforge-studio/actions/workflows/ci.yml)

</div>

**The practitioner owns the mathematics. SolverForge does the search. Studio makes
the result answerable to the original model.**

SolverForge Studio is a native desktop app for operations researchers, built with
Rust and Qt Quick on Linux, Windows and macOS. You bring the model you trust: the
LP file, the JuMP program, the dataset, the paper. Studio runs a generated
SolverForge model next to it, checks every decision with a real HiGHS solve, and
recounts the answer against the business rules with an independent judge. The
judge cannot see either solver, which is the point.

Fast implementations earn their speed by specializing: a reformulation here, a
hand-tuned neighborhood there, an assumption absorbed into the data structures.
Every one of those moves is legitimate and every one of them separates the
implementation from the mathematics it was written to serve. Reading the diff is
not enough, because the difference is rarely in the diff; it is in what the
specialization silently assumes.

Studio makes that assumption load-bearing and visible. The original formulation
stays the reference, every decision the specialized engine makes gets checked
against it, and a benchmark optimum counts as one data point rather than as
proof. Speed you cannot audit is speed you cannot ship.

Because matching optima prove less than they seem to. A benchmark can pass while
the implementation quietly lets one more crate onto a truck.

## First look

Open the dispatch example and Studio inspects it right away: two vans, two crates,
one van over capacity.

<p align="center">
  <img src="assets/screens/loads.png" alt="Load analysis: 101 > 100 on Van 3" width="720">
</p>

The lanes read 98/100 and 101/100. The violation names both contributing crates,
because with several contributors there is no unique guilty one. Selecting a crate
highlights its row in the source listing, and selecting a row in the source selects
the crate back. The inspector on the right keeps the three validation layers
separate: feasibility under the original formulation, feasibility under the
business rules, and whether the implementation's own scoring agrees with both.

Fixing is a proposal, never an in-place mutation. Choose a crate to move and
Studio previews the transfer in place, 98 → 99 and 101 → 100 at six extra
minutes. You can scrub the transition before you commit to anything.

<p align="center">
  <img src="assets/screens/preview.png" alt="Transfer preview: C-101 to Van 2" width="720">
</p>

Discarding leaves the plan byte-for-byte unchanged. Applying creates a child plan
that keeps its parent, the cause, and the full validation report attached. The
counterexample is captured as a regression, so the trap that almost slipped
through stays in the project after the fix.

Every plan, revision and proposal lives in a per-user service with immutable
revisions and event replay, outside any conversation. Reopen the project next
week, on another machine, from a different chat; the truth sits with the project.

## The trap this is built around

The checked-in case is small enough to check by hand. Van 2 starts with 98 crates,
Van 3 with 99, both hold 100. C-100 costs 9 minutes on Van 2, C-101 costs 6. Pin
C-101 to Van 2 and a faulty implementation returns the same 6-minute optimum as
the trusted LP, so a benchmark-only regression passes. Release the pin, evaluate
all four assignments, and the fault shows itself:

| C-100 | C-101 | Trusted model | Faulty version |
|---|---|---|---|
| Van 2 | Van 2 | 15 min | 15 min |
| Van 2 | Van 3 | 9 min | 9 min |
| Van 3 | Van 2 | 6 min | 6 min |
| Van 3 | Van 3 | Infeasible | **0 min** |

Studio runs this matrix on every candidate build, seeded and corrected, against
HiGHS and the independent judge. The seeded build accepts the 101 > 100
counterexample exactly once. The corrected build agrees on all four.

## How a plan gets checked

Three layers, kept deliberately apart:

1. **The original formulation.** HiGHS 1.12.0, through its own API, solves the
   LP exactly as stored. Pinned decisions become bounds; the repair that fixes
   one crate solves the restricted problem and reports its restricted bound.
2. **The business rules.** An independent judge recounts loads against the
   contract (start load, capacity, crate counts). It reads no solver output. A
   validator error counts as *unknown*, never as a pass.
3. **Implementation agreement.** SolverForge scores the same assignment with its
   own incremental engine. Agreement means the three sources tell the same story;
   disagreement, including the seeded kind, is surfaced with both verdicts shown.

The service stores a dossier per revision: the four-assignment matrix, the
counterexample, and the decision mapping that ties each business ID to its LP
variables, rows and evaluator rule, with source spans. Nothing in the mapping is
inferred from name similarity; each entry records where it was read.

## Working with an agent

The Sessions pane connects to a local or remote Hermes gateway. Project truth
stays with the project service, so the conversation can move hosts without
moving anything that matters: requests are reserved before a session is created,
and a lost reply can be recovered from the persisted request. Approval prompts
(Deny/Allow) surface in the pane, and a denied action leaves the project
untouched.

## Get started

```bash
git clone https://github.com/SolverForge/solverforge-studio.git
cd solverforge-studio
bash ci/highs.sh        # builds pinned HiGHS 1.12.0 into target/highs
make check              # fmt, clippy, tests, QML lint, the capacity case
make package            # dist/solverforge-studio-<version>-linux-<arch>.tar.gz
./target/release/studio
```

<p align="center">
  <img src="assets/screens/welcome.png" alt="Studio welcome screen" width="720">
</p>

On first launch, open a folder with your formulation or start from the dispatch
example. Modeling, native solves and history all work without a backend; a
gateway connection adds the agent.

Windows and macOS come from CI. The GitHub pipeline builds all three platforms
natively, produces the Windows MSI and portable ZIP (`make msi
WIN_STAGE=<windeployqt dir>` does it locally), installs the MSI on a real Windows
runner, opens the fixture project there, and uninstalls it again.

## What ships where

- `apps/studio` — the Qt Quick desktop app over a CXX-Qt bridge. No WebEngine,
  no embedded browser.
- `crates/service` — the project service: SQLite history, content-addressed
  artifacts, idempotent writes, event replay, per-user IPC (Unix socket, or a
  named pipe with a current-user DACL on Windows).
- `crates/validation` — the independent judge, the decision mapping, and the
  `studio-dispatch` worker that runs HiGHS and SolverForge against the exact
  stored formulation.
- `workers/highs` — a safe owned wrapper over pinned HiGHS 1.12.0 through
  generated bindings.
- `workers/solverforge/dispatch` — a CLI-generated SolverForge model.
  Construction and search belong to SolverForge; nothing in this repository
  hand-rolls a solver loop, not even temporarily.
- `crates/agent` — the Hermes gateway client: sessions, approvals, recovery.

The four stock Workbench models and the pinned Workbench host are consumed
unchanged from
[hermes-solverforge-workbench](https://github.com/blackopsrepl/hermes-solverforge-workbench) at revision
`e8510a2`. Studio ports their behavior; it does not fork their engine.

## Architecture

<p align="center">
  <img src="assets/studio-architecture.svg" alt="Studio architecture: the Qt Quick desktop and gateway client above the project service, which owns the SQLite history and artifact store and spawns the studio-dispatch worker; the worker drives pinned HiGHS and the generated SolverForge model while the independent judge recounts the business rules without access to either solver">
</p>

One process owns the truth and everything else asks it. The desktop renders; the
service persists, in an immutable revision graph over content-addressed
artifacts. Verification is a separate worker process with a fixed wall clock
that receives the exact stored formulation and answers with a dossier. The judge
lives in the same crate as the worker but never touches solver output, and the
diagram draws that isolation the way the code enforces it.

## For coding agents

- [AGENTS.md](AGENTS.md) holds the repository's engineering rules: the solver
  boundary, session discipline, and the validation commands.
- [WIREFRAME.md](WIREFRAME.md) is the canonical public API map, crate by crate.
  Check it before using or changing a public item, and update it in the same
  commit.
- Build and check with `make check`; the dispatch model additionally answers to
  `solverforge check`.

## Status

Work in progress, developed in the open against
[`docs/studio/PLAN.md`](docs/studio/PLAN.md). The dispatch investigation shown
here is implemented and tested end to end, including restart, stale-write and
artifact-tamper regressions. Next on the queue: the full Workbench behavior
parity port (37 operations) and the shipped-optimizer export with clean-machine
replay. The release examination in section 10 of the plan defines what "done"
means, and it has not been reached yet.

## License

Apache-2.0; see [LICENSE](LICENSE). Copyright 2026 Vittorio Distefano. The
license covers every revision of this repository, including the commits made
before the LICENSE file was added.
