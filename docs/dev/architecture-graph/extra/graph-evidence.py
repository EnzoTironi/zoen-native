import hashlib, json, os, pathlib, sqlite3, subprocess

db = sqlite3.connect(
    pathlib.Path(os.environ["ZOEN_GRAPH_OUTPUT"]) / "dependencias-zoen.sqlite3"
)
rev, ts = db.execute("select revision,typescript from provenance").fetchone()
base = db.execute("select revision from baseline_provenance").fetchone()[0]
git = lambda *args: subprocess.check_output(
    ["git", "-C", "work/zoen", *args], text=True
).strip()
sha = lambda b: hashlib.sha256(b).hexdigest()
schema = pathlib.Path(os.getenv("ZOEN_GRAPH_SCHEMA", "work/schema"))
native = json.loads((schema / "native-provenance.json").read_text())
ddl = list(
    db.execute(
        "select type,name,tbl_name,sql from client_sqlite_schema order by type,name"
    )
)
pg_version = (schema / "postgres-version.txt").read_text().strip()
records = [
    (
        "Git",
        "fontes estáticas",
        "git commit",
        rev,
        "Arquivos rastreados no snapshot; Cargo metadata e TypeScript " + ts,
    ),
    (
        "Git",
        "baseline estática",
        "git commit",
        base,
        "Snapshots iniciais de ciclos e candidatos a duplicação",
    ),
    (
        "PostgreSQL",
        "catálogo executado",
        "git tree",
        git("rev-parse", rev + ":crates/zoen-relay/migrations"),
        pg_version + "; migrações aplicadas em ordem no banco descartável",
    ),
    (
        "SQLite nativo",
        "catálogo executado",
        "SHA-256 do catálogo",
        sha(json.dumps(ddl, ensure_ascii=False, separators=(",", ":")).encode()),
        "Catálogo ordenado (type,name,tbl_name,sql); Client.open em Swift, antes do login",
    ),
    (
        "SQLite nativo",
        "qualificação do binding",
        "SHA-256 do Swift",
        native["swift_source_sha256"],
        "ClientFFI.generated.swift usado na sonda",
    ),
    (
        "SQLite nativo",
        "qualificação do binding",
        "SHA-256 dos inputs",
        native["qualification_source_sha256"],
        "sourceSha256 da qualificação UniFFI que produziu o binding",
    ),
]
if "dylib_sha256" in native:
    records.append(
        (
            "SQLite nativo",
            "artefato executado",
            "SHA-256 da dylib",
            native["dylib_sha256"],
            "Dylib macOS confirmada pelo dyld e pelo recibo da qualificação",
        )
    )
for name in ("columns", "constraints"):
    records.append(
        (
            "PostgreSQL",
            "catálogo executado",
            "SHA-256 do CSV",
            sha((schema / (name + ".csv")).read_bytes()),
            name + ".csv",
        )
    )
db.execute(
    "create table evidence_sources(domain text, category text, identifier_type text, identifier text, scope text)"
)
db.executemany("insert into evidence_sources values(?,?,?,?,?)", records)
db.execute("create table evidence_tool_files(path text primary key)")
tools = git(
    "ls-tree", "-r", "--name-only", rev, "--", "docs/dev/architecture-graph/"
).splitlines()
db.executemany("insert into evidence_tool_files values(?)", [(f,) for f in tools])
db.commit()
