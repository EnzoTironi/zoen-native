import os
import csv, sqlite3

db = sqlite3.connect(
    os.path.join(
        os.environ.get("ZOEN_GRAPH_OUTPUT", "outputs"), "dependencias-zoen.sqlite3"
    )
)
db.executescript(
    """
DROP TABLE IF EXISTS pg_columns;
DROP TABLE IF EXISTS pg_constraints;
CREATE TABLE pg_columns(table_name TEXT,column_name TEXT,ordinal_position INTEGER,data_type TEXT,is_nullable TEXT, PRIMARY KEY(table_name,column_name));
CREATE TABLE pg_constraints(table_name TEXT,conname TEXT,definition TEXT, PRIMARY KEY(table_name,conname));
"""
)
for name in ["columns", "constraints"]:
    with open(
        os.path.join(os.getenv("ZOEN_GRAPH_SCHEMA", "work/schema"), name + ".csv"),
        newline="",
    ) as f:
        reader = csv.reader(f)
        cols = next(reader)
        assert cols == [r[1] for r in db.execute("pragma table_info(pg_" + name + ")")]
        db.executemany(
            "insert into pg_" + name + " values(" + ",".join("?" for _ in cols) + ")",
            reader,
        )
assert db.execute(
    "select count(*),count(distinct table_name) from pg_columns"
).fetchone() == (284, 48)
assert db.execute("select count(*) from pg_constraints").fetchone()[0] == 175
db.commit()
