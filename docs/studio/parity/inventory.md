# Dependency and license inventory — S00

Run `bash ci/baseline.sh` on Linux from the repository root. Supply the pinned
GitHub source tarball as the first argument for a cached run. The script checks
its SHA-256, compares the vendored engine and ledger with that source, and
exercises both the original and restricted capacity fixtures. It does not
load the plugin. Enumeration does not establish behavioral parity.

Each run writes `evidence/<revision>/S00/run.*/` (`uncommitted` for a dirty
tree). `dependencies.tsv` lists manifest, name, version, source and license
for both locked Cargo graphs, including build, test and target-specific crates.
Local Studio crates use the root Apache-2.0 license. This is a dependency
inventory, not a determination of what a particular installer redistributes.

## Pinned sources

| What | Identity | License | Notes |
|---|---|---|---|
| Workbench parity source | `blackopsrepl/hermes-solverforge-workbench` @ `e8510a26b783d872fb4356065cf25a6ee8b716cb` | Apache-2.0 | Only `engine/` is vendored. Its baseline lockfile pins SolverForge 0.31.1. Studio stages those sources with `workers/workbench/runtime/Cargo.toml` and `Cargo.lock` for SolverForge 0.32.1. Re-inspect the upstream delta before release. |
| HiGHS shared library | `libhighs.so.1.12.0` (32-bit `HighsInt`, verified at probe start), built from source by `ci/highs.sh` into `target/highs` | MIT | Local source of `libhighs` only; no OR-Tools runtime requirement. Production pins its own per-target build and generated bindings (`workers/highs/`, S02). |

## Current workspace crates

| Crate | External crates | Notes |
|---|---|---|
| `studio-capacity-check` (`docs/studio/case`) | none — raw FFI declarations | Standalone probe; its hardcoded ABI and status handling must not enter production (PLAN §2). |
| `studio`, `studio-agent`, `studio-project`, `studio-service` | see `dependencies.tsv` | CXX-Qt 0.10.0 (MIT OR Apache-2.0), rusqlite 0.37.0 (MIT), bundled SQLite (public domain) |
| `worker-highs`, `studio-validation`, `dispatch` | see `dependencies.tsv` | highs-sys 1.12.1 (MIT), SolverForge 0.32.1 (Apache-2.0) |

## Bundled web assets provenance (plugin, reference for native parity)

| Asset | Version | License | SHA-256 (see `provenance.json` in the pinned source) |
|---|---|---|---|
| solverforge-ui (`sf.js`, `sf.css`, `sf-map.js`, `sf-map.css`) | 0.9.1 @ `94cfd9e` | Apache-2.0 | recorded per file in `assets/ui/provenance.json` |
| Leaflet | 1.9.4 | BSD-2-Clause | `db49d009…` (`leaflet.js`) |

Studio replaces these with native Qt Quick views; the provenance file is the
frozen reference for what the old views drew.

## Native runtime and asset review

| Dependency | Needed by | License action |
|---|---|---|
| Rust 2024 toolchain | workspace | toolchain pin recorded in S01; no redistribution |
| Qt 6 Quick + Quick Controls, private RHI headers | S01 | LGPL-3.0 vs commercial decision per module **before** the first signed bundle; dynamic linking assumptions verified |
| Lucide icons | S01 | ISC and Feather MIT attribution in `apps/studio/assets/icons/LICENSE` |
| Mona Sans, JetBrains Mono 2.304 (bundled, `apps/studio/fonts/licenses/`); STIX Two Math | S01/S03 | SIL OFL 1.1; ship licence texts with installer notices |
| `highs-sys` 1.12.1 generated bindings (discover only) | S02 | MIT; bind installed HiGHS 1.12.0 headers; verify runtime version and 32-bit HighsInt |
| Map tiles / road data providers | S06 | per-provider attribution and license disclosure before any tile request (PLAN §5.4) |
| SQLite | S01 (service) | public domain; bundled via Rust crate (MIT) |
| Fonts/icons and every other bundled binary | S12 | full review in the release audit |

## Host versions used for S00 evidence

- Probe: `cargo run --locked --release -p studio-capacity-check` against
  `docs/studio/case/load.lp` — HiGHS 1.12.0, output byte-identical to
  `docs/studio/case/observed.txt`.
- Negative control: `van2 ≤ 1` mutation → fixture panic at `check.rs:126`,
  exit 101 (changed capacity fails the fixture).
