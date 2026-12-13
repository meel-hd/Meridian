#!/bin/sh
set -eu
if [ "$#" -eq 1 ] && [ "$1" = db:migrate ]; then
  model-index migrate --force
fi
exec model-index "$@"
