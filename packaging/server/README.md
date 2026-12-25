# The game service

The Bragd server is a Supabase project and this game service beside it
([ADR 0005](../../docs/adr/0005-bragd-server-on-hosted-supabase.md)). The game service is
`crates/bragd-server`. It referees Games between Bragd players with Bragd's own rules and keeps
them in the project's Postgres. It runs at `https://bragd.mwo.dk`, Bragd's default *Bragd server
address*. Nothing here is deployed by a workflow: `deploy.sh` ships it from a dev machine, and
`owner-steps.sh` walks the owner through what needs their accounts.

## Deploying

| File | What |
|---|---|
| `deploy.sh` | Builds the image here, ships it over ssh (`podman save` into `podman load`), installs everything below on the host, and starts what has its keys. Safe to run again |
| `owner-steps.sh` | A wizard for the owner's part: the Supabase keys, the migrations, GitHub sign-in, the Hetzner Cloud Firewall. It checks each step: DNS with `dig`, a STUN probe, TLS on 5349, the service's answer |
| `bragd.network` | Quadlet: Bragd's own podman network, shared with no other service on the host |
| `bragd-server.container` | Quadlet: the game service on `127.0.0.1:8090`. Skipped, not restarted forever, while its env file still holds `FILL_ME` placeholders |
| `bragd-coturn.container` | Quadlet: coturn, on the host network, as root with no capabilities and a read-only file system |
| `Caddyfile.bragd` | The site in the host's shared `/etc/caddy/Caddyfile` |
| `mnt-bragd.mount` | The Storage Box's `bragd` folder at `/mnt/bragd`, over SFTP (`sshfs`) |
| `bragd-turn-cert.sh` and its `.service` and `.timer` | Copy Caddy's certificate for `bragd.mwo.dk` to coturn daily, and restart coturn when it changed |
| `set-env.sh` | Sets `BRAGD_*` keys read from standard input in `/etc/bragd/server.env`, so no remote shell sees them |

```sh
packaging/server/deploy.sh          # from the repository's root; BRAGD_HOST=root@… for another host
packaging/server/owner-steps.sh     # then, once, the owner's steps
```

On the host, everything of Bragd's is its own: the units named `bragd-*`, the `bragd` network,
`/etc/bragd/` (root only, `700`), `/opt/bragd/` and `/mnt/bragd`. Only coturn's ports face the
internet; the game service is reached through Caddy. The Caddy site is added by hand, once: copy
`/etc/caddy/Caddyfile` to a dated backup beside it, append `Caddyfile.bragd`, then

```sh
podman exec -w /etc/caddy systemd-caddy caddy validate --config /etc/caddy/Caddyfile
podman exec -w /etc/caddy systemd-caddy caddy reload   --config /etc/caddy/Caddyfile
```

and check that the host's other sites still answer. If one does not, put the backup back and
reload at once.

## The database

The tables, their row-level security and their grants are the migrations in
`supabase/migrations/`, in the Supabase CLI's layout. Apply them to the project with
`supabase db push`, or paste them in order into the SQL editor.

The game service connects as a role that may switch to `authenticated` (Supabase's `postgres`
role may). Each request runs as `authenticated` with the caller's token claims set, as Supabase's
own API does, so the row-level security decides what a caller may read and write. Only the
referee's writes, made after the rules have checked a move, step out of that role.

*Delete my account* (`DELETE /v1/me`) runs `bragd.forget` from
`supabase/migrations/…_delete_account.sql` as that role too. It deletes the caller's row in
`auth.users`, whose cascades take everything else, so the role must be allowed to delete there, as
Supabase's `postgres` role is. A player cannot run it themselves. Three things outlive the account
without its id (`…_hardening.sql`): reports about the player, with the name they had; a Club they
made, passed to another member; and Chat lines both players kept.

Supabase grants its API roles everything on every new table in `public`. The migrations take that
back and grant each table column by column, and later tables start with nothing: a new table's
migration grants what players may do with it, or they can do nothing.

### Limits

What one account may write, enforced in the database, so they hold through Supabase's own API too.
Past a limit the answer is 429 `too_often`.

| What | Limit |
|---|---|
| Reports | 20 a day |
| Invite codes | 20 at once; a code lasts 7 days |
| Clubs | 5 a day |
| Open challenges | 10 at once; a challenge lasts 7 days |
| Games started | 200 a day |
| Friend requests | 50 a day |
| Chat lines | 30 a minute |
| Tournaments and arenas made | 5 a day |
| Tournaments and arenas joined | 50 a day |

The game service also allows each signed-in caller 120 requests at once and 4 a second after
that. Each connection has 20 seconds to send its request and read the answer, and carries one
request; at most 8 requests use the database at once.

### Moderators

A moderator makes [open arenas](../../docs/clubs/open-arenas.md), reads the reports made from
them, and removes a player from one and voids their results. Only the operator names one, in the
table `public.moderators`, which no API role reads or writes:

```sql
insert into public.moderators (player)
  select id from public.profiles where name = 'Their name';
-- and to take it away:
delete from public.moderators where player = (select id from public.profiles where name = 'Their name');
```

Run it in the SQL editor or with `psql` as the service role. Deleting the account removes the
moderator with it.

## Running it

`deploy.sh` does this. By hand, the same image runs as

```sh
podman build -f packaging/server/Dockerfile --ignorefile packaging/server/Dockerfile.dockerignore -t localhost/bragd-server:dev .
podman run -d --init --name bragd-server -p 127.0.0.1:8090:8080 --env-file /etc/bragd/server.env localhost/bragd-server:dev
```

