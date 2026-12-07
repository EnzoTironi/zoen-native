import os
import sqlite3

db = sqlite3.connect(
    os.path.join(
        os.environ.get("ZOEN_GRAPH_OUTPUT", "outputs"), "dependencias-zoen.sqlite3"
    )
)
db.execute("ATTACH DATABASE ? AS baseline", ("work/deps-baseline.sqlite3",))
db.executescript(
    """
CREATE TABLE baseline_duplicate_candidates AS SELECT * FROM baseline.duplicate_candidates;
CREATE TABLE baseline_provenance AS SELECT * FROM baseline.provenance;
CREATE TABLE baseline_rust_cycles AS SELECT * FROM baseline.rust_cycles;
CREATE TABLE baseline_js_cycles AS SELECT * FROM baseline.cycles;
CREATE TABLE baseline_rust_cycle_refs AS
SELECT r.target,r.source,r.destination,r.specifier,r.kind,r.resolution,r.file,r.line,r.cfg FROM baseline.rust_refs r
JOIN baseline.rust_cycles a ON a.target=r.target AND a.module=r.source
JOIN baseline.rust_cycles b ON b.target=a.target AND b.component=a.component AND b.module=r.destination
WHERE r.source!=r.destination AND r.resolution IN ('declared item','module','via alias') AND r.kind NOT LIKE '%glob';
"""
)
db.commit()
