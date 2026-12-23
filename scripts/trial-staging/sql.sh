#!/bin/sh
# usage: sql.sh < file.sql   or   sql.sh 'QUERY'
# Runs the query argument, or else stdin, in the xi-trial database container (credentials stay inside it).
# Without an argument it refuses a terminal stdin instead of waiting on it.
if [ "$#" -gt 1 ] || { [ "$#" -eq 0 ] && [ -t 0 ]; }; then
  echo "usage: sql.sh < file.sql   or   sql.sh 'QUERY' (one quoted argument)" >&2
  exit 2
fi
if [ "$#" -eq 1 ]; then
  exec <<EOF
$1
EOF
fi
exec docker --context xi-trial exec -i xi-trial-database-1 sh -c 'mariadb -uroot -p"$MARIADB_ROOT_PASSWORD" "$MARIADB_DATABASE"'
