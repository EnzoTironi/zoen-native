import os
import collections, json, pathlib, sqlite3, sys

g = json.load(open("work/graph-source.json"))
dbpath = pathlib.Path(
    os.path.join(
        os.environ.get("ZOEN_GRAPH_OUTPUT", "outputs"), "dependencias-zoen.sqlite3"
    )
)
dbpath.unlink(missing_ok=True)
db = sqlite3.connect(dbpath)
db.executescript(
    """
CREATE TABLE modules(path TEXT PRIMARY KEY,test INTEGER);
CREATE TABLE imports(platform TEXT,source TEXT,target TEXT,kind TEXT,line INTEGER,resolution TEXT,specifier TEXT);
CREATE TABLE computed_imports(source TEXT,line INTEGER,kind TEXT);
CREATE TABLE npm(manifest TEXT,package TEXT,dependency TEXT,kind TEXT,constraint_spec TEXT);
CREATE TABLE crates(crate TEXT PRIMARY KEY,manifest TEXT);
CREATE TABLE cargo(source TEXT,target TEXT,kind TEXT,optional INTEGER,condition TEXT,features TEXT);
CREATE TABLE boundaries(source TEXT,target TEXT,contract TEXT,evidence TEXT);
CREATE TABLE cycles(platform TEXT,component INTEGER,module TEXT);
CREATE TABLE provenance(revision TEXT,typescript TEXT);
"""
)
db.executemany("INSERT INTO modules VALUES(?,?)", g["modules"])
db.executemany("INSERT INTO imports VALUES(?,?,?,?,?,?,?)", g["rows"])
db.executemany("INSERT INTO computed_imports VALUES(?,?,?)", g["dynamic"])
db.execute("INSERT INTO provenance VALUES(?,?)", (g["revision"], g["typescript"]))
for directory, package in g["packages"]:
    for section in (
        "dependencies",
        "devDependencies",
        "peerDependencies",
        "optionalDependencies",
    ):
        for target, constraint in package.get(section, {}).items():
            db.execute(
                "INSERT INTO npm VALUES(?,?,?,?,?)",
                (
                    directory + "/package.json",
                    package["name"],
                    target,
                    section,
                    constraint,
                ),
            )
meta = json.load(open(sys.argv[1] if len(sys.argv) > 1 else "work/cargo-before.json"))
roots = set(meta["workspace_members"])
crates = {p["name"]: p for p in meta["packages"] if p["id"] in roots}
db.executemany(
    "INSERT INTO crates VALUES(?,?)",
    [
        (k, str(pathlib.Path(p["manifest_path"]).relative_to(meta["workspace_root"])))
        for k, p in crates.items()
    ],
)
for name, p in crates.items():
    for dep in p["dependencies"]:
        if dep.get("path") and dep["name"] in crates:
            db.execute(
                "INSERT INTO cargo VALUES(?,?,?,?,?,?)",
                (
                    name,
                    dep["name"],
                    dep["kind"] or "normal",
                    dep["optional"],
                    dep["target"],
                    ",".join(dep["features"]),
                ),
            )
bridges = [
    (
        "Expo JS",
        "ZoenCore",
        "requireOptionalNativeModule",
        "apps/zoen/modules/zoen-core/src/ZoenCoreModule.ts",
    ),
    (
        "ZoenCore",
        "ZoenCoreModule (Apple)",
        "registro Expo",
        "apps/zoen/modules/zoen-core/expo-module.config.json",
    ),
    (
        "ZoenCore",
        "ZoenCoreModule (Android)",
        "registro Expo",
        "apps/zoen/modules/zoen-core/expo-module.config.json",
    ),
    (
        "ZoenCoreModule (Apple)",
        "client-core",
        "ClientFFI.xcframework",
        "apps/zoen/modules/zoen-core/ios/ZoenCore.podspec",
    ),
    (
        "ZoenCoreModule (Android)",
        "client-core",
        "Kotlin e libclient_core.so por ABI",
        "scripts/build-expo-core.mjs",
    ),
    (
        "Expo Web",
        "zoen-web-core",
        "WASM com wasm-bindgen",
        "scripts/build-expo-web-core.mjs",
    ),
    (
        "Web worker",
        "zoen-web-core",
        "imports de bindings WASM",
        "packages/zoen-ui/web/worker.ts",
    ),
    (
        "zoen-relay",
        "PostgreSQL",
        "identidades e dispositivos",
        "infra/local/compose.yaml",
    ),
    (
        "zoen-relay",
        "FoundationDB",
        "ordenação e admissão de eventos",
        "infra/local/compose.yaml",
    ),
    ("zoen-relay", "S3", "armazenamento de objetos", "infra/local/compose.yaml"),
    (
        "zoen-relay",
        "NATS",
        "fan-out entre réplicas",
        "infra/local/compose.cluster.yaml",
    ),
]
db.executemany("INSERT INTO boundaries VALUES(?,?,?,?)", bridges)


def components(graph):
    seen = set()
    order = []
    rev = collections.defaultdict(set)

    def visit(node, edges, out):
        if node in seen:
            return
        seen.add(node)
        for dest in sorted(edges.get(node, ())):
            visit(dest, edges, out)
        out.append(node)

    for n, targets in list(graph.items()):
        for m in targets:
            rev[m].add(n)
        visit(n, graph, order)
    seen.clear()
    for n in reversed(order):
        component = []
        visit(n, rev, component)
        if len(component) > 1 or n in graph.get(n, ()):
            yield sorted(component)


for platform in ("ios", "android", "web", "node", "Cargo"):
    graph = collections.defaultdict(set)
    if platform == "Cargo":
        edges = db.execute(
            "SELECT source,target FROM cargo WHERE kind IN ('normal','build')"
        )
    else:
        enabled = ("node", platform) if platform != "node" else ("node", "node")
        edges = db.execute(
            """SELECT source,target FROM imports
  JOIN modules src ON src.path=source JOIN modules dst ON dst.path=target
  WHERE platform IN (?,?) AND kind IN ('static','require','dynamic') AND NOT src.test AND NOT dst.test
  """,
            enabled,
        )
    for a, b in edges:
        graph[a].add(b)
    for counter, c in enumerate(components(graph), 1):
        db.executemany(
            "INSERT INTO cycles VALUES(?,?,?)", [(platform, counter, x) for x in c]
        )
db.executescript(
    "CREATE INDEX imports_source ON imports(source,platform);CREATE INDEX imports_target ON imports(target,platform);"
)
db.commit()
for c in db.execute(
    'SELECT platform,component,group_concat(module, " / ") FROM cycles GROUP BY platform,component'
):
    print(c)
print(
    "unresolved",
    collections.Counter(
        row[6] for row in g["rows"] if row[5] == "unresolved"
    ).most_common(60),
)
print(
    "Totals",
    db.execute("SELECT count(*) FROM cargo").fetchone(),
    db.execute('SELECT count(*) FROM imports WHERE resolution="local"').fetchone(),
)
