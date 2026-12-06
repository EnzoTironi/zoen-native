import os, collections, io, json, re, subprocess, sys, tarfile

rev = sys.argv[1]


def git(*args):
    return subprocess.check_output(["git", "-C", "work/zoen", *args])


files = git("ls-tree", "-rz", "--name-only", rev).decode().rstrip("\0").split("\0")
files = [
    p
    for p in files
    if not p.startswith("docs/dev/architecture-graph/")
    and p.endswith((".rs", ".kt", ".swift"))
    and not any(
        x in p.split("/")
        for x in ("tests", "test", "fixtures", "examples", "generated")
    )
]
groups = collections.defaultdict(list)
tar = tarfile.open(fileobj=io.BytesIO(git("archive", rev, "--", *files)))
for file in files:
    lines = tar.extractfile(file).read().decode().splitlines()
    for i, line in enumerate(lines):
        sig = re.match(r"^(\s*)(?:[\w()<>]+\s+)*(?:fn|func|fun)\s+(\w+)\b", line)
        if not sig:
            continue
        pad, name = sig.groups()
        j = i
        while (
            j + 1 < len(lines)
            and j - i < 25
            and not lines[j].rstrip().endswith(("{", ";"))
        ):
            j += 1
        if not lines[j].rstrip().endswith("{"):
            continue
        end = j + 1
        while end < len(lines) and end - j <= 140 and lines[end] != pad + "}":
            end += 1
        if end >= len(lines) or lines[end] != pad + "}" or end - j < 6:
            continue
        body = "\n".join(
            l.strip()
            for l in lines[j + 1 : end]
            if l.strip() and not l.strip().startswith("//")
        )
        if len(body) >= 170 and body.count("\n") >= 4:
            groups[(file.rsplit(".", 1)[-1], body)].append([file, i + 1, name])
groups = [
    (key[0], len(key[1]), rows)
    for key, rows in groups.items()
    if len(set(x[0] for x in rows)) > 1
]
groups.sort(key=lambda group: -group[1])
open(os.environ.get("ZOEN_GRAPH_CLONES", "work/graph-clones.json"), "w").write(
    json.dumps(groups)
)
for language, n, group in groups[:40]:
    print(language, n, ", ".join(f"{f}:{i}/{name}" for f, i, name in group)[:380])
print(len(groups), "candidates")
