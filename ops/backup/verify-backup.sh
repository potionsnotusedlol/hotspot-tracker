#!/usr/bin/env bash
# Run with libpq credentials and CREATEDB on a trusted host. Quiesce writes before verification.
set -euo pipefail
umask 077
: "${PGDATABASE:?Set PGDATABASE to the source database name}"
out=${1:?Supply a private output directory}
mkdir -p "$out"
work=$(mktemp -d "$out/hotspot-XXXXXXXX")
target=hotspot_restore_${work##*-}
archive="$work/database.dump"
echo "Backup directory $work"
pg_dump --format=custom --file="$archive"
pg_restore --list "$archive" > "$work/contents"
inventory() {
    psql -X -v ON_ERROR_STOP=1 -At -d "$1" <<'SQL'
SELECT version, encode(checksum, 'hex'), success FROM public._sqlx_migrations ORDER BY version;
SELECT format('SELECT %L, count(*) FROM public.%I;', tablename, tablename)
FROM pg_tables WHERE schemaname='public' ORDER BY tablename
\gexec
SQL
}
inventory "$PGDATABASE" > "$work/source"
createdb --template=template0 "$target"
trap 'dropdb "$target"' EXIT
pg_restore --exit-on-error --single-transaction --dbname="$target" "$archive"
inventory "$target" > "$work/restored"
diff -u "$work/source" "$work/restored"
echo "Restore verified"
