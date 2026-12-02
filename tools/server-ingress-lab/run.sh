#!/usr/bin/env bash
set -euo pipefail
out=$(realpath -m "$1")
mkdir -p "$out"
runtime=$(mktemp -d)
chmod 0700 "$runtime"
server=
weston_pid=
mode=${2:-ingress}
case "$mode" in ingress|integrated|lifecycle|multi|multi-host|pointer|keyboard|seat|reconnect|reconnect-seat|multisurface|shared-shm|multisurface-seat|async-buffers|retained-shm) ;; *) exit 1 ;; esac
cleanup() {
    if [[ -n "$server" ]]; then kill "$server" 2>/dev/null || true; wait "$server" 2>/dev/null || true; fi
    if [[ -n "$weston_pid" ]]; then kill "$weston_pid" 2>/dev/null || true; wait "$weston_pid" 2>/dev/null || true; fi
    rm -rf -- "$runtime"
}
trap cleanup EXIT
unset DISPLAY WAYLAND_SOCKET WAYLAND_DEBUG SUPRA_LAB_CAPTURE_SCRIPT SUPRA_SERVER_OUTPUT_HELPER SUPRA_SERVER_CAPTURE SUPRA_SERVER_LIFECYCLE SUPRA_SERVER_MULTI SUPRA_HOST_FRAME_COUNT SUPRA_SERVER_POINTER SUPRA_SERVER_KEYBOARD SUPRA_SERVER_RECONNECT SUPRA_SERVER_RECONNECT_SEAT SUPRA_SERVER_MULTISURFACE SUPRA_SERVER_SHARED_SHM SUPRA_SERVER_MULTISURFACE_SEAT SUPRA_SERVER_ASYNC_BUFFERS SUPRA_SERVER_RETAINED_SHM
if [[ "$mode" = lifecycle ]]; then export SUPRA_SERVER_LIFECYCLE=1; fi
if [[ "$mode" = multisurface || "$mode" = shared-shm || "$mode" = multisurface-seat || "$mode" = async-buffers ]]; then export SUPRA_SERVER_MULTISURFACE=1; fi
if [[ "$mode" = async-buffers ]]; then export SUPRA_SERVER_ASYNC_BUFFERS=1; fi
if [[ "$mode" = retained-shm ]]; then
    pkg-config --atleast-version=1.24.0 wayland-server
    export SUPRA_SERVER_MULTISURFACE=1 SUPRA_SERVER_ASYNC_BUFFERS=1 SUPRA_SERVER_RETAINED_SHM=1
fi
if [[ "$mode" = multisurface-seat ]]; then export SUPRA_SERVER_MULTISURFACE_SEAT=1 SUPRA_SERVER_POINTER=1; fi
if [[ "$mode" = shared-shm ]]; then export SUPRA_SERVER_SHARED_SHM=1; fi
if [[ "$mode" = reconnect || "$mode" = reconnect-seat ]]; then export SUPRA_SERVER_MULTI=1 SUPRA_SERVER_RECONNECT=1; fi
if [[ "$mode" = reconnect-seat ]]; then export SUPRA_SERVER_RECONNECT_SEAT=1; fi
if [[ "$mode" = multi || "$mode" = multi-host || "$mode" = pointer || "$mode" = keyboard || "$mode" = seat ]]; then export SUPRA_SERVER_MULTI=1; fi
if [[ "$mode" = pointer || "$mode" = seat || "$mode" = reconnect-seat ]]; then export SUPRA_SERVER_POINTER=1; fi
client_extra=()
server_extra=()
xkb_flags=()
if [[ "$mode" = keyboard || "$mode" = seat || "$mode" = reconnect-seat || "$mode" = multisurface-seat ]]; then
    export SUPRA_SERVER_KEYBOARD=1
    client_extra=(-DSUPRA_KEYBOARD_LAB tools/nested-output-lab/keyboard_client.c)
    server_extra=(-DSUPRA_KEYBOARD_LAB tools/server-ingress-lab/keyboard_lab.c)
    read -r -a xkb_flags <<< "$(pkg-config --cflags --libs xkbcommon)"
fi
if [[ "$mode" = retained-shm ]]; then server_extra+=(-DSUPRA_RETAINED_SHM); fi
export XDG_RUNTIME_DIR="$runtime" WAYLAND_DISPLAY=supra-ingress
protocol="$(pkg-config --variable=pkgdatadir wayland-protocols)/stable/xdg-shell/xdg-shell.xml"
wayland-scanner client-header "$protocol" "$runtime/xdg-shell-client-protocol.h"
wayland-scanner server-header "$protocol" "$runtime/xdg-shell-server-protocol.h"
wayland-scanner private-code "$protocol" "$runtime/xdg-shell-protocol.c"
cc -std=c11 -Wall -Wextra -Werror -I"$runtime" tools/nested-output-lab/client.c "${client_extra[@]}" "$runtime/xdg-shell-protocol.c" \
    $(pkg-config --cflags --libs wayland-client) "${xkb_flags[@]}" -o "$runtime/client"
cc -std=c11 -Wall -Wextra -Werror -I"$runtime" tools/server-ingress-lab/server.c tools/server-ingress-lab/pointer_lab.c tools/server-ingress-lab/seat_lab.c "${server_extra[@]}" "$runtime/xdg-shell-protocol.c" \
    $(pkg-config --cflags --libs wayland-server) "${xkb_flags[@]}" -o "$runtime/server"
dpkg-query -W libwayland-dev wayland-protocols > "$out/versions.txt"
if [[ "$mode" = keyboard || "$mode" = seat || "$mode" = reconnect-seat || "$mode" = multisurface-seat ]]; then
    dpkg-query -W libxkbcommon-dev libxkbcommon0 xkb-data >> "$out/versions.txt"
    sha256sum /usr/share/doc/libxkbcommon0/copyright /usr/share/doc/xkb-data/copyright > "$out/xkb-notices.sha256"
fi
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
if [[ "$mode" = multi || "$mode" = multi-host || "$mode" = pointer || "$mode" = keyboard || "$mode" = seat ]]; then harness=tools/server-ingress-lab/multi_harness.py; fi
if [[ "$mode" = reconnect || "$mode" = reconnect-seat ]]; then harness=tools/server-ingress-lab/reconnect_harness.py; fi
if [[ "$mode" = multisurface || "$mode" = shared-shm || "$mode" = multisurface-seat || "$mode" = async-buffers || "$mode" = retained-shm ]]; then harness=tools/server-ingress-lab/multisurface_harness.py; fi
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
