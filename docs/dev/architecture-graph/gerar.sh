#!/bin/sh
# Run with an empty working directory. Inputs are external and read-only.
set -eu
if [ "$#" -ne 2 ]; then echo "uso: gerar.sh CHECKOUT DIRETORIO_DOS_CATALOGOS" >&2; exit 2; fi
repo=$(cd "$1" && pwd)
schema=$(cd "$2" && pwd)
src=$(CDPATH='' cd "$(dirname "$0")" && pwd)
[ ! -e work ] && [ ! -e outputs ] || { echo 'execute em um diretório vazio' >&2; exit 2; }
mkdir work outputs
ln -s "$repo" work/zoen
ln -s "$schema" work/schema
cp "$src"/extra/graph-*.py "$src"/extra/graph-source.cjs work/
py=${ZOEN_GRAPH_PYTHON:-python3.14}
rs=${ZOEN_GRAPH_RUST_PYTHON:-python3.13}
rev=$(git -C "$repo" rev-parse HEAD)
baseline=346af1f719b5ca9baa1a6e295b58e24b82b58063
export GIT_OPTIONAL_LOCKS=0
ZOEN_GRAPH_OUTPUT=work/baseline
export ZOEN_GRAPH_OUTPUT
mkdir "$ZOEN_GRAPH_OUTPUT"
metadata() {
  directory="$PWD/work/manifests-$1"
  mkdir "$directory"
  git -C "$repo" archive --format=tar -o "$directory/input.tar" "$1" -- '*.toml' '*.rs' Cargo.lock
  tar xf "$directory/input.tar" -C "$directory"
  (cd "$directory" && cargo metadata --locked --offline --no-deps --format-version 1) > work/graph-cargo.json
}
metadata "$baseline"
static() {
 node work/graph-source.cjs "$1"
 "$py" work/graph-db.py work/graph-cargo.json
 "$py" work/graph-clones.py "$1"
 "$py" work/graph-candidates.py
 "$rs" work/graph-rust.py "$ZOEN_GRAPH_OUTPUT/dependencias-zoen.sqlite3" "$1" work/graph-cargo.json
}
static "$baseline"
mv "$ZOEN_GRAPH_OUTPUT/dependencias-zoen.sqlite3" work/deps-baseline.sqlite3
ZOEN_GRAPH_OUTPUT=outputs
metadata "$rev"
static "$rev"
"$py" work/graph-other-cargo.py
"$py" -W ignore::SyntaxWarning work/graph-native-python.py
"$py" work/graph-baseline.py
"$py" work/graph-pg.py
"$py" work/graph-native-store.py
"$rs" work/graph-sql.py
"$py" work/graph-evidence.py
"$py" work/graph-triage.py
"$py" work/graph-report.py
"$py" work/graph-verify.py "$rev"
test "$(git -C "$repo" rev-parse HEAD)" = "$rev" || { echo 'HEAD mudou durante a coleta' >&2; exit 1; }
