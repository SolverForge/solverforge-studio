#!/usr/bin/env bash
# Never ship local optimizer builds or editor state.
set -euo pipefail
dest=${1:?Supply the installed samples directory}/van-loading
while IFS= read -r file; do
    mkdir -p "$(dirname "$dest/$file")"
    cp "samples/van-loading/$file" "$dest/$file"
done < packaging/sample-files.txt
