#!/bin/sh
set -eu
repo=$(cd "$1" && pwd)
mkdir -p "$2"
out=$(cd "$2" && pwd)
bin=${PG_BIN:-$(pg_config --bindir)}
"$bin/postgres" --version >"$out/postgres-version.txt"
grep -Eq 'PostgreSQL\) 16([. ]|$)' "$out/postgres-version.txt" || { echo 'PostgreSQL 16 necessário' >&2; exit 2; }
cluster=$(mktemp -d /tmp/zoen-schema.XXXXXX)
trap '"$bin/pg_ctl" -D "$cluster/db" -m fast stop > /dev/null 2>&1 || true; rm -rf -- "$cluster"' EXIT
"$bin/initdb" -D "$cluster/db" --no-locale -E UTF8 --no-sync >"$out/init.log"
"$bin/pg_ctl" -D "$cluster/db" -l "$cluster/log" -o "-c listen_addresses='' -c unix_socket_directories='$cluster'" -w start >/dev/null
git -C "$repo" archive --format=tar -o "$cluster/migrations.tar" HEAD -- crates/zoen-relay/migrations
tar xf "$cluster/migrations.tar" -C "$cluster"
for sql in "$cluster"/crates/zoen-relay/migrations/*.sql; do
 "$bin/psql" -X -q -h "$cluster" -d postgres -v ON_ERROR_STOP=1 -1 -f "$sql" >> "$out/migration.log"
done
"$bin/psql" -X --csv -h "$cluster" -d postgres -c "SELECT table_name,column_name,ordinal_position,data_type,is_nullable FROM information_schema.columns WHERE table_schema='public' ORDER BY table_name,ordinal_position" > "$out/columns.csv"
"$bin/psql" -X --csv -h "$cluster" -d postgres -c "SELECT t.relname AS table_name,c.conname,pg_get_constraintdef(c.oid) AS definition FROM pg_catalog.pg_constraint c JOIN pg_class t ON c.conrelid=t.oid JOIN pg_namespace n ON t.relnamespace=n.oid WHERE n.nspname='public' ORDER BY 1,2" > "$out/constraints.csv"
