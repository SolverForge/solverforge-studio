#!/usr/bin/env bash
# Copy only the pinned workspace. Never redistribute a developer's target directory.
set -euo pipefail
dest=${1:?Supply the installed Workbench directory}
mkdir -p "$dest"
git archive HEAD:workers/workbench/engine | tar -xf - -C "$dest"
bash ci/installed-host.sh "$dest"
