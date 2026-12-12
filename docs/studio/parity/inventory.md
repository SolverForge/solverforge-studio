# Dependency and license inventory — S00

Status: what S00 pins and uses. Planned dependencies enter this file in the
slice that first builds against them, with license review before packaging
(PLAN §3, §10).

## Pinned sources

| What | Identity | License | Notes |
|---|---|---|---|
| Workbench parity source | `/srv/lab/tools/hermes-solverforge-workbench` @ `e8510a26b783d872fb4356065cf25a6ee8b716cb` (HEAD verified 2026-12-12) | repo-local; not shipped | Parity baseline per PLAN §3. The installed plugin checkout `16d50167…` is **not edited**; the delta is re-inspected before each release. |
| HiGHS shared library | `libhighs.so.1.12.0` (32-bit `HighsInt`, verified at probe start), served from `/srv/lab/dev/solverforge/solverforge-bench/build/ortools/or-tools_x86_64_openSUSE-15.6_cpp_v9.15.6755/lib64` | MIT | Local source of `libhighs` only; no OR-Tools runtime requirement. Production pins its own per-target build and generated bindings (`workers/highs/`, S02). |

## Current workspace crates

| Crate | External crates | Notes |
|---|---|---|
| `studio-capacity-check` (`docs/studio/case`) | none — raw FFI declarations, `Cargo.lock` holds only the local crate | Standalone probe; its hardcoded ABI and status handling must not enter production (PLAN §2). |

## Bundled web assets provenance (plugin, reference for native parity)

| Asset | Version | License | SHA-256 (see `provenance.json` in the pinned source) |
|---|---|---|---|
| solverforge-ui (`sf.js`, `sf.css`, `sf-map.js`, `sf-map.css`) | 0.9.1 @ `94cfd9e` | Apache-2.0 | recorded per file in `assets/ui/provenance.json` |
| Leaflet | 1.9.4 | BSD-2-Clause | `db49d009…` (`leaflet.js`) |

Studio replaces these with native Qt Quick views; the provenance file is the
frozen reference for what the old views drew.

## Planned (enter with their slice; review before packaging)

| Dependency | Needed by | License action |
|---|---|---|
| Rust 2024 toolchain | workspace | toolchain pin recorded in S01; no redistribution |
| Qt 6 Quick + Quick Controls, private RHI headers | S01 | LGPL-3.0 vs commercial decision per module **before** the first signed bundle; dynamic linking assumptions verified |
| CXX-Qt (pinned, matching Qt SDK) | S01 | MIT/Apache-2.0 — confirm exact crate version at pin time |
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
