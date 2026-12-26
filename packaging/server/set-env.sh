#!/bin/sh
# Set KEY=value lines read from standard input in the game service's env file, keeping the rest.
# owner-steps.sh pipes the keys it asks for through ssh, so no remote shell ever sees them.
set -eu
f=${BRAGD_ENV_FILE:-/etc/bragd/server.env}
umask 077
tmp=$(mktemp "$f.XXXXXX")
cp "$f" "$tmp"
while IFS= read -r line; do
  key=${line%%=*}
  case $key in BRAGD_[A-Z_]*) ;; *) echo "set-env.sh: not a Bragd key: $key" >&2; rm -f "$tmp"; exit 1 ;; esac
  grep -v "^$key=" "$tmp" > "$tmp.new" || true
  printf '%s\n' "$line" >> "$tmp.new"
  mv "$tmp.new" "$tmp"
done
chmod 600 "$tmp"
mv "$tmp" "$f"
