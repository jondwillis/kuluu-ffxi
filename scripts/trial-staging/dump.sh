#!/bin/sh
# usage: dump.sh OUT.sql '13,14' '1010,1011'  -- full before-dump of every charid table, chars and accounts_sessions
CH="$2"; AC="$3"
docker --context xi-trial exec -i xi-trial-database-1 sh -c '
DB=$MARIADB_DATABASE; Q="mariadb -uroot -p$MARIADB_ROOT_PASSWORD -N $DB"
T=$($Q -e "select table_name from information_schema.columns where table_schema=database() and column_name=\"charid\" order by table_name")
echo "$T" | sed "s/^/-- TABLE /"
mariadb-dump -uroot -p$MARIADB_ROOT_PASSWORD --hex-blob --skip-dump-date --skip-extended-insert --no-create-info --compact --order-by-primary $DB $T --where="charid in ('"$CH"')"
mariadb-dump -uroot -p$MARIADB_ROOT_PASSWORD --hex-blob --skip-dump-date --skip-extended-insert --no-create-info --compact --order-by-primary $DB accounts_sessions --where="accid in ('"$AC"')"
' > "$1"
docker --context xi-trial exec -i xi-trial-database-1 sh -c '
mariadb-dump -uroot -p$MARIADB_ROOT_PASSWORD --hex-blob --skip-dump-date --skip-extended-insert --no-create-info --complete-insert --compact --order-by-primary $MARIADB_DATABASE chars --where="charid in ('"$CH"')"
' >> "$1"
