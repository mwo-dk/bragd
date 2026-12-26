[← README](../../README.md) · [Docs index](../README.md) · [Knowledge](README.md)

# Libraries

A Library is Bragd's own store of Games: one SQLite file ending in `.bragd`. Imports land in it, and each Game appears once, however many Sources brought it. Every Game remembers its Sources. The default Library is `main.bragd`.

![The Libraries tab: main.bragd listed with its Games, size, Duplicates and Near-duplicates, its tabs and Export to Parquet, its Games below, and the Source priority list at the bottom](../screenshots/databases-libraries-1100.png)
*Databases → Libraries.*

## How to reach it

1. In the sidebar, open a Family and choose **Databases**, then the **Libraries** tab.
2. The table lists every `.bragd` file in the Library folder, with its Games, Duplicates and Near-duplicates of the Family whose page you are on, and its size. Click a name to open it.
3. An open Library has its own tabs: **Games**, **Duplicates**, **New Slice**, and one button per saved Slice (a kept copy is marked ⧉). **Export to Parquet** sits under them ([Export to Parquet](parquet-export.md)).
4. **Games** lists the Library's Games of the Family whose page you are on: chess Games on the chess page, go Games on the go page.
5. Click a Game to step through it on its board: **←**, **→**, **Home** and **End**. Its moves are written as its Family writes them, and its comments and move glyphs (`!`, `?!`) show where the file had them.
6. **Analyse** above the board opens the position in [Analyse](../engines/analyse.md), with the moves that led to it, so the Game can be analysed or reviewed from there.

![A go Game of the Library on the go board, stepped to its last move, its moves listed beside it as 1. e5 2. g7 and so on, with Analyse, Flip board and Close above](../screenshots/library-replay-go-1100.png)
*Go → Databases → Libraries: a go Game stepped through on its board.*

Games get into a Library in three ways:

- **Import into Library** on the *Files* tab, for the file that is open ([Foreign databases](foreign-databases.md)).
- A [Source](sources.md) that is on, when the Helper fetches it.
- *Keep as a separate copy* on a [Slice](slices.md), which makes a new Library beside the first.

Imports are jobs of the [Helper](helper.md). They show in the sidebar's Helper line and on the Jobs page.

## What it needs

Nothing to install. The Helper does the imports, and a window starts it when none runs. A Game of any Family from a Library replays on its board: a chess Game is written out as PGN and read back, and the others are played again from their start, each move found by the position it leads to.

## Settings and config.toml

