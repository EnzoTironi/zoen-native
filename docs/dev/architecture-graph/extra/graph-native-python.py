import os
import ast, collections, io, pathlib, re, sqlite3, subprocess, tarfile
from importlib.util import resolve_name
from pathlib import PurePosixPath as P

db = sqlite3.connect(
    os.path.join(
        os.environ.get("ZOEN_GRAPH_OUTPUT", "outputs"), "dependencias-zoen.sqlite3"
    )
)
revision = db.execute("select revision from provenance").fetchone()[0]


def git(*args):
    return subprocess.check_output(["git", "-C", "work/zoen", *args])


files = git("ls-tree", "-rz", "--name-only", revision).decode().rstrip("\0").split("\0")
selected = [
    p
    for p in files
    if not p.startswith("docs/dev/architecture-graph/")
    and p.endswith((".py", ".swift", ".kt", ".m", ".mm", ".h", ".hpp", ".cpp"))
]
archive = tarfile.open(fileobj=io.BytesIO(git("archive", revision, "--", *selected)))
db.executescript(
    """
CREATE TABLE sources(path TEXT PRIMARY KEY,language TEXT,parse_status TEXT);
CREATE TABLE native_imports(source TEXT,line INTEGER,language TEXT,specifier TEXT);
CREATE TABLE python_imports(source TEXT,line INTEGER,specifier TEXT,target TEXT,resolution TEXT);
"""
)
python = {p for p in selected if p.endswith(".py")}
for p in selected:
    text = archive.extractfile(p).read().decode("utf-8-sig")
    ext = P(p).suffix
    language = {
        ".py": "Python",
        ".swift": "Swift",
        ".kt": "Kotlin",
        ".m": "ObjC",
        ".mm": "ObjC++",
        ".h": "C header",
        ".cpp": "C++",
        ".hpp": "C++ header",
    }[ext]
    parse = "declared includes/imports"
    if language == "Python":
        try:
            tree = ast.parse(text)
            parse = "AST"
        except SyntaxError:
            tree = None
            parse = "unsupported grammar"
        for n in ast.walk(tree) if tree else ():
            if isinstance(n, ast.Import):
                names = [d.name for d in n.names]
                start = P(p).parent
            elif isinstance(n, ast.ImportFrom):
                start = P(p).parent
                if n.level:
                    for _ in range(n.level - 1):
                        start = start.parent
                names = [n.module] if n.module else [d.name for d in n.names]
            else:
                continue
            for name in names:
                local = name.replace(".", "/")
                roots = [start] if getattr(n, "level", 0) else [start, P(".")]
                matches = list(
                    dict.fromkeys(
                        str(r / (local + s))
                        for r in roots
                        for s in (".py", "/__init__.py")
                        if str(r / (local + s)) in python
                    )
                )
                db.execute(
                    "insert into python_imports values(?,?,?,?,?)",
                    (
                        p,
                        n.lineno,
                        name,
                        "|".join(matches) or None,
                        (
                            "unique local candidate"
                            if len(matches) == 1
                            else (
                                "multiple local candidates"
                                if matches
                                else "external or runtime path"
                            )
                        ),
                    ),
                )
    else:
        for line_no, line in enumerate(text.splitlines(), 1):
            if language == "Swift":
                found = re.match(
                    r"\s*(?:@\w+(?:\([^)]*\))?\s+)*(?:public\s+|internal\s+|private\s+)?import\s+(?:(?:typealias|class|enum|func|let|protocol|struct|var)\s+)?([\w.]+)",
                    line,
                )
            elif language == "Kotlin":
                found = re.match(r"\s*import\s+([\w.*]+)", line)
            else:
                found = re.match(r'\s*#\s*(?:include|import)\s*[<"]([^>"]+)[>"]', line)
            if found:
                db.execute(
                    "insert into native_imports values(?,?,?,?)",
                    (p, line_no, language, found[1]),
                )
    db.execute("insert into sources values(?,?,?)", (p, language, parse))
db.commit()
print(db.execute("select language,count(*) from sources group by language").fetchall())
print(
    db.execute(
        "select parse_status,count(*) from sources group by parse_status"
    ).fetchall()
)
print(
    db.execute(
        "select resolution,count(*) from python_imports group by resolution"
    ).fetchall()
)
print(
    db.execute(
        "select language,count(*) from native_imports group by language"
    ).fetchall()
)
