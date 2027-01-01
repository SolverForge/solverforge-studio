#!/usr/bin/env bash
# Exercise the Linux worker entry point independently of the desktop user bus.
# Build with: make build. Run with: bash ci/container-worker.sh
set -euo pipefail
service=$(realpath "${1:-target/debug/studio-service}")
engine=$(realpath "${2:-target/workbench/workbench-testkit}")
test -x "$service" && test -x "$engine" || exit 1
image=docker.io/library/debian:trixie-slim@sha256:110eb7328fd5fe79e6ffe98b9049db1d444f645f6978f5b3575aefdf998d4dea

# Podman's systemd mode delegates the container's own cgroup namespace.
# Do not share the host bus, host cgroup tree or container runtime socket.
result=$(podman run --rm --systemd=always --cgroupns=private --user=1000:1000 \
    --network=none --cap-drop=all --security-opt=no-new-privileges \
    -v "$service:/studio-service:ro" -v "$engine:/engine:ro" "$image" sh -ec '
    cd /sys/fs/cgroup
    mkdir supervisor job
    echo $$ >supervisor/cgroup.procs
    echo +pids >cgroup.subtree_control
    cpu=$(awk "/^Cpus_allowed_list:/{print \$2}" /proc/self/status | cut -d, -f1 | cut -d- -f1)
    worker() {
        # A subshell inherits $$ from the supervisor. Writing zero moves the caller.
        echo 0 >job/cgroup.procs
        exec /studio-service --engine-scope "$$" "$cpu" 512 /engine
    }
    echo 63 >job/pids.max
    if error=$(worker </dev/null 2>&1); then exit 1; fi
    test "$error" = "TasksMax was not enforced" || { echo "$error" >&2; exit 1; }
    echo 64 >job/pids.max
    echo "{\"command\":\"demo\",\"model\":\"toy\"}" >/tmp/request
    (worker </tmp/request)
    # Keep a second real worker waiting for input. Inspect the engine after
    # exec, not the launcher, and cancel it by the same PID the parent owns.
    mkfifo /tmp/control
    exec 3<>/tmp/control
    worker <&3 3>&- 2>/tmp/diagnostic &
    pid=$!
    attempts=100
    until test "$(readlink /proc/$pid/exe)" = /engine; do
        attempts=$((attempts - 1))
        test "$attempts" -gt 0 || exit 1
        sleep .02
    done
    grep -qx ready /tmp/diagnostic
    grep -Eq "^Cpus_allowed_list:[[:space:]]+$cpu$" /proc/$pid/status
    grep -Eq "^Max address space +536870912 +536870912 +bytes" /proc/$pid/limits
    grep -qx "$pid" job/cgroup.procs
    kill -KILL "$pid"
    status=0
    wait "$pid" 2>/dev/null || status=$?
    test "$status" = 137
    test ! -e /proc/$pid
    read -r tasks <job/pids.current
    test "$tasks" = 0
')
jq -es 'last | .id == "WEEK" and (.plan.shifts | length == 6)' <<<"$result" >/dev/null
printf '%s\n' 'PASS: refused wrong task limit, loaded WEEK, verified CPU and memory, cancelled and reaped worker'
