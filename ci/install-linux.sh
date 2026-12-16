#!/usr/bin/env bash
set -euo pipefail
installer=${1:?Supply the extracted install.sh}
sandbox=$(mktemp -d)
export HOME="$sandbox/test user" XDG_DATA_HOME="$sandbox/menu"
base=$HOME/.local/opt/solverforge-studio
app=$base/current/bin/studio
entry=$XDG_DATA_HOME/applications/ai.solverforge.studio.desktop
"$installer"
grep -Fx "Exec=\"$app\"" "$entry"
test -s "$XDG_DATA_HOME/icons/hicolor/256x256/apps/ai.solverforge.studio.png"
first=$(readlink "$base/current")
"$installer"
second=$(readlink "$base/current")
test "$first" != "$second"
"$base/current/install.sh" rollback
test "$(readlink "$base/current")" = "$first"
test "$(readlink "$base/previous")" = "$second"
# Reject an incomplete optional runtime before switching the active build.
if "$installer" install --routing "$app" "$sandbox/missing" 2>"$sandbox/refusal"; then exit 1; fi
test "$(readlink "$base/current")" = "$first"
mkdir "$sandbox/broken"
cp "$installer" "$sandbox/broken/install.sh"
if "$sandbox/broken/install.sh" 2>"$sandbox/refusal"; then exit 1; fi
test "$(readlink "$base/current")" = "$first"
bash ci/launch.sh "$app"
