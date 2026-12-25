[← README](../../README.md) · [Docs index](../README.md) · [Knowledge](README.md)

# Sources

A Source is where Games come from, such as The Week in Chess. When a Source is on, the [Helper](helper.md) fetches it on its schedule and imports its Games through its Routes: into `main.bragd` unless you add others. Every Source is off until you turn it on, and its size per fetch and schedule, such as *about 1.5 MB a week*, is shown before it downloads anything. You can also add any address of a game file as a custom URL Source, and remove it again.

![The Sources tab for chess: The Week in Chess, the Lichess database, the FICS games database and PGN Mentor, each with its size, last fetch, Options and Fetch now, then LumbrasGigaBase with a line saying to download it by hand and open its .si5 file, and pychess with a line saying this version cannot fetch it yet, both with no box to tick, the rating lists with More lists folded, and Add a custom URL at the bottom](../screenshots/databases-sources-1100.png)
<!-- screenshot: databases-sources-1100.png: the LumbrasGigaBase line saying to download it by hand and open its .si5 file under Chess → Databases → Files -->
*Databases → Sources.*

## Contents

- [How to reach it](#how-to-reach-it)
- [The Sources](#the-sources)
- [Options](#options)
- [Routes](#routes)
- [What it needs](#what-it-needs)
- [Settings and config.toml](#settings-and-configtoml)
- [Questions](#questions)

## How to reach it

1. In the sidebar, open a Family and choose **Databases**, then **Sources**. The tab lists that Family's Sources and every custom URL one.
2. Tick a Source to turn it on. **Fetch now** fetches it at once.
3. **Options** opens its schedule, the metered rule, its disk cap, its largest download, what becomes of its downloads and its Routes. Press **Save**.
4. Under *Add a custom URL*, type a name and the address, and press **Add**.
5. A custom URL Source has **Remove** beside *Fetch now*. Press it, then **Remove** again to confirm.

The install wizard's Knowledge step offers TWIC too, ticked ([The install wizard](../getting-started/first-start.md)).

## The Sources

| Id | Source | Family | About a fetch | Default schedule |
|---|---|---|---|---|
| `twic` | The Week in Chess | chess | 1.5 MB | Weekly |
| `lichess-db` | [The Lichess database](source-lichess.md) | chess | 30 GB for a standard month | Monthly |
| `fics` | [The FICS games database](source-fics.md) | chess | 0.3 MB for a month of standard Games over 2000 | Monthly |
| `pgnmentor` | [PGN Mentor](source-pgnmentor.md) | chess | 200 MB the first time, then only new files | Monthly |
| `kgs` | [The KGS archive](source-kgs.md) | go | 185 MB the first time, then only new zips | Monthly |
| `ogs` | [Your OGS Games](source-ogs.md) | go | about 3 kB a Game: your Games the first time, then only those ended since | Daily |
| `lishogi` | [Your Lishogi Games](source-lishogi.md) | shogi | about 2 kB a Game: your Games the first time, then only those since | Daily |
| `custom:<name>` | A custom URL | any | unknown | Weekly |
| `fide-ratings` | International Chess Federation (FIDE) | chess | 45 MB | Monthly |
| `dsu-ratings` | Danish Chess Union (DSU) | chess | 0.5 MB | Monthly |
| `ecf-ratings` | English Chess Federation (ECF) | chess | 4.5 MB | Monthly |
| `cfc-ratings` | Chess Federation of Canada (CFC) | chess | 5.4 MB | Monthly |
| `sshl-ratings` | Finnish Chess Federation (SShL) | chess | 0.75 MB | Monthly |
| `nzcf-ratings` | New Zealand Chess Federation (NZCF) | chess | 0.9 MB | Monthly |
| `ssf-ratings` | Swedish Chess Federation (SSF) | chess | 1 MB | Monthly |
| `lok-ratings` | Czech Chess Federation (ŠSČR) | chess | 4.8 MB | Monthly |
| `fca-ratings` | Colombian Chess Federation (FCA) | chess | 2.1 MB | Monthly |
| `knsb-ratings` | Royal Dutch Chess Federation (KNSB) | chess | 0.8 MB | Monthly |
| `jca-ratings` | Japan Chess Association (JCA) | chess | 0.1 MB | Monthly |
| `eso-ratings` | Hellenic Chess Federation (ΕΣΟ) | chess | 3.9 MB | Monthly |

Some well-known Sources are listed but not fetched by this version: LumbrasGigaBase and pychess. Sources shows each with its address and no box to tick. Under LumbrasGigaBase it says to download it by hand and open its `.si5` file under **Chess → Databases → Files**; under pychess, *This version of Bragd cannot fetch it yet*. The install wizard names those of your Families in one line, *Coming later*.

**Parts and months.** The Lichess database, FICS and PGN Mentor have **What to fetch** in their Options: Variants, game types or sections. The Lichess database and FICS, a file a month, also have **First month**, the month their first fetch starts from. Each has a page of its own, linked in the table.

**TWIC.** The first fetch takes only the newest issue. Each later fetch takes the new issues in order, at most 26 at a time. The zips are imported as they are, without unpacking.

**Rating lists.** FIDE, DSU, ECF, CFC, SShL, NZCF, SSF, ŠSČR and FCA are rating lists, not Games. Each fetch downloads the whole list, and its players replace the list's players from before in `rating-lists.sqlite`, where the [Clubs](../clubs/clubs.md) page finds them by name or ID. They have no Routes and no *After import*. FIDE's list and your own federation's show first, found from Bragd's language and your system's region (Danish or Denmark: the DSU). The others are folded under **More lists** until you turn one on. Where each comes from and on what terms: [Rating lists](../reference/rating-lists.md).

**Your own Games.** The OGS and Lishogi Sources fetch the Games of the account you sign in to under Play online, never anyone else's. Each line says so, and has a box for one Game's address or number with **Fetch this Game**, which imports that Game through the Source's Routes. Fetching one Game does not change where the next fetch goes on from.

**Custom URL.** The address must start with `http://` or `https://` and name a PGN, SGF, KIF, CSA or PDN file, or a zip of them. Each Family's page names only its own: SGF on Go's, KIF or CSA on Shogi's. The whole file is downloaded again on each fetch, since it may have grown.

## Options

| Option | Choices | What it does |
|---|---|---|
| Fetch | Daily, Weekly, Monthly, Only when I ask | How often the Helper fetches it. A month is 30 days |
| Only on a connection that is not metered | on, off | Skips a fetch on a metered connection |
| Keep at most | a size such as `500 MB`, or empty | The oldest downloads go first when the Source's downloads pass this |
| Largest download | a size such as `5 GB`, or empty for `2 GB` | The most one download may take without asking. A bigger one waits for your yes |
| After import | Keep the download, Keep only what the Strip rule keeps, Delete the download | What becomes of a download once imported |
| Address | | A custom URL Source's address |
| What to fetch | Variants, game types or sections | The parts of the Lichess database, FICS or PGN Mentor that are fetched |
| First month | a month such as `2024-01`, or empty | The Lichess database and FICS: the month the first fetch starts from. Empty: only the newest |

## Routes

<!-- screenshot: sources-routes-1100.png: retake as it stands, with Play with Friends in the sidebar (pages.py could not reach this screen on 23 Dec) -->
![The Routes of The Week in Chess: Route 1 into main keeping everything, Route 2 into a new Library named elite keeping Games where both players are rated 2600 or more](../screenshots/sources-routes-1100.png)
*Databases → Sources → Options → Routes.*

A Route is a [Strip rule](strip-rules.md) paired with the Library its Games go to. Every Source starts with one Route: every Game into `main.bragd`. Add more to send Games to other Libraries. For example, TWIC could send every Game to `main` and only Games of 2600 and up to a Library called `elite`.

The download is read once. Each Game is offered to every Route and stored in each Library whose Route keeps it, so one Game can land in several Libraries. A Game that no Route keeps is stored nowhere.

| In Options | What it does |
|---|---|
| Route n: Library | The Library this Route's Games go to: one there already, or **New Library…** |
| Name of the new Library | Letters, digits, `-`, `_` and spaces. The Library file is made on the next fetch, beside `main.bragd` |
| Keep everything | Empties this Route's Strip rule |
| Remove this Route | Takes the Route away. A Source keeps at least one |
| Add a Route | A new Route, with a new Library to name |

Two Routes of one Source cannot go to the same Library. Each Library writes its Games in batches of its own, so a stop leaves each one whole up to its last batch.

## What it needs

A network connection when it fetches, and the Helper. A failed fetch is not tried again for an hour. A download cut short goes on from where it stopped next time.

## Settings and config.toml

A Source's options and what each fetch remembered live in the Helper's `state.json`, not in `config.toml`. Two keys in `config.toml` apply:

| Setting | `config.toml` key | Default | What it does |
|---|---|---|---|
| Library folder | `knowledge.library` | empty: `<data>/bragd/libraries` | Fetched Games go into `main.bragd` there |
| Source priority | `knowledge.source_priority` | `["twic", "lichess-db"]` | Which Source wins a header conflict between [Duplicates](duplicates.md) |
| Largest unpacking ratio | `knowledge.max_unpack_ratio` | `50` | How many times its own size a packed download may unpack to before the import stops |

## Questions

#### Why did an import stop, saying the file unpacks too far?

A packed game file (`.pgn.zst`, `.pgn.bz2`, `.pgn.gz`) is unpacked as it is read. A file of blank blocks can be 100 MB packed and terabytes unpacked, and reading it would take hours. So an import stops once a file has unpacked to more than *Largest unpacking ratio* times its packed size, 50 unless you change it. The Games read before that stay, and the job says it is [not complete](helper.md#why-does-a-job-say-not-complete). The first 64 MB unpacked always pass. Real game files stay far below: a Lichess month of about 30 GB unpacks to about 200 GB, 7 times its size. If a file you trust stops, raise the ratio in *Settings → Knowledge* and import it again. A Source's fetch is tried again an hour later, three times at most. The next import uses the new value. The same ratio holds when a packed file is opened in place as a [Foreign database](foreign-databases.md#why-does-a-packed-file-stop-saying-it-unpacks-too-far).

#### What happens when a Source's file is damaged or cut short?

The Games Bragd could read are imported and stay. The Source's line and the Jobs page say which file it was, how many Games came, how many did not where that is known, and why.

The Source does not move on past what was read. The next fetch asks for the file again, an hour later or when you press **Fetch now**, and downloads only the file that came short. Once it comes whole, the missing Games are in and the line goes away.

A file can be broken at the Source itself. When it comes short in the same way twice in a row, or three fetches in a row come short, the next fetches go on without what is missing, and the line says so. The download stays in the Source's folder unless *After import* deletes it. A Strip rule leaves it as it came. A custom URL's file is downloaded again on every fetch anyway.

#### Does Bragd download anything before I turn a Source on?

No. Every Source starts off. Nothing is fetched until you tick it, or tick it in the install wizard and press Done.

#### Why can I not tick LumbrasGigaBase?

Bragd does not fetch it, and no version is planned to. Each download on its site starts only after you tick that you agree to its CC BY-NC 4.0 licence, which the site records, then passes a security check in the page; agreeing to a licence is yours to do. Sources lists it all the same, so you know where it is. Download the `.7z` yourself, unpack it with 7-Zip, and open its `.si5` file under **Chess → Databases → Files**. It opens in place as a [Foreign database](foreign-databases.md), where its 13.5 million Games list, filter and replay at once. You can also import it into a Library ([Libraries](libraries.md)).

#### Why can I not tick pychess?

pychess.org gives a player's Games only to its own web page, signed in in the browser; its sign-in for other apps only names the player and cannot fetch Games ([pychess.org](../online/pychess.md)). Bragd fetches them once pychess.org offers one. Until then, export your Games yourself: signed in on pychess.org, open `https://www.pychess.org/api/games/user/<your name>/pgn` in the browser, save the page as a `.pgn` file, and open it in Bragd as a [Foreign database](foreign-databases.md).

#### What does "metered" mean here?

A connection NetworkManager marks as metered, such as a phone hotspot. On systems without NetworkManager every connection counts as not metered, so this option never blocks a fetch there.

#### Where do the downloads go?

Into the Helper's folder, `<data>/bragd/helper/sources/<source>/`, one folder per Source, named by its id. Letters, digits and `-` stay as they are, and any other character is written `_` and its hex code, so `custom:club.a` is `custom_3aclub_2ea`. Two Sources never share a folder. The downloads are kept unless *After import* says otherwise or *Keep at most* is passed.

#### Why does a Source ask before a big download?

<!-- screenshot: sources-too-big-1100.png: retake as it stands, with Play with Friends in the sidebar (pages.py could not reach this screen on 23 Dec) -->
![A custom URL Source whose next download is 3.4 GB, more than its limit of 2 GB, with Download it anyway](../screenshots/sources-too-big-1100.png)

Each download may take at most 2 GB, or what you set as *Largest download*. When the server says a file is bigger, nothing is downloaded. The Source's line then says how big it is, with **Download it anyway**, and a notice says so. Your yes covers that one download, and the limit applies again after it. When the server does not say how big a file is, the download stops as it passes the limit. Raise *Largest download* to take it.

#### Why was a Source not fetched on time?

It may be paused because the disk is over your limits ([Disk watch](disk-watch.md)), the machine may be on battery, the connection may be metered, or the last try failed less than an hour ago. Its line shows the last error.

#### Does a fetch need a window open?

No, when the Helper is running. It stays ten minutes after the last window closes, or all the time with *Start with my session* ([The Helper](helper.md)).

#### Can one Game be in two Libraries?

Yes, when two of its Source's Routes keep it. Each Library has its own copy, merged with its own [Duplicates](duplicates.md). Removing it from one Library leaves the other.

#### What became of the Strip rule a Source had before Routes?

It became the Source's one Route, to `main.bragd`, with that rule. Nothing else changed.

#### Can I remove a custom URL Source?

Yes. Press **Remove** beside *Fetch now*, then **Remove** again. Its options and its downloads are deleted. The Games it brought stay in your Libraries. A Source with a fetch or a Strip job queued or running cannot be removed until the job ends. The built-in Sources cannot be removed: untick one to turn it off.

---
[← Previous: Export to Parquet](parquet-export.md) · [Next: The Lichess database →](source-lichess.md)
