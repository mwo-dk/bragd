[← README](../../README.md) · [Docs index](../README.md) · [Knowledge](README.md)

# The Helper

The Helper is a background process, `bragd-helper`, shared by every Bragd window. It fetches Sources, imports files into Libraries, finds Duplicates, applies Strip rules, runs Disk watch and plays [Engine matches](../engines/matches.md), so the windows stay quick. One Helper serves all windows of one user. In F1 this is the `helper` entry.

![The Jobs page: the Helper's jobs with what each does, its progress and its status, and Cancel on the running one](../screenshots/jobs-1100.png)
*The Jobs page, opened from the Helper line in the sidebar.*

![The install wizard's Helper step: Start with my session, with its explanation](../screenshots/wizard-helper-1100.png)
*The last step of the install wizard.*

## How to reach it

- The sidebar's footer shows the Helper: *Helper idle*, *N jobs* with the running job's progress, *Paused on battery*, *Reaching the Helper…* while it starts or restarts (a request made meanwhile, such as a translation, waits up to three seconds for it first), or *Helper out of reach*. Click it to open the **Jobs** page.
- The Jobs page lists every job, its progress and status (queued, running, done, not complete, failed, cancelled). **Cancel** stops one. **Try again** dials a Helper that could not be reached.
- *Start with my session* is in *Settings → Knowledge* and in the install wizard's last step.

You never start the Helper yourself. A window that finds none starts the `bragd-helper` beside its own program.

## How long it runs

- It stays ten minutes after the last window closes, then leaves.
- Turning *Start with my session* on registers the Helper with your session and starts it, so it runs from login and stays until you log out. Turning it off takes the registration away. When registering fails, the switch stays off and the error is shown.
- It does not leave while a job runs, unless the job is paused on battery.
- The registration is what `bragd-helper --service on` writes too: a systemd user unit on Linux, an XDG autostart entry on the BSDs and in the Flatpak, a LaunchAgent on macOS, or a Run entry on Windows. `bragd-helper --service off` takes it away, and `bragd-helper --service` prints `on` or `off`. See [Command line](../reference/command-line.md).

Jobs run one at a time, in the order asked. Engine matches run beside them, one match at a time, so a long match never holds up a Source. While the machine runs on its battery, downloads, imports, merges and matches pause until it is plugged in again. The BSDs and illumos always count as on mains.

## Versions

Windows and the Helper speak protocol version 1, one line of JSON per request and per reply.

- A window of a newer version makes the Helper leave, and starts its own.
- An older window that speaks the same protocol is served. One that does not is refused, and says to restart Bragd.
- A newer Helper never steps down for an older window.

So the Helper survives an upgrade until a window of the new version opens, or until the upgrade replaces its program file. It looks at that file about every 5 seconds. When the file was changed, replaced or removed, it leaves with a failure code, so systemd and launchd start the new program in its place. On macOS this stops the system from killing the old Helper and reporting a crash. The Homebrew cask also stops the Helper before an upgrade or uninstall. In the Flatpak and the AppImage the Helper cannot see its program replaced, so it stays until no window needs it.

## What it needs

The `bragd-helper` program beside `bragd-gui`. Every installer puts it there. Nothing else.

## Settings and config.toml

| Setting | `config.toml` key | Default | What it does |
|---|---|---|---|
| Start with my session | `helper.start_with_session` | `false` | The Helper keeps running while no window is open, instead of leaving after ten minutes |
| Library folder | `knowledge.library` | empty: `<data>/bragd/libraries` | Where Sources and imports land |
| Source priority | `knowledge.source_priority` | `["twic", "lichess-db"]` | Read when the Helper starts; saving it restarts the Helper |

## Its folder

Everything the Helper keeps is in `<data>/bragd/helper/`:

| File | What it is |
|---|---|
| `helper.lock` | Held while a Helper runs, so a second one leaves at once |
| `helper.addr` | The address and two tokens, one for each side; only you can read it |
| `helper.log` | What it did and what went wrong, with times in UTC |
| `state.json` | Its jobs, the Sources' options and Routes with their Strip rules, and what each fetch remembered |
| `sources/` | The Sources' downloads |

Windows reach it over a Unix socket in this folder. On Windows it is a loopback TCP port, guarded by the token.

## Questions

#### What does the Helper do?

It fetches Sources, imports into your Libraries and finds Duplicates, so the windows stay quick. It also applies Strip rules and checks the disk against your limits.

#### When does it stop?

Ten minutes after the last window closes, unless *Start with my session* is on. It also leaves when an update replaces its program, and the new one takes over.

#### Does turning on *Start with my session* start it at login?

Yes. The switch registers the Helper with your session, as `bragd-helper --service on` does, and starts it now. A Helper that was already running stays too.

#### What happens to a job if the Helper stops in the middle?

It starts again from its beginning when the next Helper starts. That is safe, because importing a Game already there merges it into itself. A job whose file has gone fails and says so.

#### Why does a job say *not complete*?

![The Jobs page: an import of a SCID database that is not complete, with 13 Games read and 17 missing because the file is cut short, and a fetch of The Week in Chess whose zip could not be read to its end](../screenshots/jobs-short-1100.png)

An import or a fetch ended, but not every Game of its file came in. The Games that were read are in the Library. Below the job, each such file has a line with the Games read and why the rest are not there:

| It says | Why |
|---|---|
| Games that could not be read | These Games are listed in the file, but their moves are not in it, as when a SCID database's `.sg4` file or a ChessBase database's `.cbg` file is cut short. A Game too long for Bragd to read whole is counted here too, and not stored, rather than stored cut short: a Game over 16 MiB, or a PGN, PDN or xiangqi Game with a line over 1 MiB. The Foreign database viewer says so for such a Game, rather than showing it cut short |
| The file is cut short | The file says it has more Games than are in it. Only a SCID 4 database and a ChessBase database say how many they have; ChessBase counts its texts with its Games |
| Only the first Games are listed | The file has more Games than Bragd lists at once: 100,000 in a Go SGF file, 10,000 in a backgammon match or as many as hold a million moves in all, or players, events and openings whose names take more than 256 MB |
| The file could not be read to its end | Reading failed part way: a packed file that is damaged or ends too soon, or one that unpacks too far, or a SCID database's names file that ends in the middle of a name, which leaves `?` for some players, events and sites. In a zip, the file inside is named |

Get a whole copy of the file and import it again. Games already there are not stored twice. What a Source's fetch does about it is in [Sources](sources.md#what-happens-when-a-sources-file-is-damaged-or-cut-short).

A PGN, PDN, SGF, KIF or CSA file that is not packed has no count of its Games. When such a file was cut short, Bragd cannot tell, so check the last Game yourself.

#### Why does the sidebar say *Helper out of reach*?

The window could not start or dial a Helper. It asks again after 30 seconds, or at once with **Try again** on the Jobs page. `helper.log` says why.

When the Helper's program is missing, Settings → Knowledge, Settings → Peers and Sources say so and name where Bragd looked for it: `bragd-helper` beside `bragd-gui`. Reinstall Bragd to put it back.

#### Does the Helper use the network?

Only to fetch the Sources you turned on, and never on a metered connection for a Source set to avoid one. It listens only on a socket in its own folder, or on loopback on Windows.

#### Can two users on one machine share a Helper?

No. Each user has their own, in their own data folder.

---
[← Previous: Language model](language-model.md) · [Next: Peers →](../peers/README.md)
