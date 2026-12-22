#!/usr/bin/env bash
set -euo pipefail
notes() { awk -v version="$1" -f ci/release/notes.awk; }
sections='## [1.0.10](https://example.org/compare) (date)
other
## [1.0.1](https://example.org/compare) (date)
linked
## 1.0.0 (date)
plain'
[[ $(notes 1.0.1 <<<"$sections") == linked ]]
[[ $(notes 1.0.0 <<<"$sections") == plain ]]
for invalid in '## 1.0.1-rc.1' '## [1.0.10](url)' '## 1.0.1\n\n### Fixes' '## 1.0.1\na\n## 1.0.1\nb'; do
    if printf '%b\n' "$invalid" | notes 1.0.1 >/dev/null 2>&1; then exit 1; fi
done
