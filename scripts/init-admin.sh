#!/bin/sh
set -eu
if [ "$#" -ne 2 ] || [ -z "$1" ] || [ ! -f "$2" ]; then
  echo "Usage: $0 username password-file" >&2; exit 2
fi
exec docker compose run --rm -T \
  -e "ADMIN_USERNAME=$1" -e ADMIN_PASSWORD_FILE=/dev/stdin \
  migrate admin:init < "$2"