| Setting | `config.toml` key | Default | What it does |
|---|---|---|---|
| Library folder | `knowledge.library` | empty: `<data>/bragd/libraries` | Where Libraries are kept. Sources and imports go into `main.bragd` there |
| Source priority | `knowledge.source_priority` | `["twic", "lichess-db"]` | When Duplicates disagree on a header, the Source listed first wins ([Duplicates](duplicates.md)) |
| Largest unpacking ratio | `knowledge.max_unpack_ratio` | `50` | How far a packed game file may unpack before its import, or reading it in place, stops ([Sources](sources.md#why-did-an-import-stop-saying-the-file-unpacks-too-far)) |

`<data>` is your system's data folder: `~/.local/share` on Linux and the BSDs, `~/Library/Application Support` on macOS and `%APPDATA%` on Windows. See [Files on disk](../reference/files.md).

## Questions

#### Why do the counts change from one Family's page to another?

The Games, Duplicates and Near-duplicates are counted for the page's Family only, as its Games list is. One Library holds the Games of every Family; its size is the whole file's.

#### Is a Library a database server?

No. It is one SQLite file you can copy, back up or move like any other file. Nothing listens on the network.

#### Why is my Library empty?

Nothing has been imported yet. Open a file and press **Import into Library**, or turn on a Source. The first import makes `main.bragd`.

#### Can I have more than one Library?

Yes. Every `.bragd` file in the Library folder is listed. Sources and **Import into Library** always use `main.bragd`; a Slice kept as a separate copy becomes a Library of its own.

#### Does importing the same file twice double its Games?

No. A Game already in the Library is recognised by its moves and kept once. Its Source is recorded again only if it is a new one. Imports are safe to repeat, which is why a job cut short starts again from the start.

#### Why does a Game from my Library have no comments?

A Library keeps the comments and move glyphs of a Game's main line from 0.5.0. A Library made before that kept only the moves and headers. Import the same file again: each Game already there gets its comments, and nothing is added twice. Comments in variations are not kept, since a Library keeps only the main line.

#### What does a Library do with very large files?

A PGN or PDN file, packed or not, and every zip is read as a stream, one Game at a time. Nothing is unpacked to disk, and memory stays small whatever the file's size. The Games are read on every core.

#### How long does a very large import take, and how much space?

A Library takes about 4.2 KB a chess Game of 80 plies: a month of Lichess Games, 68 plies a Game on average, took 3.8 KB a Game. About 28 bytes a ply are the positions: 8 for the key of each position in the Game's own row, and about 20 in the index of every position, which finds the Games that reach a position. A million Games took 25 minutes on a busy desktop, about half of it making the indexes at the end. LumbrasGigaBase's 13.5 million Games take some six hours there and about 57 GB of disk.

A large import into a Library bigger than itself takes more while it runs, for each Game past its first 20,000:

| Where | About | For how long |
|---|---|---|
| The Library | 0.6 kB a Game: its chain of positions, kept for the end to find the shorter Games it extends | Until the import ends. The space then stays in the file, and the Games added next take it before the file grows |
| SQLite's temporary folder (`SQLITE_TMPDIR`, else `TMPDIR`, else `/var/tmp`, else `/tmp`) | 1.2 kB a Game: those chains sorted, at the import's end | Until the import ends |

A million Games past the first 20,000 take about 0.6 GB more in the Library and 1.2 GB in the temporary folder.

Before an import of more than 100,000 Games starts, Bragd says how many Games it will add, the disk and a range of time, and warns when the disk has less room ([Before a large import](foreign-databases.md#before-a-large-import)).

Once an import has added 20,000 Games, it keeps the positions of the Games it brings for its end, and writes them there in one sorted pass. There it also looks, with one search a new Game, for the longer Games each new Game is the start of, and, in one sorted pass for the whole import, for the shorter Games each new Game extends. Duplicates are still found as the Games come in. Once it has also added as many Games as the Library had before, it sets the Library's search indexes aside as well and makes them again at its end, in one pass. It then looks for the shorter Games from the Library's side instead, with one search for each Game of the Library: as the import is at least as big as the Library, that costs no more than the import itself. Meanwhile the Library stays usable, but searches by player, ECO, date or rating are slow while the indexes are aside, and a search by position finds the Games the import brings only once it ends. The last minutes of such an import go to this work, with its count standing still. If the import is cut off, the next time the Library is opened writes the positions, makes the indexes again and looks for the Near-duplicates it left.

#### Why is my Library indexed again after an update?

Bragd now keeps a Library's positions in a smaller layout: each Game holds the keys of its positions in its own row, and one index of every position finds the Games that reach it. The first time the new Bragd opens a Library made before, it moves the Library to that layout and indexes its positions again. A small Library takes a moment; one of millions of Games takes a while, once. Its Games, Sources and Slices stay as they were, and the file ends up about 13% smaller.

A later update adds one more index, of each Game's Family, so a Family's page counts its Games without reading every Game. It is built the first time that Bragd opens the Library: one read through the Games, once.

The same update keeps a count of each Family's Duplicates and Near-duplicates, so the Libraries page shows them without reading every Source and pair. The first time it opens a Library it counts them once; from then on each import, merge and deletion keeps the counts up.

#### Does the Games list show only the Family I came from?

Yes. On the chess page the Games tab lists the Library's chess Games, on the go page its go Games, and so on, filtered further by the player you type. The Libraries table counts every Game, whatever its Family. A Slice can be limited to one Variant of the Family as well.

#### Which Variant ids does a Library store?

The ids of Bragd's own Variants, the same as in *Settings → Game families* and `config.toml`: `chess`, `chess960`, `kingofthehill`, `draughts` (international), `checkers`, `draughts-brazilian`, `xiangqi`, `shogi`, `go-9`, `go-13` and `go-19`. A PGN `Variant` tag of `Standard` or `From Position` is `chess`. A Variant Bragd does not play keeps its own name in lower case, without spaces: `three-check`, `go-7`, `gametype-22`.

---
[← Previous: Game records](game-records.md) · [Next: Duplicates →](duplicates.md)
