#!/usr/bin/env bash
# Deploy the Bragd server to its host: build the game service's image here, ship it over ssh, and
# install the units, scripts and coturn's configuration there. Run from the repository's root:
#
#   packaging/server/deploy.sh                    # to root@bragd.mwo.dk
#   BRAGD_HOST=root@other.example packaging/server/deploy.sh
#   BRAGD_SSH="ssh -i ~/.ssh/the-host-key" packaging/server/deploy.sh
#
# The host never builds and no registry is used. Safe to run again: secrets already on the host
# are kept, and the game service starts only once owner-steps.sh has filled in its keys.
set -euo pipefail
HOST=${BRAGD_HOST:-root@bragd.mwo.dk}
# shellcheck disable=SC2206 # BRAGD_SSH may carry options, such as "ssh -i key".
SSH=(${BRAGD_SSH:-ssh} -o BatchMode=yes -o StrictHostKeyChecking=accept-new)
IMAGE=localhost/bragd-server:dev

local_part() {
  cd "$(dirname "$0")/../.."
  podman build -f packaging/server/Dockerfile --ignorefile packaging/server/Dockerfile.dockerignore -t "$IMAGE" .
  # shellcheck disable=SC2016 # The single-quoted part runs on the host.
  podman save "$IMAGE" | gzip | "${SSH[@]}" "$HOST" 'old=$(podman image inspect -f "{{.Id}}" '"$IMAGE"' 2>/dev/null || true)
    gunzip | podman load -q
    new=$(podman image inspect -f "{{.Id}}" '"$IMAGE"')
    echo "$old" > /run/bragd-old-image; [ "$old" = "$new" ] && : > /run/bragd-old-image || true'
  tar -C packaging/server -czf - . | "${SSH[@]}" "$HOST" 'rm -rf /opt/bragd/deploy && mkdir -p /opt/bragd/deploy && tar -xzf - -C /opt/bragd/deploy'
  "${SSH[@]}" "$HOST" /opt/bragd/deploy/deploy.sh --on-host
}

placeholders() {
  cat <<'ENV'
BRAGD_SERVER_DATABASE_URL=FILL_ME_session_pooler_connection_string?sslmode=require
BRAGD_SERVER_SUPABASE_URL=FILL_ME_https://ref.supabase.co
BRAGD_SERVER_SUPABASE_KEY=FILL_ME_publishable_key
BRAGD_SERVER_JWT_SECRET=
BRAGD_SERVER_OAUTH=github
BRAGD_SERVER_TURN_URLS=
BRAGD_SERVER_TURN_SECRET=
ENV
}

on_host() {
  src=/opt/bragd/deploy
  command -v sshfs >/dev/null || DEBIAN_FRONTEND=noninteractive apt-get install -y -q sshfs
  command -v pg_dump >/dev/null || DEBIAN_FRONTEND=noninteractive apt-get install -y -q postgresql-client
  command -v catatonit >/dev/null || DEBIAN_FRONTEND=noninteractive apt-get install -y -q catatonit
  install -d -m 700 /etc/bragd /etc/bragd/coturn
  install -m 755 "$src/backup.sh" "$src/bragd-turn-cert.sh" "$src/set-env.sh" /opt/bragd/

  # The game service's keys: placeholders the first time, then whatever is there is kept.
  [ -e /etc/bragd/server.env ] || (umask 077; placeholders > /etc/bragd/server.env)
  [ -s /etc/bragd/turn.secret ] || (umask 077; openssl rand -hex 32 > /etc/bragd/turn.secret)
  secret=$(tr -d '\n' < /etc/bragd/turn.secret)
  name=bragd.mwo.dk
  grep -q '^BRAGD_SERVER_TURN_SECRET=.' /etc/bragd/server.env \
    || echo "BRAGD_SERVER_TURN_SECRET=$secret" | /opt/bragd/set-env.sh
  grep -q '^BRAGD_SERVER_TURN_URLS=.' /etc/bragd/server.env \
    || echo "BRAGD_SERVER_TURN_URLS=stun:$name:3478,turn:$name:3478,turns:$name:5349" | /opt/bragd/set-env.sh
  [ -e /etc/bragd/backup.env ] || (umask 077; echo 'BRAGD_BACKUP_DIR=/mnt/bragd' > /etc/bragd/backup.env)

  # coturn listens and relays on the host's public address only.
  ip=$(ip -4 -o route get 1.1.1.1 | sed -n 's/.* src \([0-9.]*\).*/\1/p')
  conf=$(mktemp)
  sed "s|^static-auth-secret=.*|static-auth-secret=$secret|" "$src/turnserver.conf" > "$conf"
  printf 'listening-ip=%s\nrelay-ip=%s\n' "$ip" "$ip" >> "$conf"
  install -m 600 "$conf" /etc/bragd/coturn/turnserver.conf
  rm -f "$conf"

  cp "$src"/bragd.network "$src"/bragd-server.container "$src"/bragd-coturn.container /etc/containers/systemd/
  cp "$src"/bragd-backup.service "$src"/bragd-backup-failed.service "$src"/bragd-backup.timer \
     "$src"/bragd-turn-cert.service "$src"/bragd-turn-cert.timer "$src"/mnt-bragd.mount /etc/systemd/system/
  systemctl daemon-reload
  # A network made before IPv6=true keeps IPv4 only; make it again, with only the game service on it.
  if [ "$(podman network inspect bragd --format '{{.IPv6Enabled}}' 2>/dev/null)" = false ]; then
    systemctl stop bragd-server
    podman network rm bragd >/dev/null
    systemctl restart bragd-network.service
  fi

  # Bragd's own folder on the Storage Box; nothing else there is touched.
  echo '-mkdir bragd' | sftp -q -b - storagebox >/dev/null
  install -d -m 700 /mnt/bragd
  systemctl enable --now mnt-bragd.mount bragd-backup.timer bragd-turn-cert.timer
  /opt/bragd/bragd-turn-cert.sh
  systemctl restart bragd-coturn
  systemctl restart bragd-server
  old=$(cat /run/bragd-old-image 2>/dev/null || true)
  [ -z "$old" ] || podman rmi "$old" >/dev/null 2>&1 || true
  rm -f /run/bragd-old-image

  systemctl is-active bragd-coturn mnt-bragd.mount bragd-backup.timer
  if grep -q FILL_ME /etc/bragd/server.env; then
    echo "bragd-server waits for its keys: run packaging/server/owner-steps.sh"
  else
    curl -sf --retry 20 --retry-delay 1 --retry-all-errors 127.0.0.1:8090/v1/config >/dev/null && echo "bragd-server: up"
  fi
}

case "${1:-}" in
  --on-host) on_host ;;
  *) local_part ;;
esac
