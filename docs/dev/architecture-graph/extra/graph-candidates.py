import os
import json, sqlite3

db = sqlite3.connect(
    os.path.join(
        os.environ.get("ZOEN_GRAPH_OUTPUT", "outputs"), "dependencias-zoen.sqlite3"
    )
)
db.execute(
    "CREATE TABLE IF NOT EXISTS duplicate_candidates(group_id INTEGER,language TEXT,path TEXT,line INTEGER,symbol TEXT,context TEXT)"
)
db.execute("DELETE FROM duplicate_candidates")
groups = json.load(open(os.environ.get("ZOEN_GRAPH_CLONES", "work/graph-clones.json")))
g = json.load(open(os.environ.get("ZOEN_GRAPH_SOURCES", "work/graph-source.json")))
for symbols in g["duplicates"]:
    groups.append(("JS/TS", 0, [(file, line, name) for file, name, line in symbols]))
for i, (lang, _, symbols) in enumerate(groups, 1):
    p, line, name = symbols[0]
    if p.startswith("miniapps/"):
        context = (
            "adaptadores de workspaces de engines externos com pins e builds próprios"
        )
    elif p.startswith("apps/zoen/modules/"):
        context = "adaptação de fonte Telegram rastreada por manifesto de proveniência"
    elif p.startswith("crates/miniapps/src/binary/") and "registration" in p:
        context = "testes internos de registro de editores diferentes"
    elif p.startswith("crates/zoen-runtime/"):
        context = "fachadas de host distintas delegam à mesma implementação de política"
    elif p.startswith("apps/zoen/src/"):
        context = "ciclo de vida de URLs temporárias no navegador"
    elif p.startswith("scripts/"):
        context = "seleção de porta de loopback para QA web"
    else:
        context = "regra de domínio a inspecionar por chamador"
    db.executemany(
        "insert into duplicate_candidates values(?,?,?,?,?,?)",
        [(i, lang, f, l, n, context) for f, l, n in symbols],
    )
db.commit()
