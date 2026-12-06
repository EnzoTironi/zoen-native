import os, pathlib, sqlite3, sys

base = pathlib.Path(os.environ.get("ZOEN_GRAPH_OUTPUT", "outputs"))
c = sqlite3.connect(
    (base / "dependencias-zoen.sqlite3").resolve().as_uri() + "?mode=ro", uri=True
)
one = lambda query: c.execute(query).fetchone()[0]
assert one("PRAGMA integrity_check") == "ok"
sha = one("SELECT revision FROM provenance")
assert sha == sys.argv[1]
assert (
    one(
        "select count(*) from evidence_sources where domain='Git' and category='fontes estáticas' and identifier=(select revision from provenance)"
    )
    == 1
)
assert one("select count(distinct domain) from evidence_sources") == 3
assert (
    one(
        "select count(*) from modules where path in (select path from evidence_tool_files)"
    )
    == 0
)
assert (
    one(
        "select count(*) from sources where path in (select path from evidence_tool_files)"
    )
    == 0
)
assert (
    one(
        "select count(*) from duplicate_candidates where path in (select path from evidence_tool_files)"
    )
    == 0
)
assert sha in (base / "guia-do-grafo.md").read_text()
assert (
    one(
        "SELECT count(*) FROM sqlite_master WHERE name IN ('imports','pg_columns','pg_constraints','client_sqlite_schema','sql_references','rust_refs','native_imports','python_imports','rust_cycle_triage','rust_current_component_changes','baseline_rust_cycles','baseline_rust_cycle_refs')"
    )
    == 12
)
assert (
    one(
        "SELECT count(*) FROM duplicate_candidates WHERE typeof(line)!='integer' OR line<1 OR typeof(symbol)!='text' OR symbol='' OR symbol GLOB '[0-9]*'"
    )
    == 0
)
assert one("SELECT count(*) FROM other_cargo_manifests") == 10
assert (
    one("SELECT count(*) FROM other_cargo_manifests WHERE length(upstream_revision)=40")
    == 9
)
assert one("SELECT count(*) FROM rust_refs WHERE line<1") == 0
assert one("SELECT count(*) FROM rust_cycle_triage") == one(
    "SELECT count(*) FROM (SELECT DISTINCT target,component FROM baseline_rust_cycles)"
)
assert one("SELECT count(*) FROM rust_current_component_changes") == one(
    "SELECT count(*) FROM (SELECT DISTINCT target,component FROM rust_cycles)"
)
assert (
    one(
        "SELECT count(*) FROM sql_references WHERE scope='source' AND path NOT IN (SELECT file FROM rust_modules)"
    )
    == 0
)
assert (
    one(
        "SELECT count(*) FROM sql_references WHERE path LIKE '%/provider_fixture.rs' AND scope='test'"
    )
    > 0
)
assert (
    one("SELECT count(DISTINCT path) FROM sql_references WHERE scope='migration'") == 39
)
assert (
    one(
        "SELECT count(*) FROM sql_references WHERE table_status='presente no catálogo' AND backend='SQLite' AND table_name NOT IN (SELECT name FROM client_sqlite_tables)"
    )
    == 0
)
assert (
    one(
        "SELECT count(*) FROM sql_references WHERE table_status='presente no catálogo' AND backend='PostgreSQL' AND table_name NOT IN (SELECT table_name FROM pg_columns)"
    )
    == 0
)
print(
    sha,
    one("SELECT count(*) FROM modules"),
    "JS/TS modules;",
    one("SELECT count(*) FROM rust_modules"),
    "Rust module declarations/includes;",
    one("SELECT count(*) FROM rust_current_component_changes"),
    "Rust SCCs;",
    one("SELECT count(*) FROM sql_references"),
    "SQL references",
)
