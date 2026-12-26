# The game service

The Bragd server is a Supabase project and this game service beside it
([ADR 0005](../../docs/adr/0005-bragd-server-on-hosted-supabase.md)). The game service is
`crates/bragd-server`. It referees Games between Bragd players with Bragd's own rules and keeps
them in the project's Postgres. Nothing here is deployed by a workflow: the owner sets it up by hand.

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

```sh
podman build -f packaging/server/Dockerfile --ignorefile packaging/server/Dockerfile.dockerignore -t localhost/bragd-server:dev .
podman run -d --init --name bragd-server -p 127.0.0.1:8080:8080 --env-file /etc/bragd-server.env localhost/bragd-server:dev
```

`--init` lets the container stop at once: the service itself does not wait for a signal. Put a TLS proxy in front of port 8080, set to buffer each request's body before passing it on (Caddy and nginx do by default) and to limit connections from one address. The proxy must set `X-Forwarded-For` to the client's address (Caddy does by default; in nginx, `proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for`): the public watch codes, which need no sign-in, are limited for each address (an IPv6 address by its /64), and the service takes the last address in that header from the proxies named in `BRAGD_SERVER_PROXIES` only. The service drops a connection that takes over 20 seconds, but only the proxy sees who opens them. Bragd's Settings → Online → *Bragd server address* is that
proxy's `https://` address.

| Variable | What |
|---|---|
| `BRAGD_SERVER_DATABASE_URL` | The project's Postgres, as a connection string with `sslmode=require` |
| `BRAGD_SERVER_SUPABASE_URL` | The project's address, `https://<ref>.supabase.co`. Its signing keys are read from `/auth/v1/.well-known/jwks.json` |
| `BRAGD_SERVER_SUPABASE_KEY` | The project's publishable (anon) key, handed to Bragd for signing in |
| `BRAGD_SERVER_JWT_SECRET` | The project's legacy JWT secret, while its tokens are still signed with HS256. Leave it empty once the project uses signing keys |
| `BRAGD_SERVER_OAUTH` | The sign-in providers turned on in the project, such as `github,google` |
| `BRAGD_SERVER_LISTEN` | Where it listens; `0.0.0.0:8080` by default |
| `BRAGD_SERVER_PROXIES` | The addresses or ranges the proxy connects from, comma-separated, such as `10.89.0.1,192.168.0.0/16`; loopback by default. In a container the proxy on the host arrives from the network's gateway, or with rootless podman from one of the host's own addresses, never from loopback: name the private ranges (`10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,fc00::/7`), which is safe while the port is published on `127.0.0.1` only. With none of the proxy's addresses named, every watcher shares the proxy's one limit |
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
`RequiresMountsFor=` stops the run, rather than filling the host's own disk, when the Storage Box
is not mounted. To set it up on the host (as root):

1. Copy `backup.sh` to `/opt/bragd/backup.sh` and keep it executable. Install `pg_dump` from the
   `postgresql-client` package, in the same major version as the project's Postgres or newer.
2. Create `/etc/bragd-backup.env`, readable by root only (`chmod 600`), with two lines:
   `BRAGD_SERVER_DATABASE_URL=postgres://…` (with `sslmode=require`) and
   `BRAGD_BACKUP_DIR=/mnt/storagebox/bragd`. The password stays in this file, never in the repository.
   Add a third line, `BRAGD_BACKUP_ALERT=…`, with a command that reaches you, such as
   `mail -s 'Bragd backup failed' you@example.org </dev/null`. Without it, a failure is only logged.
3. Copy `bragd-backup.service`, `bragd-backup-failed.service` and `bragd-backup.timer` to
   `/etc/systemd/system/`. If the Storage
   Box is mounted elsewhere, run `systemctl edit bragd-backup.service` and set
   `RequiresMountsFor=` to its path under `[Unit]`.
4. Run `systemctl daemon-reload`, then `systemctl enable --now bragd-backup.timer`.
5. Test it once with `systemctl start bragd-backup.service`. Read the result with
   `journalctl -u bragd-backup.service` and look for a new `bragd-*.dump` in the folder.
   `systemctl list-timers bragd-backup.timer` shows the next run. Test the alarm with
   `systemctl start bragd-backup-failed.service`.

## Calls: signalling and TURN

A Call's offers, answers and ICE candidates go over Supabase Realtime, on a private broadcast
topic `call:<a>:<b>` for each pair of players. The policies in
`supabase/migrations/…_signalling.sql` let only those two join, and only while they are Friends.
In the project's Realtime settings, turn off *Allow public access*, so every channel is private.

The media goes directly between the two machines when it can. When it cannot, it goes through
coturn on this host, still encrypted end to end. `turnserver.conf` is its configuration:

1. Install coturn on the host (`apt install coturn`), copy `turnserver.conf` to
   `/etc/turnserver.conf`, and set `static-auth-secret` to a long random value.
2. Give it the TURN name's certificate at the `cert` and `pkey` paths.
3. Open 3478 (UDP and TCP), 5349 (TCP) and 49160–49260 (UDP) in the firewall.
4. Set `BRAGD_SERVER_TURN_SECRET` to the same secret and `BRAGD_SERVER_TURN_URLS` to its
   addresses. `GET /v1/turn` then hands each signed-in player credentials of their own for 12 hours
   (coturn's TURN REST API).

## Tests

`cargo test -p bragd-server` runs the API and the row-level security against a throwaway plain
Postgres: the server named by `BRAGD_TEST_PG`, or a `docker.io/library/postgres` container started
with podman or docker and removed by its id at the end. `tests/pg/supabase-stub.sql` stands in
for what Supabase provides: its roles, `auth.users`, `auth.uid()`, and Realtime's
`realtime.messages` and `realtime.topic()`.
