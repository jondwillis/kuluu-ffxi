#!/bin/sh
# usage: sql.sh < file.sql   -- runs stdin in the xi-trial database container (credentials stay inside it)
docker --context xi-trial exec -i xi-trial-database-1 sh -c 'mariadb -uroot -p"$MARIADB_ROOT_PASSWORD" "$MARIADB_DATABASE"'
