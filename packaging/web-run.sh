#!/usr/bin/env bash
# One private workspace. Never give Pi a host directory or a runtime socket.
set -euo pipefail
runtime=${CONTAINER_RUNTIME:-docker}
image=localhost/studio-web:local
ref=$(dirname -- "${BASH_SOURCE[0]}")/image.ref
if [[ -f $ref ]]; then
    read -r image < "$ref"
    [[ $image =~ ^localhost/studio-web:[0-9]+\.[0-9]+\.[0-9]+$ ]] || exit 1
fi
state=${XDG_STATE_HOME:-$HOME/.local/state}/solverforge-studio-web
volume=${STUDIO_WEB_VOLUME:-solverforge-studio-web}
[[ $volume =~ ^[a-zA-Z0-9][a-zA-Z0-9_.-]+$ ]] || { echo 'Expected a named volume' >&2; exit 1; }
umask 077
mkdir -p "$state"
chmod 700 "$state"
owner=$state/owner
if [[ ! -e $owner ]]; then
    tmp=$(mktemp "$state/owner.XXXXXXXX")
    trap 'rm -f "$tmp"' EXIT
    openssl rand -hex -out "$tmp" 32
    # Non-root processes in a user namespace must read the single mounted file.
    chmod 444 "$tmp"
    ln "$tmp" "$owner"
    rm -f "$tmp"
    trap - EXIT
fi
[[ -f $owner && ! -L $owner ]] || exit 1
printf 'Open http://127.0.0.1:8087/ · user studio · password file %s\n' "$owner"
exec "$runtime" run --rm --name "$volume" --read-only --pids-limit=64 \
    --tmpfs /tmp:rw,nosuid,nodev,size=512m --cap-drop=ALL --security-opt=no-new-privileges \
    -p 127.0.0.1:8087:8080 -v "$owner:/run/secrets/studio-owner:ro" -v "$volume:/data" \
    "$image"
