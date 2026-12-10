"""Record the isolated Linux dependency graph and actual license text hashes.

Reuse the candidate audit helpers without including external source/binaries.
This is an inventory, not a license or runtime dependency approval.
"""
import hashlib
import json
from pathlib import Path
import shutil
import sys
import tomllib

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "smithay-lab"))
from license_inventory import license_paths

out = Path(sys.argv[1])
metadata = json.loads((out / "linux-metadata.json").read_text())
packages = {p["id"]: p for p in metadata["packages"]}
nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
visited = set()
queue = [metadata["resolve"]["root"]]
while queue:
    key = queue.pop()
    if key in visited:
        continue
    visited.add(key)
    queue.extend(d["pkg"] for d in nodes[key]["deps"]
                 if any(k["kind"] in (None, "build") for k in d["dep_kinds"]))
inventory = []
for key in sorted(visited):
    p = packages[key]
    if p["source"] is None:
        continue
    if not p["source"].startswith("registry+"):
        raise ValueError("unexpected external source")
    root = Path(p["manifest_path"]).resolve().parent
    manifest = tomllib.loads((root / "Cargo.toml").read_text())["package"]
    if (manifest.get("name"), manifest.get("version")) != (p["name"], p["version"]):
        raise ValueError("dependency manifest identity differs")
    entry = {k: p.get(k) for k in ("name", "version", "source", "license", "repository", "rust_version")}
    entry["features"] = nodes[key]["features"]
    vcs = root / ".cargo_vcs_info.json"
    entry["cargo_vcs_info"] = json.loads(vcs.read_text()) if vcs.is_file() else None
    entry["files"] = []
    for path in license_paths(root, manifest):
        relative = path.relative_to(root)
        data = path.read_bytes()
        if len(data) > 1024 * 1024:
            raise ValueError("oversized license evidence")
        dest = out / "license-texts" / (p["name"]+"-"+p["version"]) / relative
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(path, dest)
        entry["files"].append({"path":str(relative),"sha256":hashlib.sha256(data).hexdigest(),"bytes":len(data)})
    inventory.append(entry)
if not inventory:
    raise ValueError("empty Linux dependency inventory")
summary = {"schema":1,"target":"x86_64-unknown-linux-gnu","packages":inventory,
           "license_audit_complete":False,"dependency_adopted":False}
(out / "license-inventory.json").write_text(json.dumps(summary,sort_keys=True,indent=2)+"\n")
print(json.dumps({"packages":len(inventory),"missing_license":[p["name"] for p in inventory if not p["license"]],
                  "missing_texts":[p["name"] for p in inventory if not p["files"]]},sort_keys=True))
