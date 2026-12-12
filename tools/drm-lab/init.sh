#!/bin/sh
# PID 1 in a disposable initramfs; no network or persistent devices.
set -u
export PATH=/bin
finish() {
    printf 'SUPRA_DRM_GUEST_STATUS=%s\n' "$1"
    sync
    poweroff -f
    while :; do sleep 1; done
}
mount -t devtmpfs devtmpfs /dev || finish INFRA_INVALID
mount -t proc proc /proc || finish INFRA_INVALID
mount -t sysfs sysfs /sys || finish INFRA_INVALID
printf 'SUPRA_DRM_GUEST_KERNEL=%s\n' "$(uname -r)"
while IFS= read -r module; do
    test -z "$module" || insmod "$module" || finish INFRA_INVALID
done < /modules.list
for attempt in 1 2 3 4 5; do
    for node in /dev/dri/card*; do
        test -c "$node" || continue
        /probe "$node"
        rc=$?
        case "$rc" in
            0)
                if test -x /egl-dmabuf; then
                    export EGL_PLATFORM=surfaceless LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe
                    export __EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/50_mesa.json
                fi
                if test -f /egl-lease-mode; then export SUPRA_LAB_EGL_LEASE=1; fi
                if test -x /dmabuf; then
                    /dmabuf "$node" || finish FAIL
                fi
                if test -x /egl-dmabuf && ! test -f /egl-lease-mode; then
                    /egl-dmabuf "$node"
                    rc=$?
                    case "$rc" in 0) ;; 77) finish BLOCKED;; *) finish FAIL;; esac
                fi
                finish PASS;;
            77) ;;
            *) finish FAIL;;
        esac
    done
    sleep 1
done
finish BLOCKED
