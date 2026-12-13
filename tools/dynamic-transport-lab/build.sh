#!/usr/bin/env bash
# Independent candidate workspace; preserve previous exact resolution.
set -euo pipefail
out=$(realpath -m "$1")
mkdir -p "$out"
root=$(pwd)
work=$(mktemp -d "$RUNNER_TEMP/supra-transport.XXXXXX")
trap 'rm -rf -- "$work"' EXIT
lab=tools/dynamic-transport-lab
mkdir -p "$work/probe/src"
cp "$lab/server.rs" "$work/probe/src/main.rs"
cp "$lab/xdg.rs" "$work/probe/src/xdg.rs"
cp "$lab/seat.rs" "$work/probe/src/seat.rs"
cp "$lab/keyboard.rs" "$work/probe/src/keyboard.rs"
cp "$lab/egl.rs" "$work/probe/src/egl.rs"
cp "$lab/transport-base.lock" "$out/transport-base.lock"
printf '%s  %s\n' 5f123617a69026325fb065de2b8d33b009ee60576decb5540865d816b3411ae0 "$out/transport-base.lock" | sha256sum --check --strict
cp "$out/transport-base.lock" "$work/probe/Cargo.lock"
python3 - "$root" "$work/probe" <<'PY'
import json
from pathlib import Path
import sys
root, probe = map(Path, sys.argv[1:])
(probe / "Cargo.toml").write_text(
    '[package]\nname = "supra-dynamic-transport-lab"\nversion = "0.1.0"\nedition = "2024"\nrust-version = "1.88.0"\npublish = false\n'
    '[workspace]\n[dependencies]\nwayland-server = { version = "=0.31.14", default-features = false }\n'
    'wayland-protocols = { version = "=0.32.13", default-features = false, features = ["server"] }\n'
    'supra-window = { path = ' + json.dumps(str(root / "crates/supra-window")) + ' }\n'
    'supra-render-cpu = { path = ' + json.dumps(str(root / "crates/supra-render-cpu")) + ' }\n'
)
PY
cp "$work/probe/Cargo.toml" "$out/candidate-manifest.toml"
cargo +1.88.0 metadata --manifest-path "$work/probe/Cargo.toml" --format-version 1 > "$out/metadata.json"
cp "$work/probe/Cargo.lock" "$out/candidate.lock"
python3 - "$out" <<'PY'
from pathlib import Path
import sys
import tomllib
out = Path(sys.argv[1])
def external(name):
    packages = tomllib.loads((out / name).read_text())["package"]
    return {(p["name"], p["version"], p["source"], p.get("checksum")) for p in packages if "source" in p}
candidate, reference = external("candidate.lock"), external("transport-base.lock")
allowed = ("wayland-protocols","0.32.13","registry+https://github.com/rust-lang/crates.io-index","23d0c813de3daa2ed6520af85a3bd49b0e722a3078506899aa9686fea58dc4b6")
if candidate != reference | {allowed}:
    raise SystemExit("BLOCKED: unexpected candidate delta: " + repr(candidate-reference) + " removed: " + repr(reference-candidate))
print("Exact transport baseline plus one XDG protocol package:", len(candidate))
PY
cargo +1.88.0 tree --manifest-path "$work/probe/Cargo.toml" --locked -e features > "$out/features.txt"
cargo +1.88.0 tree --manifest-path "$work/probe/Cargo.toml" --locked -e normal,build --prefix none --format '{p}|{l}' > "$out/licenses.txt"
cargo +1.88.0 metadata --manifest-path "$work/probe/Cargo.toml" --locked --filter-platform x86_64-unknown-linux-gnu --format-version 1 > "$out/linux-metadata.json"
python3 "$lab/inventory.py" "$out"
cargo +1.88.0 build --manifest-path "$work/probe/Cargo.toml" --locked 2>&1 | tee "$out/build.log"
cmp "$work/probe/Cargo.lock" "$out/candidate.lock"
cc -std=c11 -Wall -Wextra -Werror "$lab/client.c" $(pkg-config --cflags --libs wayland-client) -o "$work/client"
xml="$(pkg-config --variable=pkgdatadir wayland-protocols)/stable/xdg-shell/xdg-shell.xml"
wayland-scanner client-header "$xml" "$work/xdg-shell-client.h"
wayland-scanner private-code "$xml" "$work/xdg-shell.c"
cc -std=c11 -Wall -Wextra -Werror -DXDG_FIXTURE -DSUPRA_KEYBOARD_LAB -I"$work" -Itools/nested-output-lab "$lab/client.c" "$work/xdg-shell.c" tools/nested-output-lab/keyboard_client.c $(pkg-config --cflags --libs wayland-client xkbcommon) -o "$work/xdg-client"
server="$work/probe/target/debug/supra-dynamic-transport-lab"
if [[ "${2:-}" != egl && "${2:-}" != egl-persistent && "${2:-}" != egl-optical && "${2:-}" != egl-optical-persistent && "${2:-}" != egl-optical-fused ]]; then
    python3 "$lab/run.py" "$server" "$work/client" "$out/transport"
    python3 "$lab/run.py" "$server" "$work/xdg-client" "$out/xdg" xdg
