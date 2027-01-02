# SolverForge Studio

Native Linux/Windows/macOS desktop app (Rust + CXX-Qt 0.10, Qt 6.9.1) that pairs a
generated SolverForge model with a native HiGHS worker and an independent judge.
Read the relevant [guide](README.md#guides) and [service contracts](WIREFRAME.md#service-contracts) before changing behavior.
`docs/agents/drift-guard.nisaba` holds settled decisions.

## Session discipline

```bash
nisaba --quiet docs/agents/drift-guard.nisaba scan drift-guard/
```

Treat the returned records as binding. Record changed decisions with `--supersedes`, then checkpoint and verify the archive.

- Work on one branch at a time from up-to-date `master`. Pending CI need not
  block the next non-release task.
- If an issue tracks the work, record the results there. Close it only after its
  acceptance criteria, `make check` and CI pass on the landed commit.
- Never weaken tests or remove features to pass a check. Keep secrets out of logs and Git.
- For UI changes, follow `docs/studio/direction/DIRECTION.md`. Check keyboard access,
  narrow layouts, reduced motion and long data. Save Lumen captures under
  `evidence/<short-sha>/<task>/`. Update affected guides, `WIREFRAME.md` and
  `assets/studio-architecture.svg` with the change.
- Release only on explicit request. Preview with `csemver --dry-run`, rehearse in
  an independent disposable clone, then run `make pre-release` locally on the
  exact commit to tag. Use [make release](docs/studio/release.md) to qualify
  the packages on both forges before tagging. Never move a tag.

## Build & test

```bash
make              # the menu of every target
make dev-check    # push/PR CI (= make ci-local): fmt-check + project and agent lint/unit tests
make check        # fmt-check + clippy -D warnings + tests + qmllint + capacity case
make fmt          # format; make fmt-check only checks
make lint         # fmt-check + clippy + qmllint
make test-one TEST=name
make case         # HiGHS probe vs samples/van-loading/observed.txt (exact diff)
make acceptance   # case + sandboxed gateway tests + service IPC tests
make qmllint      # lint QML against the build-generated qmldir/qmltypes
make install      # stage + install for this user; make rollback switches back
make package      # dist/solverforge-studio-$V-linux-$(uname -m).tar.gz + sha256
make bump-dry     # csemver --dry-run; make pre-release = check + acceptance + package + bump-dry
make windows      # cross-build Windows exes (Qt win64_llvm_mingw + llvm-mingw)
make win-test     # run the service IPC test under Wine
make msi WIN_STAGE=<windeployqt dir>   # MSI + ZIP + checksums in dist/
bash ci/linux.sh  # the GitHub distribution job's Linux script (expects its Qt 6.9.3)
bash ci/catalog-keys.sh  # real-desktop keyboard, page, size and render checks (run under xvfb-run)
```

Linux solve tests need a systemd user manager. Acceptance runs Hermes in a
private home with scripted loopback inference and tests approval denial there.
Set `HERMES_CLI` to the installed executable if discovery fails.

Environment (Makefile exports these; set them for bare `cargo` commands):
`LD_LIBRARY_PATH=$PWD/target/highs/lib`, `PKG_CONFIG_PATH=$PWD/target/highs/lib/pkgconfig`.
If `target/highs/lib/pkgconfig/highs.pc` is missing, run `bash ci/highs.sh`.
Native Linux builds need `unset QMAKE` if a Windows-cross `QMAKE` is still exported,
then `export QMAKE=/usr/bin/qmake6`.

## Architecture rules (user-mandated, absolute)

- **Never hand-roll solver loops or scoring** — not even partially or temporarily.
  Candidate implementations are generated SolverForge models only (`solverforge new
  <name> --shell cli --skip-git`; generators extend it). Search runs through
  `SolverManager`/`solverforge::analyze`.
- HiGHS is used only through its own API for validation, bounds and restricted repair.
  The judge (`crates/validation`) recounts business rules and never calls a score
  function; a validator error is `Unknown`, never `Pass`.
- Rust owns logic and persistence; QML owns presentation; C++ is confined to
  `apps/studio/cpp/` bridges. No Python, no PyO3, no WebEngine.
- Studio owns its engine (`engine/`).
  Fix engine behavior at the source; never add a layer that repairs its output.
  Never recreate the stock models.
- Each harness owns its permissions, isolation and approvals. Studio adds no grants, prompts or
  caller-based refusals; path, revision and resource checks are not permissions.

## Layout

- `apps/studio/` — desktop (CXX-Qt bridge in `src/bridge.rs`, QML in `qml/`, theme
  singleton `Theme.qml`; bundled fonts registered in `src/fonts.rs` before QML load).
- `crates/service/` — per-user project service: SQLite (`store.rs`), content-addressed
  artifacts, command dispatch, event journal, IPC (`ipc/unix.rs` | `ipc/windows.rs`).
- `crates/project/` — typed IDs, revisions, candidates (`Candidate::signature` is a
  SHA-256 over serialized JSON, pins included).
- `crates/validation/` — independent judge, decision mapping, `studio-check` worker
  binary (the real HiGHS+SolverForge inspector the service spawns).
- `samples/van-loading/optimizer/` — CLI-generated SolverForge model. Only edit inside
  the managed blocks the generators own; never rewrite `@solverforge:begin/end` by hand.
  Verify with `(cd samples/van-loading/optimizer && solverforge check)`.
- `engine/` — independent Cargo workspace: `app/`, `host/`, `models/`, `testkit/`.
  Build from source; package tracked sources for custom model builds.
- `workers/highs/` — owned HiGHS wrapper over `highs-sys` (discover mode, pinned 1.12.0,
  32-bit HighsInt verified at job creation).
- `evidence/` — per-revision/case proof (gitignored); `dist/` — package output.

## Conventions

- Conventional commits, why-focused bodies; gates run once on the final tree of a
  series, not per commit.
- Only write operations carry idempotency receipts; reads (`service.handshake`,
  `project.list`, `artifact.get`, `conversation.current`, `events.replay`,
  `dispatch.*`) answer current state.
- Service identity is a build-time source digest (`crates/service/build.rs`); the
  desktop replaces a mismatched running service before opening a project.
- Errors as typed `ServiceError { code, message }`; csemver lock updaters must cover
  every workspace member (one `[[bumpFiles]]` block per crate in `csemver.toml`).

## Pitfalls

- After changing bridge qproperties, an incremental CXX-Qt build can crash at launch
  (`QMetaObject::methodOffset`): `cargo clean -p studio` and rebuild.
- `qmltest` cannot start on a displayless host here (the system Qt's offscreen QPA
  dies with a Gtk "cannot open display"): run `make check` under
  `xvfb-run -a -s "-screen 0 1280x900x24"`.
- `current_exe().with_file_name(x)` drops `.exe` on Windows — use `set_extension`.
- The Windows Qt has no zstd: rcc runs with `--no-zstd` (see `make windows` wrapper).
- Wine is a launch/IPC check only: canvas repaints stall under Wine's D3D→GL while the
  event loop works. Don't treat a frozen Wine canvas as an app bug.
- A refused second Unix-socket bind leaves a silent probe connection in the live
  listener's queue; the accept loop closes idle connections on purpose.
- Windows `canonicalize` returns verbatim `\\?\` paths, and `Path::join` against a
  verbatim base resolves `..` lexically — a component-based escape check never sees
  the parent ref. Keep paths plain until the guard that judges them (see `commands.rs`).
- Forgejo CI shares this disk with dind runners — never launch the heavy SolverForge
  gate while a Forgejo job is running.
- Never bare-push to the local Forgejo remote (browser OAuth prompt); use the operate-local-forgejo
  skill's `push-branch.sh`.

## Release verification

On one commit:

- `make check` passes, Linux CI is green on both forges, and GitHub's native Windows build, MSI and installed Windows checks pass. Forgejo Windows is optional.
- Linux: an installable bundle. Windows: MSI and portable ZIP, signed through a free signing path, with verification documented. Each contains the Qt plugins, renderer assets, fonts, HiGHS, the engine, workers, notices and checksums.
- Update and rollback are tested on a copied database. A failed migration leaves the user's files untouched.

Prove each item by building and running the installed software locally on Linux and on GitHub's native Windows runner for Windows. Never wait for the local Windows runner to release.

- A fresh profile opens the sample project. The seeded fault is found even though the benchmark optimum agrees. The fault is corrected, and the source and judge hashes of the trusted side are unchanged.
- A practitioner project in its own toolchain is inspected, run, tested with another assignment and corrected without the user reading Rust. Both a complete mapping and an honest partial mapping are shown.
- An optimizer is built from a user project, changed as reviewed source, checked against its parent and compared in an experiment under a budget, with search measurements.
- Equivalent desktop, Hermes and Pi operations produce the same records, checks and history.
- Check model inspection and execution from chat. Keep Studio sessions out of unrelated Hermes history and leave the profile unchanged.
- Studio connects to a gateway by address. Killing the client, switching profiles, dropping the connection, declining a tool and reopening lose no work, duplicate no write and never switch gateways.
- Every scientific surface supports selection, keyboard access, direct edits where meaningful and a link to its source, within the speed limits, on Linux and Windows.
- The exported optimizer builds and runs from its own README without Studio, the conversation or a model-provider account. It rejects an invalid plan, reproduces a known result, and its new results are checked back in Studio.

Every claim of done names the commit, the command and its output. A screenshot cannot certify an objective; a solver status cannot certify a business rule.