`--init` lets the container stop at once: the service itself does not wait for a signal. Put a TLS proxy in front of it, set to buffer each request's body before passing it on (Caddy and nginx do by default) and to limit connections from one address. The service drops a connection that takes over 20 seconds, but only the proxy sees who opens them. Bragd's Settings → Online → *Bragd server address* is that
proxy's `https://` address.

`/etc/bragd/server.env` is root's alone (`chmod 600`). `podman --env-file` takes each value as it stands, so write `KEY=value` with no quotes.

| Variable | What |
|---|---|
| `BRAGD_SERVER_DATABASE_URL` | The project's Postgres, as a connection string with `sslmode=require` |
| `BRAGD_SERVER_SUPABASE_URL` | The project's address, `https://<ref>.supabase.co`. Its signing keys are read from `/auth/v1/.well-known/jwks.json` |
| `BRAGD_SERVER_SUPABASE_KEY` | The project's publishable (anon) key, handed to Bragd for signing in |
| `BRAGD_SERVER_JWT_SECRET` | The project's legacy JWT secret, while its tokens are still signed with HS256. Leave it empty once the project uses signing keys |
| `BRAGD_SERVER_OAUTH` | The sign-in providers turned on in the project, such as `github,google` |
| `BRAGD_SERVER_LISTEN` | Where it listens; `0.0.0.0:8080` by default |
| `BRAGD_SERVER_TURN_URLS` | The STUN and TURN addresses a Call may use, such as `stun:turn.example.org:3478,turn:turn.example.org:3478,turns:turn.example.org:5349` |
| `BRAGD_SERVER_TURN_SECRET` | The secret shared with coturn (`static-auth-secret`). Empty: Calls get STUN only |

## Backups

`backup.sh` dumps the project's Postgres with `pg_dump` into `BRAGD_BACKUP_DIR`, the Storage Box
mounted on the host, and **deletes backups older than 30 days**. Run it daily from a timer. Backups
are kept for 30 days, so a deleted account is gone from them 30 days after it was deleted. They are
restored for nothing but recovering the server. `backup.sh --check` tests the pruning, the
clean-up after a failed dump, the alarm, and that the password is not on `pg_dump`'s command line.

The password is taken out of `BRAGD_SERVER_DATABASE_URL` and handed to `pg_dump` in its
environment (`PGPASSWORD`), so other users of the host cannot read it in `/proc`. A failed dump
leaves no `.part` file behind. A failed run starts `bragd-backup-failed.service`, which logs a
critical message and runs `BRAGD_BACKUP_ALERT` when it is set.

`bragd-backup.service` runs `backup.sh` once, and `bragd-backup.timer` starts it every day at about
03:30. `Persistent=true` makes a run missed while the host was off happen at the next boot, and
`RequiresMountsFor=/mnt/bragd` stops the run, rather than filling the host's own disk, when the
Storage Box is not mounted. It takes the database's address from `/etc/bragd/server.env`, and
`BRAGD_BACKUP_DIR=/mnt/bragd` and `BRAGD_BACKUP_ALERT` from `/etc/bragd/backup.env`; while the
address is still a placeholder, the run is skipped. `deploy.sh` installs and enables all of it, with
`pg_dump` from the host's `postgresql-client`, in the project's major version or newer.

Set `BRAGD_BACKUP_ALERT=…` in `/etc/bragd/backup.env` to a command that reaches you, such as
`mail -s 'Bragd backup failed' you@example.org </dev/null`. Without it, a failure is only logged.
Test a run with `systemctl start bragd-backup.service`, read `journalctl -u bragd-backup.service`,
and look for a new `bragd-*.dump` in `/mnt/bragd`. Test the alarm with
`systemctl start bragd-backup-failed.service`. To restore, into a throwaway database first:
`pg_restore --no-owner --dbname=<url> /mnt/bragd/bragd-<time>.dump`.

## Calls: signalling and TURN

A Call's offers, answers and ICE candidates go over Supabase Realtime, on a private broadcast
topic `call:<a>:<b>` for each pair of players. The policies in
`supabase/migrations/…_signalling.sql` let only those two join, and only while they are Friends.
In the project's Realtime settings, turn off *Allow public access*, so every channel is private.

The media goes directly between the two machines when it can. When it cannot, it goes through
coturn on this host, still encrypted end to end. `turnserver.conf` is its configuration:

`deploy.sh` sets it up: it writes the configuration to `/etc/bragd/coturn/turnserver.conf` with a
random `static-auth-secret` (kept in `/etc/bragd/turn.secret`) and the host's public address,
copies Caddy's certificate for `bragd.mwo.dk` beside it, and sets `BRAGD_SERVER_TURN_SECRET` and
`BRAGD_SERVER_TURN_URLS`. `GET /v1/turn` then hands each signed-in player credentials of their own
for 12 hours (coturn's TURN REST API).

The host's own firewall is open. The Hetzner Cloud Firewall must let in 3478 (UDP and TCP), 5349
(TCP) and 49160–49260 (UDP); `owner-steps.sh` says how and probes them.

## Tests

`cargo test -p bragd-server` runs the API and the row-level security against a throwaway plain
Postgres: the server named by `BRAGD_TEST_PG`, or a `docker.io/library/postgres` container started
with podman or docker and removed by its id at the end. `tests/pg/supabase-stub.sql` stands in
for what Supabase provides: its roles, `auth.users`, `auth.uid()`, and Realtime's
`realtime.messages` and `realtime.topic()`.
