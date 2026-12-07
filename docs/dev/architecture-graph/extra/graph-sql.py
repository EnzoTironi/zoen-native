import os
import bisect, collections, io, pathlib, re, sqlite3, subprocess, sys, tarfile
from tree_sitter import Language, Parser
from tree_sitter_rust import language

parser = Parser(Language(language()))
db = sqlite3.connect(
    os.path.join(
        os.environ.get("ZOEN_GRAPH_OUTPUT", "outputs"), "dependencias-zoen.sqlite3"
    )
)
revision = db.execute("select revision from provenance").fetchone()[0]
db.executescript(
    """DROP TABLE IF EXISTS sql_references;
CREATE TABLE sql_references(backend TEXT,branch_of_evidence TEXT,scope TEXT,operation TEXT,table_name TEXT,table_status TEXT,path TEXT,line INTEGER);
CREATE INDEX sql_reference_names ON sql_references(backend,table_name,operation);"""
)
pg = {row[0] for row in db.execute("select distinct table_name from pg_columns")}
sl = {row[0] for row in db.execute("select name from client_sqlite_tables")}
SQL_START = re.compile(
    r"^(?:SELECT|INSERT|UPDATE|DELETE|WITH|CREATE|ALTER|DROP|TRUNCATE|REPLACE|BEGIN|PRAGMA|EXPLAIN)\b",
    re.I,
)
name = r'(?:(?:"[A-Za-z_][\w$]*"|[A-Za-z_][\w$]*)\s*\.\s*)?(?:"[A-Za-z_][\w$]*"|[A-Za-z_][\w$]*|\{[\w:]*\})'
queries = [
    (
        "insert",
        r"\b(?:INSERT(?:\s+OR\s+(?:REPLACE|IGNORE|ABORT|FAIL|ROLLBACK))?|REPLACE)\s+INTO",
    ),
    ("delete", r"\bDELETE\s+FROM"),
    ("update", r"\bUPDATE(?:\s+OR\s+(?:ABORT|IGNORE|REPLACE|FAIL|ROLLBACK))?"),
    ("read", r"\b(?:FROM|JOIN)"),
    (
        "create table",
        r"\bCREATE\s+(?:(?:VIRTUAL|TEMP(?:ORARY)?|UNLOGGED)\s+)?TABLE(?:\s+IF\s+NOT\s+EXISTS)?",
    ),
    ("alter table", r"\bALTER\s+TABLE(?:\s+IF\s+EXISTS)?(?:\s+ONLY)?"),
    ("drop table", r"\bDROP\s+TABLE(?:\s+IF\s+EXISTS)?"),
    ("references", r"\bREFERENCES"),
    ("truncate", r"\bTRUNCATE(?:\s+TABLE)?"),
    (
        "index on",
        r'\bCREATE\s+(?:UNIQUE\s+)?INDEX\s+(?:CONCURRENTLY\s+)?(?:IF\s+NOT\s+EXISTS\s+)?[\w."]+\s+ON',
    ),
]
reg = re.compile(
    "|".join(
        "(?P<op" + str(i) + ">" + q + r")\s+(?P<t" + str(i) + ">" + name + ")"
        for i, (_, q) in enumerate(queries)
    ),
    re.I,
)


def scan(s, path, base, scope, source):
    strip = re.compile(r"/\*[\s\S]*?\*/|--[^\n]*|'(?:[^']|'')*'")
    s = strip.sub(
        lambda m: re.sub(r"[^\n]", " ", m[0]),
        s.replace('\\"', '"').replace("\\\n", " \n"),
    )
    if not SQL_START.search(s.lstrip()):
        return
    lines = [m.start() for m in re.finditer("\n", s)]
    crate = path.split("/")[1]
    for match in reg.finditer(s):
        i = next(i for i in range(len(queries)) if match["op" + str(i)] is not None)
        operation = queries[i][0]
        raw = match["t" + str(i)]
        table = raw.replace('"', "").split(".")[-1].strip().lower()
        if table in {
            "set",
            "where",
            "on",
            "only",
            "select",
            "returning",
            "cascade",
            "if",
            "update",
            "schema",
            "row",
            "of",
            "do",
            "skip",
            "or",
            "nowait",
        }:
            continue
        if operation == "update" and not re.search(
            r"\bSET\b", s[match.end() :].split(";", 1)[0], re.I
        ):
            continue
        if operation == "read" and s[match.end() :].lstrip().startswith("("):
            continue
        if table in (
            "pragma_table_info",
            "pragma_table_xinfo",
            "pragma_foreign_key_list",
            "unnest",
            "generate_series",
        ):
            continue
        if scope == "migration":
            backend, why = "PostgreSQL", "diretório de migrações sqlx"
        elif "sqlx::" in source or re.search(r"\$[1-9][0-9]*\b", s):
            backend, why = "PostgreSQL", "sqlx ou parâmetro posicional PostgreSQL"
        elif "rusqlite::" in source or re.search(r"\?[1-9][0-9]*\b", s):
            backend, why = "SQLite", "rusqlite ou parâmetro posicional SQLite"
        elif crate in ("client-core", "store", "mls"):
            backend, why = "SQLite", "dependência do crate"
        elif crate == "zoen-runtime":
            backend, why = "PostgreSQL", "dependência do crate"
        elif (table in pg) != (table in sl):
            backend, why = (
                "PostgreSQL" if table in pg else "SQLite"
            ), "correspondência exclusiva com um catálogo medido"
        else:
            backend, why = "indeterminado", "literal sem indício suficiente"
        if table.startswith("{"):
            status = "nome interpolado"
        elif operation == "read" and re.search(
            r"\b" + re.escape(table) + r"\s+AS\s*\(", s, re.I
        ):
            status = "CTE local"
        elif table == "sqlite_master" and backend == "SQLite":
            status = "alias do catálogo SQLite"
        elif backend == "indeterminado":
            status = "não resolvido"
        else:
            status = (
                "presente no catálogo"
                if table in (pg if backend == "PostgreSQL" else sl)
                else "ausente do catálogo medido"
            )
        line = base + bisect.bisect_left(lines, match.start("t" + str(i)))
        db.execute(
            "insert into sql_references values(?,?,?,?,?,?,?,?)",
            (backend, why, scope, operation, table, status, path, line),
        )