fi
# Compile the same previously verified outer client with the controlled
# dynamic-output geometry/count; existing optical/ingress modes unchanged.
cp "$work/xdg-shell-client.h" "$work/xdg-shell-client-protocol.h"
cc -std=c11 -Wall -Wextra -Werror -DSUPRA_DYNAMIC_OUTPUT -I"$work" \
    tools/nested-output-lab/client.c \
    "$work/xdg-shell.c" $(pkg-config --cflags --libs wayland-client) -o "$work/outer-client"
dpkg-query -W weston libwayland-dev wayland-protocols python3-pil > "$out/outer-versions.txt"
if [[ "${2:-}" = egl || "${2:-}" = egl-persistent || "${2:-}" = egl-optical || "${2:-}" = egl-optical-persistent || "${2:-}" = egl-optical-fused ]]; then
    cc -std=c11 -Wall -Wextra -Werror tools/egl-lab/compose.c $(pkg-config --cflags --libs egl glesv2) -o "$work/egl-compose"
    export SUPRA_LAB_EGL_WORKER="$work/egl-compose" EGL_PLATFORM=surfaceless LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe
    if [[ "${2:-}" = egl-persistent || "${2:-}" = egl-optical || "${2:-}" = egl-optical-persistent || "${2:-}" = egl-optical-fused ]]; then export SUPRA_LAB_EGL_PERSISTENT=1; fi
    if [[ "${2:-}" = egl-optical || "${2:-}" = egl-optical-persistent ]]; then
        if [[ "${2:-}" = egl-optical-persistent ]]; then export SUPRA_LAB_OPTICAL_PERSISTENT=1; fi
        cargo +1.88.0 build --locked -p supra-lab
        cc -std=c11 -Wall -Wextra -Werror -DSUPRA_INTEGRATED_BLUR tools/egl-lab/material.c $(pkg-config --cflags --libs egl glesv2) -o "$work/egl-material"
        export SUPRA_LAB_LIVE_OPTICAL_WORKER="$work/egl-material" SUPRA_LAB_LIVE_OPTICAL_REFERENCE="$root/target/debug/supra-lab"
    fi
    if [[ "${2:-}" = egl-optical-fused ]]; then
        cargo +1.88.0 build --locked -p supra-lab
        cc -std=c11 -Wall -Wextra -Werror -DSUPRA_FUSED_OPTICAL tools/egl-lab/compose.c $(pkg-config --cflags --libs egl glesv2) -o "$work/egl-compose"
        mkdir -p "$out/fused-profiles"
        "$root/target/debug/supra-lab" --egl-material-reference "$work/optical-fixtures"
        python3 tools/egl-lab/fused_profiles.py "$work/optical-fixtures" "$out/fused-profiles"
        export SUPRA_LAB_FUSED_PROFILE_DIR="$out/fused-profiles" SUPRA_LAB_LIVE_OPTICAL_WORKER=fused SUPRA_LAB_LIVE_OPTICAL_REFERENCE="$root/target/debug/supra-lab"
    fi
    /usr/bin/python3 "$lab/run.py" "$server" "$work/xdg-client" "$out/live-egl-resize" host-resize "$work/outer-client"
    /usr/bin/python3 tools/egl-lab/dynamic_evidence.py "$out/live-egl-resize" "$2"
    exit 0
fi
/usr/bin/python3 "$lab/run.py" "$server" "$work/xdg-client" "$out/live-output" xdg "$work/outer-client"
/usr/bin/python3 "$lab/run.py" "$server" "$work/xdg-client" "$out/live-resize" resize "$work/outer-client"
/usr/bin/python3 "$lab/run.py" "$server" "$work/xdg-client" "$out/live-focus" focus "$work/outer-client"
# Xvfb is a stimulus generator in the disposable runner, not a runtime dependency.
dpkg-query -W xvfb xdotool >> "$out/outer-versions.txt"
/usr/bin/python3 "$lab/run.py" "$server" "$work/xdg-client" "$out/live-host-focus" host-focus "$work/outer-client"

# Separate host keyboard lane; retain previous output-only client and six lanes.
cc -std=c11 -Wall -Wextra -Werror -DSUPRA_DYNAMIC_OUTPUT -DSUPRA_KEYBOARD_LAB -I"$work" tools/nested-output-lab/client.c tools/nested-output-lab/keyboard_client.c "$work/xdg-shell.c" $(pkg-config --cflags --libs wayland-client xkbcommon) -o "$work/outer-keyboard-client"
dpkg-query -W libxkbcommon-dev >> "$out/outer-versions.txt"
/usr/bin/python3 "$lab/run.py" "$server" "$work/xdg-client" "$out/live-host-keyboard" host-keyboard "$work/outer-keyboard-client"

/usr/bin/python3 "$lab/run.py" "$server" "$work/xdg-client" "$out/live-host-activation" host-activation "$work/outer-keyboard-client"

/usr/bin/python3 "$lab/run.py" "$server" "$work/xdg-client" "$out/live-host-resize" host-resize "$work/outer-client"
