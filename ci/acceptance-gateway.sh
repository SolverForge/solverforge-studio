#!/usr/bin/env bash
# Build with the normal Cargo cache, then run only the test binaries in a private session.
set -euo pipefail
fail() { echo "acceptance-gateway: $*" >&2; exit 1; }
[[ $OSTYPE == linux* ]] || fail 'Linux is required'
for tool in ip jq dbus-run-session gnome-keyring-daemon secret-tool "${HERMES_CLI:-hermes}"; do
    command -v "$tool" >/dev/null || fail "missing $tool"
done
ip -4 route get 1.1.1.1 | grep -Eq ' src [1-9][0-9]*\.' || fail 'a non-loopback IPv4 route is required'
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
cargo test --locked --no-run --message-format=json-render-diagnostics -p studio-agent -p studio \
    --lib --bins --test remote_gateway | jq -r 'select(.profile.test and .executable) | [.target.name,.executable] | @tsv' > "$root/tests"
mkdir -m 700 "$root/runtime" "$root/home"
cli=$(command -v "${HERMES_CLI:-hermes}")
env -i HOME="$root/home" HERMES_HOME="$root/home/.hermes" TMPDIR="$root" PATH="${cli%/*}:$PATH" \
    HERMES_INSTALL_STATE_DIR="$root/install-state" \
    XDG_RUNTIME_DIR="$root/runtime" LD_LIBRARY_PATH="${LD_LIBRARY_PATH:-}" \
    HERMES_CLI="$cli" \
    dbus-run-session -- bash -eu -o pipefail -c '
    cd "$HOME"
    test_bin() { awk -v name="$1" '\''$1 == name {print $2; found=1} END {exit !found}'\'' "$TMPDIR/tests"; }
    printf "%s" studio-test | gnome-keyring-daemon --unlock --components=secrets >/dev/null
    printf "%s" probe | secret-tool store --label=studio-test studio probe || {
        echo "Private Secret Service must be unlocked" >&2; exit 1;
    }
    export STUDIO_TEST_PRIVATE_WALLET=1
    "$(test_bin studio_agent)" --ignored --test-threads 1 fake::remote::
    "$(test_bin remote_gateway)" --ignored --test-threads 1
    export STUDIO_TEST_SKILL=studio-image-fixture
    mkdir -p "$HERMES_HOME/skills/$STUDIO_TEST_SKILL"
    printf "%s\n" --- "name: $STUDIO_TEST_SKILL" "description: Describe the supplied test image." --- "Describe the attached image." > "$HERMES_HOME/skills/$STUDIO_TEST_SKILL/SKILL.md"
    printf "webapp:\n  enabled: true\n" > "$HERMES_HOME/config.yaml"
    "$(test_bin studio)" --ignored live_skill_with_image
'
