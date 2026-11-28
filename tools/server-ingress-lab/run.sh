#!/usr/bin/env bash
set -euo pipefail
out=$(realpath -m "$1")
mkdir -p "$out"
runtime=$(mktemp -d)
chmod 0700 "$runtime"
server=
cleanup() {
    if [[ -n "$server" ]]; then kill "$server" 2>/dev/null || true; wait "$server" 2>/dev/null || true; fi
    rm -rf -- "$runtime"
}
trap cleanup EXIT
unset DISPLAY WAYLAND_SOCKET WAYLAND_DEBUG SUPRA_LAB_CAPTURE_SCRIPT
export XDG_RUNTIME_DIR="$runtime" WAYLAND_DISPLAY=supra-ingress
protocol="$(pkg-config --variable=pkgdatadir wayland-protocols)/stable/xdg-shell/xdg-shell.xml"
wayland-scanner client-header "$protocol" "$runtime/xdg-shell-client-protocol.h"
wayland-scanner server-header "$protocol" "$runtime/xdg-shell-server-protocol.h"
wayland-scanner private-code "$protocol" "$runtime/xdg-shell-protocol.c"
cc -std=c11 -Wall -Wextra -Werror -I"$runtime" tools/nested-output-lab/client.c "$runtime/xdg-shell-protocol.c" \
    $(pkg-config --cflags --libs wayland-client) -o "$runtime/client"
cc -std=c11 -Wall -Wextra -Werror -I"$runtime" tools/server-ingress-lab/server.c "$runtime/xdg-shell-protocol.c" \
    $(pkg-config --cflags --libs wayland-server) -o "$runtime/server"
dpkg-query -W libwayland-dev wayland-protocols > "$out/versions.txt"
cargo build --locked -p supra-lab
timeout --kill-after=3 60 target/debug/supra-lab --server-ingress "$runtime/server" "$out" \
    > "$out/server-renderer.log" 2> "$out/server.log" &
server=$!
for _ in $(seq 1 100); do
    kill -0 "$server"
    [[ -S "$runtime/$WAYLAND_DISPLAY" ]] && break
    sleep 0.1
done
test -S "$runtime/$WAYLAND_DISPLAY"
timeout --kill-after=3 30 python3 tools/server-ingress-lab/harness.py client "$runtime/client" "$out"
wait "$server"
server=
python3 tools/server-ingress-lab/harness.py verify "$out"
