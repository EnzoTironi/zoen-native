#!/bin/sh
set -eu
if [ "$#" -ne 5 ]; then echo "uso: abrir-sqlite.sh SWIFT HEADERS DYLIB QUALIFICATION.JSON SAIDA" >&2; exit 2; fi
swift=$1
headers=$2
dylib=$3
qualification=$4
out=$5
mkdir -p "$out"
[ ! -e "$out/client-before.sqlite" ] || { echo 'escolha uma saída nova' >&2; exit 2; }
src=$(CDPATH='' cd "$(dirname "$0")" && pwd)
probe=$(mktemp -d)
trap 'rm -rf -- "$probe"' EXIT
swiftc -I "$headers" "$swift" "$src/main.swift" "$dylib" -o "$probe/abrir"
libdir=$(cd "$(dirname "$dylib")" && pwd)
DYLD_PRINT_LIBRARIES=1 DYLD_LIBRARY_PATH="$libdir" "$probe/abrir" "$out/client-before.sqlite" 2>"$probe/loaded"
grep -Fq "$libdir/$(basename "$dylib")" "$probe/loaded" || { echo 'O carregador não confirmou a dylib qualificada' >&2; exit 1; }
python3 - "$swift" "$qualification" "$out/native-provenance.json" "$dylib" <<'PY'
import hashlib,json,pathlib,sys
swift,qualification,out,dylib=map(pathlib.Path,sys.argv[1:])
meta=json.loads(qualification.read_text())
dll=hashlib.sha256(dylib.read_bytes()).hexdigest()
assert any(a['sha256']==dll for b in meta['builds'] for a in b['artifacts'])
out.write_text(json.dumps({'dylib_sha256':dll,'swift_source_sha256':hashlib.sha256(swift.read_bytes()).hexdigest(),'qualification_source_sha256':meta['sourceSha256']})+'\n')
PY
