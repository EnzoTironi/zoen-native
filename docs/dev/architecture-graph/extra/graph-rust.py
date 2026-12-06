"""Index authored Rust file/inline module declarations and explicit module references."""

import collections, io, json, pathlib, posixpath, re, sqlite3, subprocess, sys, tarfile
from tree_sitter import Language, Parser
from tree_sitter_rust import language

parser = Parser(Language(language()))
dest, revision, metadata = sys.argv[1:]
db = sqlite3.connect(dest)
db.executescript(
    """
DROP TABLE IF EXISTS rust_modules;DROP TABLE IF EXISTS rust_items;
DROP TABLE IF EXISTS rust_refs;DROP TABLE IF EXISTS rust_cycles;DROP TABLE IF EXISTS rust_gaps;
CREATE TABLE rust_modules(target TEXT,module TEXT,file TEXT,line INTEGER,form TEXT,cfg TEXT);
CREATE TABLE rust_items(target TEXT,module TEXT,name TEXT,kind TEXT,file TEXT,line INTEGER);
CREATE TABLE rust_refs(target TEXT,source TEXT,destination TEXT,specifier TEXT,kind TEXT,resolution TEXT,file TEXT,line INTEGER,cfg TEXT);
CREATE TABLE rust_gaps(target TEXT,module TEXT,file TEXT,line INTEGER,reason TEXT);
CREATE TABLE rust_cycles(target TEXT,component INTEGER,module TEXT);
"""
)
meta = json.load(open(metadata))
types = {"lib", "bin", "cdylib", "staticlib", "rlib", "proc-macro"}


def git(*args):
    return subprocess.check_output(["git", "-C", "work/zoen", *args])


tracked = (
    git("ls-tree", "-rz", "--name-only", revision).decode().rstrip("\0").split("\0")
)
allrs = {s for s in tracked if s.endswith(".rs")}
arc = tarfile.open(fileobj=io.BytesIO(git("archive", revision, "--", *sorted(allrs))))


def txt(node):
    return node.text.decode()


def pathjoin(*bits):
    return posixpath.normpath(posixpath.join(*bits))


def expanded(n, prefix=()):
    kind = n.type
    if kind == "scoped_use_list":
        yield from expanded(
            n.child_by_field_name("list"),
            (*prefix, *txt(n.child_by_field_name("path")).split("::")),
        )
    elif kind == "use_list":
        for kid in n.named_children:
            if "comment" not in kid.type:
                yield from expanded(kid, prefix)
    elif kind == "use_as_clause":
        for segs, alias in expanded(n.child_by_field_name("path"), prefix):
            yield segs, txt(n.child_by_field_name("alias"))
    elif kind == "use_wildcard":
        yield (*prefix, *txt(n).split("::")), None
    elif kind == "self" and prefix:
        yield prefix, prefix[-1]
    else:
        segs = (*prefix, *txt(n).split("::"))
        yield segs, segs[-1]


def members(text):
    return tuple(x for x in text if x)


def test_disabled(cfg):
    # Three values: only test is fixed to false. Features/targets remain possible.
    cfg = cfg.strip()
    if cfg == "test":
        return False
    m = re.fullmatch(r"(all|any|not)\((.*)\)", cfg, re.S)
    if not m:
        return None
    depth = 0
    parts = []
    start = 0
    for i, char in enumerate(m[2]):
        if char == "(":
            depth += 1
        elif char == ")":
            depth -= 1
        elif char == "," and not depth:
            parts.append(m[2][start:i])
            start = i + 1
    parts.append(m[2][start:])
    values = [test_disabled(x) for x in parts if x.strip()]
    if m[1] == "all":
        return (
            False
            if False in values
            else (True if all(v is True for v in values) else None)
        )
    if m[1] == "any":
        return (
            True
            if True in values
            else (False if all(v is False for v in values) else None)
        )
    return not values[0] if len(values) == 1 and values[0] is not None else None


ident = re.compile(r"^(?:r#)?[A-Za-z_][A-Za-z0-9_]*$")


