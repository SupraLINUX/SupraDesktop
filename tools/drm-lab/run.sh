#!/usr/bin/env bash
set -Eeuo pipefail
out=$(realpath -m "$1")
mkdir -p "$out"
mode=${2:-capability}
case "$mode" in capability|dmabuf|egl-dmabuf|egl-lease) ;; *) exit 1;; esac
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
if [[ ! -c /dev/kvm ]]; then
    printf 'BLOCKED: /dev/kvm unavailable\n' | tee "$out/host-status.txt"
    exit 1
fi
sudo setfacl -m "u:$(id -un):rw" /dev/kvm
kernel=$(find /boot -maxdepth 1 -name 'vmlinuz-*-generic' -type f | sort -V | tail -n 1)
test -n "$kernel"
version=${kernel##*/vmlinuz-}
printf '%s\n' "$version" > "$out/guest-kernel.txt"
qemu-system-x86_64 --version > "$out/qemu-version.txt"
dpkg-query -W libdrm-dev busybox-static linux-image-virtual > "$out/versions.txt"
stage="$work/root"
mkdir -p "$stage"/{dev,proc,sys,bin,modules}
install -m 0755 "$(command -v busybox)" "$stage/bin/busybox"
for cmd in sh mount insmod uname sync poweroff sleep; do ln -s busybox "$stage/bin/$cmd"; done
install -m 0755 tools/drm-lab/init.sh "$stage/init"
cc -std=c11 -Wall -Wextra -Werror -O2 -static -I/usr/include/libdrm tools/drm-lab/probe.c -o "$stage/probe"
if [[ "$mode" = dmabuf ]]; then
    bash tools/drm-lab/build_dmabuf.sh "$stage" "$work" "$out"
elif [[ "$mode" = egl-dmabuf || "$mode" = egl-lease ]]; then
    bash tools/egl-lab/build_dmabuf.sh "$stage" "$out"
    if [[ "$mode" = egl-lease ]]; then
        bash tools/drm-lab/build_dmabuf.sh "$stage" "$work" "$out"
        touch "$stage/egl-lease-mode"
    fi
fi
declare -A copied=()
: > "$stage/modules.list"
for module in virtio_pci virtio_gpu; do
    modprobe -S "$version" --show-depends "$module" > "$work/$module.deps"
    while read -r kind path rest; do
        [[ "$kind" = insmod ]] || continue
        test -z "$rest"
        if [[ -v "copied[$path]" ]]; then continue; fi
        copied["$path"]=1
        name=$(basename "$path")
        case "$name" in
            *.zst) name=${name%.zst}; zstd -dc "$path" > "$stage/modules/$name";;
            *.xz) name=${name%.xz}; xz -dc "$path" > "$stage/modules/$name";;
            *.gz) name=${name%.gz}; gzip -dc "$path" > "$stage/modules/$name";;
            *.ko) cp "$path" "$stage/modules/$name";;
            *) exit 1;;
        esac
        printf '/modules/%s\n' "$name" >> "$stage/modules.list"
    done < "$work/$module.deps"
done
cp "$stage/modules.list" "$out/modules.txt"
(cd "$stage"; find . -print0 | cpio --null -o -H newc --quiet | gzip -1) > "$work/initramfs.gz"
sudo cp "$kernel" "$work/kernel"
sudo chmod 0644 "$work/kernel"
sha256sum "$work/kernel" "$work/initramfs.gz" > "$out/boot-assets.sha256"
memory=1024
if [[ "$mode" = egl-dmabuf || "$mode" = egl-lease ]]; then memory=2048; fi
timeout --kill-after=5 240 qemu-system-x86_64 -accel kvm -machine q35 -cpu host -m "$memory" -smp 2 \
    -nodefaults -display none -monitor none -serial stdio -nic none -no-reboot \
    -device virtio-gpu-pci -kernel "$work/kernel" -initrd "$work/initramfs.gz" \
    -append 'console=ttyS0 rdinit=/init panic=1' 2>&1 | tee "$out/console.log"
if [[ "$mode" = egl-dmabuf ]]; then python3 tools/egl-lab/dmabuf_evidence.py "$out"; fi
python3 tools/drm-lab/evidence.py "$out"
if [[ "$mode" = dmabuf || "$mode" = egl-lease ]]; then python3 tools/drm-lab/dmabuf_evidence.py "$out"; fi
if [[ "$mode" = egl-lease ]]; then
    python3 tools/egl-lab/lease_evidence.py "$out"
    python3 tools/egl-lab/scene_evidence.py "$out"
fi
