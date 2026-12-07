"""Analyze the Engine lexical component after removing six composition modules."""

import collections
import os
import sqlite3

COMPOSITION = {"engine", "api", "dto", "net", "sync", "client_api"}


def components(nodes, edges):
    forward = collections.defaultdict(set)
    reverse = collections.defaultdict(set)
    for src, dst in edges:
        if src in nodes and dst in nodes:
            forward[src].add(dst)
            reverse[dst].add(src)
    seen = set()

    def visit(node, graph, order):
        if node in seen:
            return
        seen.add(node)
        for other in sorted(graph[node]):
            visit(other, graph, order)
        order.append(node)

    order = []
    for node in sorted(nodes):
        visit(node, forward, order)
    seen.clear()
    groups = []
    for node in reversed(order):
        group = []
        visit(node, reverse, group)
        if len(group) > 1:
            groups.append(sorted(group))
    return sorted(groups, key=lambda g: (-len(g), g))


def measure(db, baseline=False):
    target = "client-core/client_core"
    cycles = "baseline_rust_cycles" if baseline else "rust_cycles"
    refs = "baseline_rust_cycle_refs" if baseline else "rust_refs"
    nodes = {
        row[0]
        for row in db.execute(
            f"""
        SELECT module FROM {cycles} WHERE target=? AND component=(
          SELECT component FROM {cycles} WHERE target=? AND module='engine')
        """,
            (target, target),
        )
    }
    edges = {
        (src, dst)
        for src, dst in db.execute(
            f"""
        SELECT DISTINCT source,destination FROM {refs} WHERE target=?
        AND resolution IN ('declared item','module','via alias') AND kind NOT LIKE '%glob'
        """,
            (target,),
        )
        if src in nodes
        and dst in nodes
        and src != dst
        and not src.startswith(dst + "::")
        and not dst.startswith(src + "::")
    }
    groups = components(nodes - COMPOSITION, edges)
    return len(nodes), len(edges), sum(dst == "engine" for _, dst in edges), groups


if __name__ == "__main__":
    db = sqlite3.connect(
        os.path.join(
            os.getenv("ZOEN_GRAPH_OUTPUT", "outputs"), "dependencias-zoen.sqlite3"
        )
    )
    for label, baseline in [("baseline", True), ("snapshot", False)]:
        nodes, edges, consumers, groups = measure(db, baseline)
        print(
            label,
            nodes,
            "modules,",
            edges,
            "lateral module pairs,",
            consumers,
            "consumers of engine",
        )
        for g in groups:
            print(len(g), ", ".join(g))
