"""Collect manifest declarations for authored Cargo packages outside the main workspace."""

import json, os, pathlib, re, sqlite3, subprocess, tomllib

db = sqlite3.connect(
    pathlib.Path(os.environ["ZOEN_GRAPH_OUTPUT"]) / "dependencias-zoen.sqlite3"
)
rev = db.execute("select revision from provenance").fetchone()[0]


def git(*args):
    return subprocess.check_output(["git", "-C", "work/zoen", *args], text=True)


def read(path):
    return git("show", rev + ":" + path)


members = {r[0] for r in db.execute("select manifest from crates")}
files = set(git("ls-tree", "-rz", "--name-only", rev).split("\0"))
db.executescript(
    """
CREATE TABLE other_cargo_manifests(manifest TEXT PRIMARY KEY,package TEXT,context TEXT,pin_file TEXT,upstream_revision TEXT);
CREATE TABLE other_cargo_declarations(manifest TEXT,dependency TEXT,kind TEXT,target_cfg TEXT,spec_json TEXT,path_declared TEXT);
"""
)
for path in sorted(f for f in files if f.endswith("/Cargo.toml") and f not in members):
    manifest = tomllib.loads(read(path))
    if "package" not in manifest:
        continue
    package = manifest["package"]["name"]
    pin_file = upstream = None
    context = "pacote externo ao workspace principal"
    if path.startswith("miniapps/"):
        context = "fonte preparada no workspace fixado do editor"
        pkg = "/".join(path.split("/")[:2])
        pin_file = pkg + "/upstream.json"
        if pin_file in files:
            upstream = json.loads(read(pin_file))["revision"]
        else:
            pin_file = pkg + "/prepare-engine.py"
            upstream = re.search(
                r'^REVISION = "([a-f0-9]{40})"$', read(pin_file), re.M
            )[1]
    elif "/tests/" in path:
        context = "fixture de teste em workspace independente"
    db.execute(
        "insert into other_cargo_manifests values(?,?,?,?,?)",
        (path, package, context, pin_file, upstream),
    )
    for cfg, body in [(None, manifest), *manifest.get("target", {}).items()]:
        for kind in ("dependencies", "dev-dependencies", "build-dependencies"):
            for name, spec in body.get(kind, {}).items():
                db.execute(
                    "insert into other_cargo_declarations values(?,?,?,?,?,?)",
                    (
                        path,
                        name,
                        kind,
                        cfg,
                        json.dumps(spec, ensure_ascii=False, sort_keys=True),
                        spec.get("path") if isinstance(spec, dict) else None,
                    ),
                )
db.commit()
