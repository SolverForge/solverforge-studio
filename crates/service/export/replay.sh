#!/bin/sh
# Run from the exported workspace. No Studio installation or project is needed.
set -eu
sha256sum --strict -c SHA256SUMS
cargo build --locked
cargo test --locked --workspace
work=$(mktemp -d "${TMPDIR:-/tmp}/dispatch.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
solve() { cargo run --quiet --locked -p dispatch --bin dispatch -- solve "$@"; }
check() { cargo run --quiet --locked -p dispatch-check -- "$@"; }
solve > "$work/fresh.json"
check < "$work/fresh.json" > "$work/fresh.check"
check < known.json > "$work/known.check"
expected=$(sha256sum < "$work/known.check")
actual=$(sha256sum < "$work/fresh.check")
if [ "$expected" != "$actual" ]; then
    printf '%s\n' 'The checked plan differs from the saved result.' >&2
    exit 1
fi
cat "$work/fresh.check"
solve --pin-c101 > "$work/pinned.json"
check --pin-c101 < "$work/pinned.json"
if check < overloaded.json > "$work/rejection"; then
    printf '%s\n' 'The checker accepted the overloaded plan.' >&2
    exit 1
fi
grep -F 'van-3: 101 > 100 crates' "$work/rejection"
sha256sum --strict --quiet -c SHA256SUMS
printf '%s\n' 'Verified: fresh and saved plans agree, pinned plan passed, overload rejected.'