class Index:
    def __init__(self, target):
        self.target = target
        self.mods = set()
        self.items = collections.defaultdict(set)
        self.alias = collections.defaultdict(dict)
        self.raw = []
        self.walked = set()
        self.issues = []
        self.graph = collections.defaultdict(set)

    def gap(self, m, f, line, reason):
        self.issues.append((self.target, "::".join(m), f, line, reason))

    def source(self, m, file, dirs, cfg, line, form):
        key = (m, file)
        if key in self.walked:
            return
        self.walked.add(key)
        self.mods.add(m)
        db.execute(
            "INSERT INTO rust_modules VALUES(?,?,?,?,?,?)",
            (self.target, "::".join(m), file, line, form, cfg),
        )
        n = parser.parse(arc.extractfile(file).read()).root_node
        if n.has_error:
            self.gap(
                m, file, 1, "tree-sitter grammar recovered at least one syntax node"
            )
        self.nodes(n, m, file, dirs, cfg, True)

    def nodes(self, node, m, file, dirs, cfg, module_scope):
        attrs = []
        for kid in node.named_children:
            if kid.type == "attribute_item":
                attrs.append(txt(kid))
                continue
            if kid.type in ("line_comment", "block_comment"):
                continue
            a = " ".join(attrs)
            attrs = []
            if any(
                test_disabled(condition) is False
                for condition in re.findall(r"#\[cfg\(([^\]]*)\)\]", a)
            ):
                continue
            local_cfg = " ".join(
                x for x in [cfg, *re.findall(r"#\[cfg(?:_attr)?[^\]]*\]", a)] if x
            )
            ty = kid.type
            line = kid.start_point.row + 1
            if ty == "mod_item":
                name = txt(kid.child_by_field_name("name"))
                sub = (*m, name)
                body = kid.child_by_field_name("body")
                if not module_scope:
                    self.gap(m, file, line, "block-local module " + name)
                    continue
                if body is not None:
                    self.mods.add(sub)
                    db.execute(
                        "INSERT INTO rust_modules VALUES(?,?,?,?,?,?)",
                        (self.target, "::".join(sub), file, line, "inline", local_cfg),
                    )
                    self.nodes(
                        body,
                        sub,
                        file,
                        (pathjoin(dirs[0], name), pathjoin(dirs[0], name)),
                        local_cfg,
                        True,
                    )
                else:
                    explicit = re.search(r'#\[\s*path\s*=\s*"([^"]+)"\s*\]', a)
                    opts = (
                        [pathjoin(dirs[1], explicit[1])]
                        if explicit
                        else [
                            pathjoin(dirs[0], name + ".rs"),
                            pathjoin(dirs[0], name, "mod.rs"),
                        ]
                    )
                    found = [p for p in opts if p in allrs]
                    if len(found) != 1:
                        self.gap(sub, file, line, "mod location: " + ", ".join(opts))
                        continue
                    f = found[0]
                    d = posixpath.dirname(f)
                    modbase = (
                        d
                        if explicit or posixpath.basename(f) == "mod.rs"
                        else pathjoin(d, name)
                    )
                    self.source(
                        sub,
                        f,
                        (modbase, d),
                        local_cfg,
                        1,
                        "path" if explicit else "file",
                    )
                continue
            if ty == "use_declaration":
                arg = kid.child_by_field_name("argument")
                for segs, alias in expanded(arg):
                    segs = members(segs)
                    if not segs:
                        continue
                    vis = any(
                        c.type == "visibility_modifier" for c in kid.named_children
                    )
                    kind = "reexport" if vis else "use"
                    if segs[-1] == "*":
                        kind += " glob"
                    self.raw.append((m, segs, kind, file, line, local_cfg))
                    if module_scope and alias and alias != "_":
                        self.alias[m].setdefault(alias, []).append(segs)
                continue
            if module_scope and ty in (
                "function_item",
                "const_item",
                "static_item",
                "trait_item",
                "type_item",
                "struct_item",
                "enum_item",
                "union_item",
                "macro_definition",
            ):
                name = kid.child_by_field_name("name")
                if name:
                    key = txt(name)
                    self.items[m].add(key)
                    db.execute(
                        "insert into rust_items values(?,?,?,?,?,?)",
                        (self.target, "::".join(m), key, ty, file, line),
                    )
            if ty == "macro_invocation":
                if module_scope and re.match(r"include!\s*\(", txt(kid)):
                    match = re.fullmatch(
                        r'include!\s*\(\s*"([^"]+)"\s*\)', txt(kid), re.S
                    )
                    p = pathjoin(posixpath.dirname(file), match[1]) if match else ""
                    if p in allrs:
                        self.source(
                            m,
                            p,
                            (dirs[0], posixpath.dirname(p)),
                            local_cfg,
                            line,
                            "include",
                        )
                    else:
                        self.gap(
                            m, file, line, "include with computed or missing input"
                        )
                continue
            if ty in ("scoped_identifier", "scoped_type_identifier"):
                path = kid
                parts = []
                while path.type in ("scoped_identifier", "scoped_type_identifier"):
                    name = path.child_by_field_name("name")
                    if name is None:
                        break
                    parts.insert(0, txt(name))
                    path = path.child_by_field_name("path")
                    if path is None:
                        break
                if path is not None:
                    parts.insert(0, txt(path))
                    if len(parts) > 1 and all(ident.match(v) for v in parts):
                        self.raw.append(
                            (
                                m,
                                tuple(parts),
                                (
                                    "qualified type"
                                    if ty == "scoped_type_identifier"
                                    else "qualified"
                                ),
                                file,
                                line,
                                local_cfg,
                            )
                        )
                        continue
            self.nodes(
                kid,
                m,
                file,
                dirs,
                local_cfg,
                module_scope and ty == "expression_statement",
            )

    def resolve(self, m, segs, seen=frozenset(), explicit=False):
        # Bare first segments inside paths can name an imported/re-exported item or submodule.
        if not segs:
            return (m, "module")
        head, *rest = segs
        if head == "crate":
            return self.resolve((), rest, seen, True)
        if head == "super" and m:
            return self.resolve(m[:-1], rest, seen, True)
        if head == "self":
            return self.resolve(m, rest, seen, True)
        child = (*m, head)
        if child in self.mods:
            return self.resolve(child, rest, seen, True)
        if head == "*":
            return (m, "glob source")
        if head in self.items[m]:
            return (m, "declared item")
        key = (m, head)
        if key not in seen and len(seen) < 12:
            candidates = self.alias[m].get(head, [])
            if len(candidates) == 1 and candidates[0] != (head,):
                newseg = candidates[0]
                seen = seen | {key}
                out = self.resolve(m, (*newseg, *rest), seen, False)
                if out[0] is not None:
                    return (out[0], "via alias" if out[1] != "prefix" else "prefix")
        return (m, "prefix") if explicit else (None, "external or implicit")

    def finish(self):
        for m, segs, kind, f, line, cfg in self.raw:
            owner, res = self.resolve(m, segs)
            if (
                owner is None
                and kind.startswith("qualified")
                and segs[0] not in ("crate", "self", "super")
            ):
                continue
            source, dest = "::".join(m), "::".join(owner) if owner is not None else None
            db.execute(
                "insert into rust_refs values(?,?,?,?,?,?,?,?,?)",
                (self.target, source, dest, "::".join(segs), kind, res, f, line, cfg),
            )
            # Exclude parent imports, including ubiquitous super::*; concentrate on sibling/domain links.
            if (
                owner is not None
                and m
                and owner
                and res in ("declared item", "module", "via alias")
                and "glob" not in kind
                and m[: len(owner)] != owner
                and owner[: len(m)] != m
            ):
                self.graph[m].add(owner)
        from graphlib import TopologicalSorter

        graph = self.graph
        seen = set()
        order = []
        rev = collections.defaultdict(set)

        def dfs(n, edges, out):
            if n in seen:
                return
            seen.add(n)
            for dest in sorted(edges.get(n, ())):
                dfs(dest, edges, out)
            out.append(n)

        for n, targets in list(graph.items()):
            for dest in targets:
                rev[dest].add(n)
            dfs(n, graph, order)
        seen.clear()
        cid = 0
        for n in reversed(order):
            comp = []
            dfs(n, rev, comp)
            if len(comp) < 2:
                continue
            cid += 1
            db.executemany(
                "insert into rust_cycles values(?,?,?)",
                [(self.target, cid, "::".join(v)) for v in comp],
            )
        db.executemany("insert into rust_gaps values(?,?,?,?,?)", self.issues)


for p in meta["packages"]:
    if p["id"] not in meta["workspace_members"]:
        continue
    for t in p["targets"]:
        if not set(t["kind"]) & types:
            continue
        root = str(pathlib.Path(t["src_path"]).relative_to(meta["workspace_root"]))
        target = p["name"] + "/" + t["name"]
        idx = Index(target)
        d = posixpath.dirname(root)
        idx.source((), root, (d, d), "", 1, "target")
        idx.finish()
db.executescript(
    "CREATE INDEX IF NOT EXISTS rust_dependencies ON rust_refs(target,source,destination);"
)
db.commit()
print(
    db.execute(
        "select count(distinct target),count(*),count(distinct file) from rust_modules"
    ).fetchall()
)
print(
    db.execute(
        "select resolution,count(*) from rust_refs group by resolution"
    ).fetchall()
)
print(
    db.execute(
        "select reason,count(*) from rust_gaps group by reason limit 13"
    ).fetchall()
)
print(
    db.execute(
        "select target,component,count(*) AS n from rust_cycles group by target,component order by n desc limit 20"
    ).fetchall()
)
