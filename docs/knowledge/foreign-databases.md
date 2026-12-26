[← README](../../README.md) · [Docs index](../README.md) · [Knowledge](README.md)

# Foreign databases

A Foreign database is a game file in someone else's format. Bragd opens it where it is and reads it in place: it does not copy it, convert it or change it. You can list its Games, filter and sort them, step through one, import the file into a Library, or save a copy. In F1 this is the `databases` entry.

![The Databases page at its Files tab: a PGN file open, its Games listed with players, ratings, result, date, event and ECO, a filter for player and one for opening](../screenshots/databases-1100.png)
*Databases → Files, with a PGN file open.*

![One Game in replay: the board, Analyse beside Flip board and Close above it, the evaluation profile over the moves with a comment, and the headers](../screenshots/databases-replay-1100.png)
*A Game in replay, with its evaluation profile.*

![The same page in a narrow window: the sidebar folded away, the list below the buttons](../screenshots/databases-390.png)
*The Files tab at 390 px wide.*

## How to reach it

1. In the sidebar, open a Family and choose **Databases**. The *Files* tab is the first.
2. Press **Open a file…** and choose a file. The dialog shows the game files Bragd reads. Before a file is open, the tab names the formats Bragd reads for the page's Family: SGF on Go's page, KIF and CSA on Shogi's.
3. Click a row, or move to it with **Tab** and press **Enter** or **Space**, to open the Game.
4. In replay, **←** and **→** step through the moves, **Home** and **End** go to the start and the end.

