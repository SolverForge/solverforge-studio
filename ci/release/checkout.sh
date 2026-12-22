#!/usr/bin/env bash
set -euo pipefail
[[ $CANDIDATE =~ ^[0-9a-f]{40}$ ]]
git merge-base --is-ancestor "$CANDIDATE" HEAD
git checkout --detach "$CANDIDATE"
test "$(git rev-parse HEAD)" = "$CANDIDATE"
