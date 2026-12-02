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
cc -std=c11 -Wall -Wextra -Werror -O2 -I"$work" -I/usr/include/libdrm \
    tools/drm-lab/dmabuf_client.c tools/drm-lab/dmabuf_server.c "$work/linux-dmabuf-protocol.c" \
    $(pkg-config --cflags --libs wayland-client wayland-server) -o "$stage/dmabuf"
ldd "$stage/dmabuf" > "$out/dmabuf-ldd.txt"
if grep -q 'not found' "$out/dmabuf-ldd.txt"; then exit 1; fi
while read -r path; do cp -L --parents "$path" "$stage"; done < <(awk '{for(i=1;i<=NF;i++)if($i~/^\//){print $i;break}}' "$out/dmabuf-ldd.txt")
dpkg-query -W libwayland-dev wayland-protocols >> "$out/versions.txt"
sha256sum "$protocol" > "$out/dmabuf-protocol.sha256"
