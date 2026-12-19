# engine — Studio's model engine

Studio source. Change it like any other Studio code.

What lives here:

- `host/` — the model host the service drives (catalog, solve, evaluate,
  view, roads, telemetry);
- `app/` — the `solverforge-workbench` CLI wrapper;
- `models/` — the four stock SolverForge models;
- `testkit/` — the test model the dataset and profile tests run on;
- `Cargo.toml` / `Cargo.lock` — the workspace the packaged tree ships, pinned
  to `solverforge =0.32.2`, the pins Studio builds with.

Its models remain SolverForge models: search runs through `SolverManager`,
scoring is incremental, and new models are generated with `solverforge
new`/`generate`. Never hand-roll solver loops or scoring.
