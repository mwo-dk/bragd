#!/bin/sh
# Copy Caddy's certificate for bragd.mwo.dk to coturn, and restart coturn when it changed.
set -e
src=/var/lib/caddy/caddy/certificates/acme-v02.api.letsencrypt.org-directory/bragd.mwo.dk
dst=/etc/bragd/coturn
if ! cmp -s "$src/bragd.mwo.dk.crt" "$dst/fullchain.pem" || ! cmp -s "$src/bragd.mwo.dk.key" "$dst/privkey.pem"; then
  install -m 600 -o root -g root "$src/bragd.mwo.dk.crt" "$dst/fullchain.pem"
  install -m 600 -o root -g root "$src/bragd.mwo.dk.key" "$dst/privkey.pem"
  systemctl try-restart bragd-coturn
fi
