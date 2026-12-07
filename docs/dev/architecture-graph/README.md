# Reproduce the architecture graph

The collector compares the selected Git revision with `346af1f719b5ca9baa1a6e295b58e24b82b58063`. It produces a queryable SQLite database and a Portuguese Markdown guide. The database identifies the Git commits and the separately measured PostgreSQL and native SQLite catalogs in `evidence_sources`. The collector inventories its own files in `evidence_tool_files` and excludes them from application, language and duplicate counts.

## Get the inputs

Use a full clone so both revisions are available. Set `ZOEN_REF` to the commit or fetched branch under review. For a pull request, use its head ref. The commands below build in disposable directories and read the original clone through Git.

```sh
scratch=$(mktemp -d)
git clone https://github.com/EnzoTironi/zoen-native.git "$scratch/source"
repo="$scratch/source"
git -C "$repo" checkout --detach "${ZOEN_REF:-origin/main}"
revision=$(git -C "$repo" rev-parse HEAD)
collector="$repo/docs/dev/architecture-graph"
catalogs="$scratch/catalogs"
mkdir "$catalogs" "$scratch/run"
```

The measured versions were Cargo/rustc 1.99.1, Node 26.12.0, TypeScript 6.0.3, Python 3.14.10 for the Python AST, Python 3.13.18 for tree-sitter, and PostgreSQL 16.15. The SQLite reader needs FTS5, `table_list` and `table_xinfo`. The original reader reported SQLite 3.54.0. Install the parsers outside the checkout.

```sh
python3.13 -m venv "$scratch/parsers"
"$scratch/parsers/bin/pip" install 'tree-sitter==0.25.2' 'tree-sitter-rust==0.24.0'
npm install --prefix "$scratch/ts" --ignore-scripts --no-save --no-package-lock typescript@6.0.3
export ZOEN_GRAPH_TYPESCRIPT="$scratch/ts/node_modules/typescript"
export ZOEN_GRAPH_RUST_PYTHON="$scratch/parsers/bin/python"
export ZOEN_GRAPH_PYTHON=python3.14
```

## Measure the database catalogs

Put PostgreSQL 16's `pg_config` on PATH, or set `PG_BIN` to its binary directory. Run the collector as a regular OS user. It creates a disposable local cluster, applies the public relay migrations from Git, and writes `columns.csv`, `constraints.csv` and `postgres-version.txt` into the catalog directory.

```sh
sh "$collector/extra/postgres.sh" "$repo" "$catalogs"
```

The native schema probe requires macOS, Xcode with the iOS simulator SDK, and the repository's native build prerequisites. For a fresh qualification, use a disposable clone at the same revision. An explicit target directory enables the project's Cargo source guard and its per-artifact receipt. If a matching qualification is already available, supply its four artifacts to `abrir-sqlite.sh` directly.

```sh
git clone --local "$repo" "$scratch/native"
git -C "$scratch/native" checkout --detach "$revision"
rustup target add aarch64-apple-ios-sim
(cd "$scratch/native" && CARGO_TARGET_DIR="$scratch/native-target" \
  node scripts/build-expo-core.mjs ios --simulator)
module="$scratch/native/apps/zoen/modules/zoen-core"
guard=$(find "$module/generated/cargo-source-guard" -name qualification.json)
sh "$collector/extra/abrir-sqlite.sh" \
  "$module/ios/generated/ClientFFI.generated.swift" "$module/generated/swift/headers" \
  "$(dirname "$guard")/artifacts-1/host/libclient_core.dylib" "$guard" "$catalogs"
```

The probe calls `Client.open` on a new pre-login database. It verifies the dylib selected by dyld against the qualification receipt and records the Swift source, dylib and input hashes in `native-provenance.json`. The extractor reads the schema, columns and foreign keys from `client-before.sqlite`. It includes SQLite internals and FTS shadow tables.

## Generate and inspect the result

```sh
(cd "$scratch/run" && sh "$collector/gerar.sh" "$repo" "$catalogs")
sqlite3 "$scratch/run/outputs/dependencias-zoen.sqlite3" \
  'PRAGMA integrity_check; SELECT * FROM evidence_sources;'
(cd "$scratch/run" && python3 work/graph-engine.py)
```

`outputs/guia-do-grafo.md` explains the queryable tables, edge resolution, cycle analysis and duplicate thresholds. `graph-verify.py` checks the revision, integrity, cycle/clone consistency, SQL catalog references, and the separation between source and evidence tooling. A new native build may produce different binary or receipt hashes on another machine. Compare table definitions and rows when checking schema equivalence.
