#!/bin/sh
# Backs up a PostgreSQL database, checks that the copy can be read and deletes the old ones.
#
#   backup-postgres.sh <database> <folder> [days to keep them, 14 by default]
#
# On the computer of the database, as the user "postgres", it needs no password. Every night:
#   sudo install -D deploy/backup-postgres.sh /opt/zingy/backup-postgres.sh
#   sudo install -d -m 700 -o postgres /var/backups/zingy
#   echo '30 3 * * * postgres /opt/zingy/backup-postgres.sh zingy /var/backups/zingy' |
#     sudo tee /etc/cron.d/zingy-backup
# From another computer, set PGHOST, PGUSER, PGPASSFILE and PGSSLMODE=verify-full. Its pg_dump
# can't be older than the server. Keep another copy on a different computer.
set -eu

if [ $# -lt 2 ]; then
    echo "usage: $0 <database> <folder> [days]" >&2
    exit 1
fi
database=$1 folder=$2 days=${3:-14}

# The copies have everything: only whoever makes them can read them.
umask 077
file="$folder/$database-$(date +%Y%m%d-%H%M%S).dump"
trap 'rm -f "$file.part"' EXIT
pg_dump --format=custom --file="$file.part" "$database"
pg_restore --file=/dev/null "$file.part"
mv "$file.part" "$file"

# Only after a good copy, and only this script's own files.
find "$folder" -maxdepth 1 -type f -mtime "+$days" \
    -name "$database-[0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9]-[0-9][0-9][0-9][0-9][0-9][0-9].dump" \
    -exec rm {} +
echo "$file"
