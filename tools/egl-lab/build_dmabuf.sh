#!/usr/bin/env bash
# Only a private initramfs closure from installed CI packages.
set -Eeuo pipefail
stage=$1
out=$2
cc -std=c11 -Wall -Wextra -Werror -O2 -I/usr/include/libdrm tools/egl-lab/dmabuf.c $(pkg-config --cflags --libs egl glesv2) -o "$stage/egl-dmabuf"
mkdir -p "$stage"/{tmp,usr/share/glvnd/egl_vendor.d}
triplet=$(cc -dumpmachine)
driver="/usr/lib/$triplet/dri/swrast_dri.so"
vendor="/usr/lib/$triplet/libEGL_mesa.so.0"
test -f "$driver" && test -f "$vendor"
cp -L --parents "$driver" "$vendor" "$stage"
cp /usr/share/glvnd/egl_vendor.d/50_mesa.json "$stage/usr/share/glvnd/egl_vendor.d/"
for binary in "$stage/egl-dmabuf" "$driver" "$vendor"; do
    ldd "$binary"
done > "$out/egl-native-closure.txt"
if grep -q 'not found' "$out/egl-native-closure.txt"; then exit 1; fi
while read -r path; do cp -L --parents "$path" "$stage"; done < <(awk '{for(i=1;i<=NF;i++)if($i~/^\//){print $i;break}}' "$out/egl-native-closure.txt"|sort -u)
dpkg-query -W libegl-dev libgles-dev libgl1-mesa-dri libegl-mesa0 >> "$out/versions.txt"