| Button | What it does |
|---|---|
| **Open a file…** | Opens a game file. One file is open at a time |
| **Import into Library** | Starts a Helper job that imports the file into the default Library, with the Source `file`. A large import first says what it will take ([below](#before-a-large-import)) |
| **Save as…** | Writes a copy of the file somewhere else |
| **Close** | Closes the file |

The file stays open while the window runs, so you can leave the page and come back to it.

## What it needs

Only the file. These formats open:

| Format | Files |
|---|---|
| PGN (chess and its Variants, xiangqi PGN) | `.pgn`, `.pgn.gz`, `.pgn.zst`, `.pgn.bz2` |
| SCID 4 and 5 | `.si4`, `.si5` |
| ChessBase | `.cbh`, `.cbv` |
| SGF (go) | `.sgf` |
| KIF and CSA (shogi) | `.kif`, `.kifu`, `.csa` |
| PDN (draughts) | `.pdn` |
| Senet and Ur, Bragd's own ([Game records](game-records.md)) | `.senet`, `.ur` |
| Backgammon matches, GNU Backgammon's ([Game records](game-records.md)) | `.mat`, `.sgf` with `GM[6]` |
| Tafl, OpenTafl's ([Game records](game-records.md)) | `.otg` |

A large file is listed while it is read, with the count so far. The list is kept on disk, not in memory, so a database of any size opens, and opens again at once ([below](#why-does-a-large-database-open-at-once-the-second-time)). A file whose players, events and openings take more than 256 MB of names is listed up to there, and a line says so. So does a file that cannot be read to its end, and a SCID 4 or ChessBase database cut short, with how many Games are missing. An import of such a file is [not complete](helper.md#why-does-a-job-say-not-complete). A packed file (`.pgn.zst`, `.pgn.bz2`, `.pgn.gz`) is unpacked only as far as an import may unpack it ([Largest unpacking ratio](#why-does-a-packed-file-stop-saying-it-unpacks-too-far)), so a Lichess month opens whole. Only the rows in sight are asked of Rust, so scrolling stays quick. A list of millions of Games is taller than a window can lay out, so its scroll bar stands for all of them: it still reaches the last Game, and a small move of it passes many Games.

Replay draws a board for chess (and Chess960, from the `Variant` header), shogi, go, Senet, Ur, backgammon and tafl: a go file's Games are played again from the empty board, with their set-up stones. Draughts and xiangqi Games list their moves without a board for now, because their readers give no position per move; import them into a Library to step through them on a board. **Analyse** above the board opens the position in Analyse, with the moves that led to it.

## Before a large import

An import of more than 100,000 Games does not start at once. A box first says what it will take, and **Import into Library** in it starts the import, **Cancel** leaves it.

![The Files tab with a large PGN file open and the box before its import: about how many Games, how much disk the Library grows by, roughly how long it takes, and the two buttons](../screenshots/databases-import-check-1100.png)
*The box before a large import.*
<!-- screenshot: databases-import-check-1100.png: the box before a large import, its Disk line at 4.8 kB a Game -->

| Line | Where it comes from |
|---|---|
| Games | The count once the file is read to its end. While it is still being read, the Games read so far scaled up by the share of the file read, and the line says *About*. SCID and ChessBase keep one record per Game of the same length, so for them that is close to exact; for PGN it is an estimate |
| Disk | At most 4.8 kB a Game: 4.2 kB the Game keeps, and 0.6 kB a large import takes until its end ([Libraries](libraries.md#how-long-does-a-very-large-import-take-and-how-much-space)). It is the most the Library grows by: Games it holds already add nothing |
| Time | 1.5 to 3 milliseconds a Game. The quick end is what was measured on a busy desktop, the slow end allows for a slower machine or disk |
| Free space | Shown when the disk that holds the Library has less room than the import may take, with 1.2 kB a Game for the sort at its end in the temporary folder counted too. Then the box shows even for a small import, and **Cancel** is the default button |

A smaller import starts at once, as before.

## Settings and config.toml

Foreign databases share these settings with importing:

| Setting | `config.toml` key | Default | What it does |
|---|---|---|---|
| Library folder | `knowledge.library` | empty: `<data>/bragd/libraries` | Where the Library that imports land in is kept |
| Largest unpacking ratio | `knowledge.max_unpack_ratio` | `50` | How many times its own size a packed game file may unpack to before reading it stops, whether it is opened or imported |

## Questions

#### Does opening a file change it?

No. Bragd reads it in place and writes nothing to it. It is only written when you choose **Save as…** and pick the same file, and then Bragd asks first if the file was downloaded.

#### What counts as downloaded?

A file in a Source's download folder (inside the Helper's folder), or in your `~/Downloads` folder. Writing over one is allowed but discouraged: the next fetch may replace it, and its Games in the Library still name it.

#### How do I filter the list?

Type part of a name in *Player*, or an opening or ECO code in *Opening or ECO*. Click a column heading to sort by it. A go file is filtered by player only and is not sorted.

#### Why does a Game list its moves without a board?

Its reader gives no position for each move yet. That is so for draughts and xiangqi files. Chess, shogi and go Games show a board, and so does every Game in a [Library](libraries.md).

#### What is the line under the moves?

The evaluation profile, when the file carries one (ChessBase's `[%evp]` comment). White's advantage is up, Black's down, capped at ten pawns. A mark shows where you are in the Game.

#### Where did the clock times and evaluations go?

Lichess and other sites put commands such as `[%clk 0:03:00]` and `[%eval 0.17]` in the comment of every move. Bragd leaves them out of the comments it shows, as a Library replay does. The rest of the comment is kept.

#### Why does a Game stop part way?

The file has a move that cannot be played from the position before it. Bragd shows the moves up to that one and names it. In draughts this includes a man moving backwards or two squares without a capture, and a king passing over a piece.

#### How does Bragd read a chess game's FEN tag?

It is forgiving, as files need. Missing move counters are filled in. An en passant square that no pawn can take on is dropped, and then castling rights that no rook backs. Chess960 castling may be written either way: `KQkq` names the outermost rooks, and `HAha` names each rook's file. A FEN that is no position a game could reach, for example one where the side not to move is in check, is not read: the Game starts from the usual position.

#### Why does a packed file stop, saying it unpacks too far?

Opening a packed file keeps the same rule as importing one ([Sources](sources.md#why-did-an-import-stop-saying-the-file-unpacks-too-far)). Once the file has unpacked to more than *Largest unpacking ratio* times its packed size, 50 unless you change it, reading stops and the Games read so far stay listed. The first 64 MB unpacked always pass. A real file stays far below: a Lichess month unpacks to about 7 times its size. If a file you trust stops, raise the ratio in *Settings → Knowledge* and open it again.

#### Why does Bragd ask before some imports and not others?

An import of more than 100,000 Games takes several minutes and half a gigabyte of disk or more, so Bragd says so first. A smaller one starts at once, unless the disk has no room for it.

#### How exact is the time?

Not very. It is a range from one measurement: a million Games in 25 minutes on a busy desktop. A slower disk, a busy machine or a Library already large makes it longer. The job line counts the Games as they come in.

#### Why does a large database open at once the second time?

The first time a file is read whole, its list of Games (where each starts, its players, date, result and opening) is kept in Bragd's cache, at `<cache>/bragd/chess/tables`: 52 bytes a Game, about 520 MB for 10 million. Only the names stay in memory. The next time, the list is read from there and the file is not read again. A file changed since, by size or time, is read again. A list is removed after 30 days unopened, or when the lists take more than 4 GB together, the oldest first. Disk use shows them as *Games tables of Foreign databases*. LumbrasGigaBase OTB (SCID 5, 13.5 million Games, 4.5 GB) was read in 11 to 65 seconds on a busy desktop, with under 200 MB more memory, and opened again in a fraction of a second.

#### Can I open EPD files or Polyglot books here?

Not from this page yet. Polyglot books are added on the [Opening books](../engines/opening-books.md) page.

---
[← Previous: Knowledge](README.md) · [Next: Game records →](game-records.md)