def git(*args):
    return subprocess.check_output(["git", "-C", "work/zoen", *args])


roots = (
    "crates/client-core/",
    "crates/store/",
    "crates/mls/",
    "crates/zoen-runtime/",
    "crates/zoen-relay/",
    "crates/zoen-cli/",
)
files = [
    p
    for p in git("ls-tree", "-rz", "--name-only", revision)
    .decode()
    .rstrip("\0")
    .split("\0")
    if (p.startswith(roots) and p.endswith(".rs"))
    or (p.startswith("crates/zoen-relay/migrations/") and p.endswith(".sql"))
]
tar = tarfile.open(fileobj=io.BytesIO(git("archive", revision, "--", *files)))
# A test-only external module and its children do not appear in the non-test module graph.
# Confirm the conventional ancestor declaration in the git snapshot before assigning its scope.
production_files = {
    row[0] for row in db.execute("SELECT DISTINCT file FROM rust_modules")
}


def gated_test_ancestor(file):
    parts = pathlib.PurePosixPath(file).parts
    for i in range(3, len(parts)):
        child = parts[i].removesuffix(".rs")
        parent = pathlib.PurePosixPath(*parts[:i])
        owners = (
            [parent / "lib.rs", parent / "main.rs"]
            if parent.name == "src"
            else [parent.with_suffix(".rs"), parent / "mod.rs"]
        )
        for owner in map(str, owners):
            if owner not in files:
                continue
            contents = tar.extractfile(owner).read().decode()
            if re.search(
                r"(?m)^\s*#\[cfg\(test\)\]\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+"
                + re.escape(child)
                + r"\s*;",
                contents,
            ):
                return True
    return False


for f in files:
    data = tar.extractfile(f).read()
    text = data.decode()
    if f.endswith(".sql"):
        scan(text, f, 1, "migration", "")
        continue
    if not re.search(
        rb"\b(?:SELECT|INSERT|UPDATE|DELETE|CREATE|DROP|ALTER|REFERENCES|TRUNCATE|REPLACE)\b",
        data,
        re.I,
    ):
        continue
    fscope = (
        "test"
        if any(
            p in ("test", "tests", "fixtures")
            or p.endswith(("_tests.rs", "_tests", "_cases.rs", "_cases"))
            or p == "tests.rs"
            for p in f.split("/")
        )
        else "example" if "/examples/" in f else "source"
    )
    if fscope == "source" and f not in production_files:
        fscope = (
            "test" if gated_test_ancestor(f) else "fora dos alvos não teste indexados"
        )

    def visit(n, scope):
        attrs = []
        for child in n.named_children:
            if child.type == "attribute_item":
                attrs.append(child.text.decode())
                continue
            if child.type in ("line_comment", "block_comment"):
                continue
            cfg = " ".join(attrs)
            attrs = []
            sub = (
                "test"
                if re.search(r"#\[(?:(?:tokio::)?test\b|cfg\((?:all\()?test\b)", cfg)
                or (
                    child.type == "mod_item"
                    and child.child_by_field_name("name") is not None
                    and child.child_by_field_name("name").text == b"tests"
                )
                else scope
            )
            if child.type in ("string_literal", "raw_string_literal"):
                raw = child.text.decode()
                q = raw.find('"')
                if q == -1:
                    continue
                ancestor = child.parent
                hint = ""
                while ancestor and ancestor.type not in (
                    "block",
                    "source_file",
                    "function_item",
                    "const_item",
                ):
                    if ancestor.type in ("call_expression", "macro_invocation"):
                        func = ancestor.child_by_field_name(
                            "function"
                        ) or ancestor.child_by_field_name("macro")
                        if func:
                            hint += " " + func.text.decode()[:160]
                    ancestor = ancestor.parent
                scan(
                    raw[q + 1 : raw.rfind('"')], f, child.start_point.row + 1, sub, hint
                )
            else:
                visit(child, sub)

    visit(parser.parse(data).root_node, fscope)
db.commit()
print(
    db.execute(
        "select backend,scope,count(*) from sql_references group by 1,2"
    ).fetchall()
)
print(
    db.execute("select table_status,count(*) from sql_references group by 1").fetchall()
)
