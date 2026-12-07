import os
import pathlib, sqlite3

source = sqlite3.connect(
    pathlib.Path(os.getenv("ZOEN_GRAPH_SCHEMA", "work/schema"), "client-before.sqlite")
    .resolve()
    .as_uri()
    + "?mode=ro",
    uri=True,
)
source.execute("BEGIN")
assert source.execute("PRAGMA integrity_check").fetchone() == ("ok",)
db = sqlite3.connect(
    os.path.join(
        os.environ.get("ZOEN_GRAPH_OUTPUT", "outputs"), "dependencias-zoen.sqlite3"
    )
)
db.executescript(
    """
DROP TABLE IF EXISTS client_sqlite_schema;DROP TABLE IF EXISTS client_sqlite_tables;DROP TABLE IF EXISTS client_sqlite_columns;DROP TABLE IF EXISTS client_sqlite_fks;
CREATE TABLE client_sqlite_schema(type TEXT,name TEXT,tbl_name TEXT,rootpage INTEGER,sql TEXT);
CREATE TABLE client_sqlite_tables(name TEXT PRIMARY KEY,kind TEXT,category TEXT,column_count INTEGER,without_rowid INTEGER,strict_table INTEGER);
CREATE TABLE client_sqlite_columns(table_name TEXT,cid INTEGER,name TEXT,type TEXT,not_null INTEGER,default_sql TEXT,primary_key_position INTEGER,hidden INTEGER,PRIMARY KEY(table_name,cid));
CREATE TABLE client_sqlite_fks(table_name TEXT,id INTEGER,seq INTEGER,referenced_table TEXT,from_column TEXT,to_column TEXT,on_update TEXT,on_delete TEXT,match_type TEXT);
"""
)
db.executemany(
    "insert into client_sqlite_schema values(?,?,?,?,?)",
    source.execute("select type,name,tbl_name,rootpage,sql from main.sqlite_schema"),
)
for schema, name, kind, ncol, wr, strict in source.execute("pragma table_list"):
    if schema != "main":
        continue
    category = (
        "mecanismo SQLite"
        if name.startswith("sqlite_")
        else (
            "estrutura interna FTS5"
            if kind == "shadow"
            else "tabela virtual" if kind == "virtual" else "tabela persistente"
        )
    )
    db.execute(
        "insert into client_sqlite_tables values(?,?,?,?,?,?)",
        (name, kind, category, ncol, wr, strict),
    )
    for row in source.execute("select * from pragma_table_xinfo(?)", (name,)):
        db.execute(
            "insert into client_sqlite_columns values(?,?,?,?,?,?,?,?)", (name, *row)
        )
    for row in source.execute("select * from pragma_foreign_key_list(?)", (name,)):
        db.execute(
            "insert into client_sqlite_fks values(?,?,?,?,?,?,?,?,?)", (name, *row)
        )
db.commit()
print(
    db.execute(
        "select category,count(*),sum(column_count) from client_sqlite_tables group by category"
    ).fetchall()
)
print(db.execute("select count(*) from client_sqlite_fks").fetchone())
