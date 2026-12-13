#!/bin/sh
set -eu
case "${MODEL_INDEX_DB_PASSWORD:?Supply a randomly generated database password}" in
  *[!0-9a-fA-F]*) echo 'MODEL_INDEX_DB_PASSWORD must be hexadecimal.' >&2; exit 1 ;;
esac
if [ "${#MODEL_INDEX_DB_PASSWORD}" -lt 32 ]; then echo 'MODEL_INDEX_DB_PASSWORD must have at least 32 hex digits.' >&2; exit 1; fi
if [ "${1:-}" = --check-only ]; then exit 0; fi
# Import the password through psql's environment instead of its process arguments.
psql -X --set ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname model_index <<'SQL'
\getenv app_password MODEL_INDEX_DB_PASSWORD
CREATE ROLE model_index WITH LOGIN NOSUPERUSER NOCREATEROLE NOCREATEDB NOREPLICATION NOBYPASSRLS PASSWORD :'app_password';
ALTER DATABASE model_index OWNER TO model_index;
REVOKE ALL ON DATABASE model_index FROM PUBLIC;
REVOKE CREATE ON SCHEMA public FROM PUBLIC;
SQL
