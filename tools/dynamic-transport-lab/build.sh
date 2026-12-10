#!/usr/bin/env bash
# Candidate transport only: no changes to the project's Cargo.lock.
set -euo pipefail
out=$(realpath -m "$1")
mkdir -p "$out"
root=$(pwd)
work=$(mktemp -d "$RUNNER_TEMP/supra-transport.XXXXXX")
trap 'rm -rf -- "$work"' EXIT
upstream="$work/upstream"
git init -q "$upstream"
git -C "$upstream" remote add origin https://github.com/Smithay/smithay.git
commit=a166cf4c94b5aedc332a65aa1dd753e8148829c3
git -C "$upstream" fetch --depth=1 origin "$commit"
git -C "$upstream" checkout --detach FETCH_HEAD
test "$(git -C "$upstream" rev-parse HEAD)" = "$commit"
printf '%s\n' "$commit" > "$out/upstream-commit.txt"
(cd "$upstream"; cargo +1.100.0 generate-lockfile)
cp "$upstream/Cargo.lock" "$out/reference.lock"
# Separate new experimental resolution; the historical Smithay lab remains pinned
# to its original hash. See README and failed run 48570697230.
printf '%s  %s\n' 4c602eb0db3df059757541077d0778e48a31dea78109fe77702a8afb5fdd6dac "$out/reference.lock" | sha256sum --check --strict
mkdir -p "$work/probe/src"
cp tools/dynamic-transport-lab/server.rs "$work/probe/src/main.rs"
cp "$out/reference.lock" "$work/probe/Cargo.lock"
python3 - "$root" "$work/probe" <<'PY'
import json
from pathlib import Path
import sys
import tomllib
root, probe = map(Path, sys.argv[1:])
lock = tomllib.loads((probe / "Cargo.lock").read_text())
matches = [p for p in lock["package"] if p["name"] == "wayland-server" and p.get("source", "").startswith("registry+")]
assert len(matches) == 1 and matches[0]["version"] == "0.31.14" and matches[0]["checksum"] == "0dde9c29be0f723a573977de51ee455bf3dfa03652730a74f9dd3b337e374d75"
version = matches[0]["version"]
(probe / "Cargo.toml").write_text(
    '[package]\nname = "supra-dynamic-transport-lab"\nversion = "0.1.0"\nedition = "2024"\nrust-version = "1.88.0"\npublish = false\n'
    '[workspace]\n[dependencies]\nwayland-server = { version = "=' + version + '", default-features = false }\n'
    'supra-window = { path = ' + json.dumps(str(root / "crates/supra-window")) + ' }\n'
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
candidate, reference = external("candidate.lock"), external("reference.lock")
if not candidate or not candidate <= reference:
    raise SystemExit("BLOCKED: candidate outside reviewed reference resolution: " + repr(candidate - reference))
print("Candidate registry packages subset of reviewed lock:", len(candidate))
PY
cargo +1.88.0 tree --manifest-path "$work/probe/Cargo.toml" --locked -e features > "$out/features.txt"
cargo +1.88.0 tree --manifest-path "$work/probe/Cargo.toml" --locked -e normal,build --prefix none --format '{p}|{l}' > "$out/licenses.txt"
cargo +1.88.0 metadata --manifest-path "$work/probe/Cargo.toml" --locked --filter-platform x86_64-unknown-linux-gnu --format-version 1 > "$out/linux-metadata.json"
python3 tools/dynamic-transport-lab/inventory.py "$out"
cargo +1.88.0 build --manifest-path "$work/probe/Cargo.toml" --locked 2>&1 | tee "$out/build.log"
cmp "$work/probe/Cargo.lock" "$out/candidate.lock"
cc -std=c11 -Wall -Wextra -Werror tools/dynamic-transport-lab/client.c $(pkg-config --cflags --libs wayland-client) -o "$work/client"
python3 tools/dynamic-transport-lab/run.py "$work/probe/target/debug/supra-dynamic-transport-lab" "$work/client" "$out"
