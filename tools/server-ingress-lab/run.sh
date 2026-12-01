#!/usr/bin/env bash
set -euo pipefail
out=$(realpath -m "$1")
mkdir -p "$out"
runtime=$(mktemp -d)
chmod 0700 "$runtime"
server=
weston_pid=
mode=${2:-ingress}
case "$mode" in ingress|integrated|lifecycle|multi|multi-host|pointer) ;; *) exit 1 ;; esac
cleanup() {
    if [[ -n "$server" ]]; then kill "$server" 2>/dev/null || true; wait "$server" 2>/dev/null || true; fi
    if [[ -n "$weston_pid" ]]; then kill "$weston_pid" 2>/dev/null || true; wait "$weston_pid" 2>/dev/null || true; fi
    rm -rf -- "$runtime"
}
trap cleanup EXIT
unset DISPLAY WAYLAND_SOCKET WAYLAND_DEBUG SUPRA_LAB_CAPTURE_SCRIPT SUPRA_SERVER_OUTPUT_HELPER SUPRA_SERVER_CAPTURE SUPRA_SERVER_LIFECYCLE SUPRA_SERVER_MULTI SUPRA_HOST_FRAME_COUNT SUPRA_SERVER_POINTER
if [[ "$mode" = lifecycle ]]; then export SUPRA_SERVER_LIFECYCLE=1; fi
if [[ "$mode" = multi || "$mode" = multi-host || "$mode" = pointer ]]; then export SUPRA_SERVER_MULTI=1; fi
if [[ "$mode" = pointer ]]; then export SUPRA_SERVER_POINTER=1; fi
export XDG_RUNTIME_DIR="$runtime" WAYLAND_DISPLAY=supra-ingress
protocol="$(pkg-config --variable=pkgdatadir wayland-protocols)/stable/xdg-shell/xdg-shell.xml"
wayland-scanner client-header "$protocol" "$runtime/xdg-shell-client-protocol.h"
wayland-scanner server-header "$protocol" "$runtime/xdg-shell-server-protocol.h"
wayland-scanner private-code "$protocol" "$runtime/xdg-shell-protocol.c"
cc -std=c11 -Wall -Wextra -Werror -I"$runtime" tools/nested-output-lab/client.c "$runtime/xdg-shell-protocol.c" \
    $(pkg-config --cflags --libs wayland-client) -o "$runtime/client"
cc -std=c11 -Wall -Wextra -Werror -I"$runtime" tools/server-ingress-lab/server.c tools/server-ingress-lab/pointer_lab.c "$runtime/xdg-shell-protocol.c" \
    $(pkg-config --cflags --libs wayland-server) -o "$runtime/server"
dpkg-query -W libwayland-dev wayland-protocols > "$out/versions.txt"
if [[ "$mode" = integrated || "$mode" = multi-host ]]; then
    export SUPRA_SERVER_OUTPUT_HELPER="$runtime/client"
    export SUPRA_SERVER_CAPTURE="$(realpath tools/nested-output-lab/capture.sh)"
    weston --backend=headless-backend.so --use-pixman --socket=supra-optical-output \
        --width=800 --height=600 --idle-time=0 --no-config --debug --log="$out/weston.log" &
    weston_pid=$!
    for _ in $(seq 1 100); do
        kill -0 "$weston_pid"
        [[ -S "$runtime/supra-optical-output" ]] && break
        sleep 0.1
    done
    test -S "$runtime/supra-optical-output"
fi
cargo build --locked -p supra-lab
timeout --kill-after=3 90 target/debug/supra-lab --server-ingress "$runtime/server" "$out" \
    > "$out/server-renderer.log" 2> "$out/server.log" &
server=$!
for _ in $(seq 1 100); do
    kill -0 "$server"
    [[ -S "$runtime/$WAYLAND_DISPLAY" ]] && break
    sleep 0.1
done
test -S "$runtime/$WAYLAND_DISPLAY"
harness=tools/server-ingress-lab/harness.py
if [[ "$mode" = multi || "$mode" = multi-host || "$mode" = pointer ]]; then harness=tools/server-ingress-lab/multi_harness.py; fi
timeout --kill-after=3 60 python3 "$harness" client "$runtime/client" "$out"
wait "$server"
server=
python3 "$harness" verify "$out"
if [[ "$mode" = integrated ]]; then
    kill -0 "$weston_pid"
    /usr/bin/python3 tools/server-ingress-lab/integrated_evidence.py "$out"
elif [[ "$mode" = multi-host ]]; then
    kill -0 "$weston_pid"
    /usr/bin/python3 tools/server-ingress-lab/multi_host_evidence.py "$out"
fi
