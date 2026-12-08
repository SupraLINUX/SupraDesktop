#!/usr/bin/env bash
set -Eeuo pipefail
stage=$1
work=$2
out=$3
protocol_dir=$(pkg-config --variable=pkgdatadir wayland-protocols)
protocol="$protocol_dir/unstable/linux-dmabuf/linux-dmabuf-unstable-v1.xml"
if [[ ! -f "$protocol" ]]; then protocol="$protocol_dir/stable/linux-dmabuf/linux-dmabuf-v1.xml"; fi
test -f "$protocol"
wayland-scanner client-header "$protocol" "$work/linux-dmabuf-client.h"
wayland-scanner server-header "$protocol" "$work/linux-dmabuf-server.h"
wayland-scanner private-code "$protocol" "$work/linux-dmabuf-protocol.c"
xdg="$protocol_dir/stable/xdg-shell/xdg-shell.xml"
wayland-scanner client-header "$xdg" "$work/xdg-shell-client.h"
wayland-scanner server-header "$xdg" "$work/xdg-shell-server.h"
wayland-scanner private-code "$xdg" "$work/xdg-shell-protocol.c"
syncobj="$protocol_dir/staging/linux-drm-syncobj/linux-drm-syncobj-v1.xml"
test -f "$syncobj"
wayland-scanner client-header "$syncobj" "$work/linux-drm-syncobj-client.h"
wayland-scanner server-header "$syncobj" "$work/linux-drm-syncobj-server.h"
wayland-scanner private-code "$syncobj" "$work/linux-drm-syncobj-protocol.c"
cc -std=c11 -Wall -Wextra -Werror -O2 -I"$work" -I/usr/include/libdrm \
    tools/drm-lab/dmabuf_client.c tools/drm-lab/dmabuf_server.c "$work/linux-dmabuf-protocol.c" "$work/xdg-shell-protocol.c" "$work/linux-drm-syncobj-protocol.c" \
    $(pkg-config --cflags --libs wayland-client wayland-server) -o "$stage/dmabuf"
ldd "$stage/dmabuf" > "$out/dmabuf-ldd.txt"
if grep -q 'not found' "$out/dmabuf-ldd.txt"; then exit 1; fi
while read -r path; do cp -L --parents "$path" "$stage"; done < <(awk '{for(i=1;i<=NF;i++)if($i~/^\//){print $i;break}}' "$out/dmabuf-ldd.txt")
dpkg-query -W libwayland-dev wayland-protocols >> "$out/versions.txt"
sha256sum "$protocol" > "$out/dmabuf-protocol.sha256"

# Build the original safe-Rust workspace binary; copy its actual runtime closure.
cargo build --locked -p supra-lab
install -m 0755 target/debug/supra-lab "$stage/supra-lab"
ldd "$stage/supra-lab" > "$out/dmabuf-rust-ldd.txt"
if grep -q 'not found' "$out/dmabuf-rust-ldd.txt"; then exit 1; fi
while read -r path; do cp -L --parents "$path" "$stage"; done < <(awk '{for(i=1;i<=NF;i++)if($i~/^\//){print $i;break}}' "$out/dmabuf-rust-ldd.txt")
rustc --version >> "$out/versions.txt"
sha256sum "$xdg" >> "$out/dmabuf-protocol.sha256"

sha256sum "$syncobj" >> "$out/dmabuf-protocol.sha256"
