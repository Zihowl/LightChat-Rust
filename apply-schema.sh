#!/usr/bin/env bash
# Aplica ChatServer/schema.sql a la base de datos definida en ChatServer/.env.
# Requiere el cliente `mysql` en el PATH (o definir MYSQL_BIN=/ruta/a/mysql).
#
# Uso:  ./apply-schema.sh
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ENV_FILE="$ROOT/ChatServer/.env"
MYSQL_BIN="${MYSQL_BIN:-mysql}"

if [ ! -f "$ENV_FILE" ]; then
  echo "[ERROR] No existe $ENV_FILE (copia .env.example y edítalo)" >&2
  exit 1
fi

DB_URL=""; DB_USER=""; DB_PASSWORD=""
while IFS= read -r line || [ -n "$line" ]; do
  line="${line%$'\r'}"
  case "$line" in ''|\#*) continue ;; esac
  key="${line%%=*}"; val="${line#*=}"
  case "$key" in
    DB_URL) DB_URL="$val" ;;
    DB_USER) DB_USER="$val" ;;
    DB_PASSWORD) DB_PASSWORD="$val" ;;
  esac
done < "$ENV_FILE"

if [ -z "$DB_URL" ] || [ -z "$DB_USER" ]; then
  echo "[ERROR] DB_URL y DB_USER son obligatorias en $ENV_FILE" >&2
  exit 1
fi

# Acepta jdbc:mysql://host:port/db?... o mysql://host:port/db
REST="${DB_URL#jdbc:mysql://}"
REST="${REST#mysql://}"
REST="${REST%%\?*}"
HOST_PORT="${REST%%/*}"
DB_NAME="${REST#*/}"
DB_HOST="${HOST_PORT%%:*}"
if [ "$HOST_PORT" = "$DB_HOST" ]; then DB_PORT=3306; else DB_PORT="${HOST_PORT##*:}"; fi

echo "[INFO] Aplicando ChatServer/schema.sql en $DB_HOST:$DB_PORT/$DB_NAME ..."
MYSQL_PWD="$DB_PASSWORD" "$MYSQL_BIN" -h "$DB_HOST" -P "$DB_PORT" -u "$DB_USER" "$DB_NAME" < "$ROOT/ChatServer/schema.sql"
echo "[INFO] Esquema aplicado correctamente."
