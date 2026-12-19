#!/usr/bin/env bash
# Daily backup of Lucioles: database dump (pg_dump -Fc), photos, compose file, .env.
# Installed as ~/docker/lucioles/backup.sh, run by lucioles-backup.timer (systemd).
# Output: ~/backups/lucioles/<YYYY-MM-DD_HHMMSS>/, 14 days kept. Photos never change once written:
# those already in the previous backup are hard links to it and take no extra space.
set -euo pipefail
umask 077

SERVICE_DIR="$HOME/docker/lucioles"
BACKUP_DIR="$HOME/backups/lucioles"
RETENTION_DAYS=14
DEST="$BACKUP_DIR/$(date +%Y-%m-%d_%H%M%S)"

# Latest backup that has photos, to link unchanged files to.
PREVIOUS="$(find "$BACKUP_DIR" -mindepth 2 -maxdepth 2 -type d -path '*/20*/photos' 2>/dev/null | sort | tail -n 1)"
mkdir -p "$DEST"
cd "$SERVICE_DIR"

# 1. Database (custom format: compressed, selective restore possible).
docker compose exec -T db pg_dump -U lucioles -d lucioles -Fc </dev/null > "$DEST/lucioles-db.dump"

# 2. Photos (after the dump: every photo it mentions is already on disk).
#    -rt: neither owner nor mode, which this user cannot copy and which would prevent linking.
rsync -rt --exclude='*.part' ${PREVIOUS:+--link-dest="$PREVIOUS"} photos/ "$DEST/photos/"

# 3. Config (.env holds the database password).
cp .env docker-compose.yml "$DEST/"

# 4. Checks: the dump is readable, no photo is missing, checksums.
docker compose exec -T db pg_restore --list < "$DEST/lucioles-db.dump" > /dev/null
MISSING=0
while IFS= read -r file; do
  [[ -s "$DEST/photos/$file" ]] || { echo "Missing photo: $file" >&2; MISSING=1; }
done < <(docker compose exec -T db psql -U lucioles -d lucioles -Atc 'SELECT file_path FROM photos' </dev/null)
[[ "$MISSING" -eq 0 ]]
(cd "$DEST" && sha256sum lucioles-db.dump .env docker-compose.yml > SHA256SUMS)

# 5. Rotation: only this script's own dated folders, older than RETENTION_DAYS.
find "$BACKUP_DIR" -mindepth 1 -maxdepth 1 -type d -name '20*' -mtime +"$RETENTION_DAYS" -exec rm -rf {} +

echo "$(date '+%F %T') Backup OK: $DEST ($(du -sh "$DEST" | cut -f1))"
