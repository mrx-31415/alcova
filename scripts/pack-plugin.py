#!/usr/bin/env python3
"""Packs a plugin's folder for a source (docs/v1/plugin-sources.md): python3 scripts/pack-plugin.py FOLDER OUT_FOLDER
Writes the zip and prints its entry for the list. The same files always make the same zip."""
import hashlib, os, pathlib, sys, tomllib, zipfile

# What a server or a worker machine keeps in the folder, and what tools leave behind.
SKIP = {"store", "media", "work", "venv", ".venv", "models", "cache", "__pycache__", "node_modules"}


def files(folder):
    for at, dirs, names in os.walk(folder):
        dirs[:] = sorted(d for d in dirs if d not in SKIP and not d.startswith("."))
        for n in sorted(names):
            p = pathlib.Path(at, n)
            if p.is_symlink(): sys.exit(f"{p.relative_to(folder)} is a link, which a package can't have")
            if not n.startswith(".") and not n.endswith((".pyc", ".part")): yield p


def main():
    if len(sys.argv) != 3: sys.exit(__doc__)
    folder, out = map(pathlib.Path, sys.argv[1:])
    m = tomllib.loads((folder / "plugin.toml").read_text("utf-8"))
    if not any((folder / (m["command"] + end)).is_file() for end in ("", ".exe", ".py", ".cmd")): sys.exit(f"Its program, {m['command']}, isn't in the folder")
    name = f"{m['id']}-{m['version']}.zip"
    with zipfile.ZipFile(out / name, "w", zipfile.ZIP_DEFLATED) as z:
        for p in files(folder):
            i = zipfile.ZipInfo(p.relative_to(folder).as_posix(), (1980, 1, 1, 0, 0, 0))
            i.create_system, i.compress_type = 3, zipfile.ZIP_DEFLATED
            i.external_attr = (0o100755 if os.access(p, os.X_OK) else 0o100644) << 16
            z.writestr(i, p.read_bytes())
    said = lambda v: "[" + ", ".join(map(said, v)) + "]" if isinstance(v, list) else str(v).lower() if isinstance(v, bool) else '"' + str(v).replace("\\", "\\\\").replace('"', '\\"') + '"'
    entry = {"id": m["id"], "name": m["name"], "version": m["version"], "needs": m["protocol"], "file": name, "sha256": hashlib.sha256((out / name).read_bytes()).hexdigest()}
    print("[[plugin]]")
    for k, v in {**entry, **{k: m[k] for k in ("adds", "reads", "store", "sites", "gpu") if k in m}}.items(): print(k, "=", v if k == "needs" else said(v))


if __name__ == "__main__": main()
