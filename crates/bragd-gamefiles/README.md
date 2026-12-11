# bragd-gamefiles

Readers for board-game files, as [Bragd](https://github.com/mwo-dk/bragd) reads them, and the
games table and position index that make files of millions of games quick to list and search.

| Family | Formats | Module |
|---|---|---|
| Chess | PGN, SCID 4 and 5, ChessBase (`.cbh` and its `.cbv` archives), Polyglot books, EPD and FEN | `chess` |
| Go | SGF | `go` |
| Shogi | KIF, CSA | `shogi` |
| Xiangqi | PGN, DhtmlXQ | `xiangqi` |
| Draughts | PDN | `draughts` |
| Bridge | PBN | `bridge` |
| Senet | `.senet`, Bragd's own ([below](#senet-and-ur-files)) | `senet` |
| Royal Game of Ur | `.ur`, Bragd's own ([below](#senet-and-ur-files)) | `ur` |

| For many games | Module |
|---|---|
| The games pass: where each game starts, its tags and first moves | `chess::scan` |
| The games table: a fixed-size row a game, names apart, filtered and sorted | `chess::table` |
| The position index and its opening tree (chess and xiangqi) | `chess::positions` |

Each reader reads from a source it is handed: anything that is `Read + Seek + Send` (a file, or a
`Cursor` over bytes in memory). It never opens a path. Opening files, unpacking `.gz`, `.zip` or
`.7z` archives and knowing where files live are the caller's.

A database kept in several files under one name (SCID's `.si4`, `.sg4` and `.sn4`; ChessBase's
`.cbh`, `.cbg`, `.cba` and the rest) is handed over as `Files`: a function that opens each file by
its ending.

```rust,ignore
use bragd_gamefiles::chess::{pgn, scid};
use bragd_gamefiles::Source;
use std::{fs::File, path::PathBuf};

let index = PathBuf::from("Club.si4");
let base = scid::Base::open(
    Box::new(move |ending| Ok(Box::new(File::open(index.with_extension(ending))?) as Box<dyn Source>)),
    false,
)?;
let game = pgn::parse(&base.pgn(0)?);
```

Board logic (legal moves, SAN, FEN, keys, throws) comes from the `rules-*` crates.

The table and the index write to any `Write` and read from any `Read + Seek`. Where their files
live, how names are stored and sorted, and when an index is built again are the caller's. The
index's form is `chess::positions::FORM`: keep it with the files and build again when it
differs.

The crate builds with Rust 1.94, is pure Rust with no C, and is tested on Linux, macOS,
Windows, FreeBSD, NetBSD, OpenBSD, illumos and static musl.

Every byte is untrusted. Sizes and counts are checked before use, a game is read up to a limit,
and no input makes a reader panic.

## Senet and Ur files

Senet and the Royal Game of Ur have no common saved-game format, so Bragd defines one: a
`.senet` or `.ur` file. It holds one game or several, each PGN-style tag pairs, a blank line, then
the game's movetext. `senet::parse` and `ur::parse` read one game, played out by `rules-senet`
and `rules-ur`; `chess::scan` (with `Format::Senet` or `Format::Ur`) finds each game of a file
and its tags. `senet::write` and `ur::write` write a game that reads back as the same game.

### Tags

Any tags may be given. These have a meaning:

| Tag | Game | Value | Without it |
|---|---|---|---|
| `Game` | both | `Senet` or `Ur` | The file's ending says which |
| `Variant` | Ur | The rule set: `finkel`, `masters`, `blitz` or `aseb` | `finkel` |
| `First` | Ur | Who throws first: `White` or `Black` | `White` |
| `Position` | both | Where the game starts: the rules crate's picture (`Position::to_picture`). Not with `First` | Senet's opening array, or every Ur piece waiting |
| `White`, `Black` | both | The players. White is the side that moves first in Senet (the evens) and Light in Bragd's Ur | |
| `Result` | both | `1-0` (White won), `0-1` (Black won) or `*`; the same as the movetext's last word | |
| `Event`, `Site`, `Date`, … | both | As in PGN | |

`Game`, `Variant`, `First`, `Position` and `Result` given twice are refused. The writer writes
`Game`, then `Variant`, `First` or `Position` where needed, the other tags in their order, and
`Result` last.

### Movetext

```text
movetext = turn* result
turn     = number "." throw ":" [ move | "--" ]
result   = "1-0" | "0-1" | "*"
```

Words are separated by spaces or line ends. Each throw is a turn, numbered from 1. Who throws
is not written: the rules decide it. A Senet throw of one, four or five, and an Ur move to a
rosette, throw again, so one side may have several turns in a row.

- **The throw** is the number thrown. Senet: `1` to `5` (no marked faces up is `5`). Ur: the
  marked tips up, `0` to the number of dice (`4`, or `3` in Masters' rules).
- **The move** is the rules crate's spelling of it:
  - Senet: `from-to` in houses 1 to 30, `off` for bearing off, and `<` before a move backwards
    (`12-15`, `28-off`, `<12-9`).
  - Ur: `from-to` in steps along the mover's own path, `0` for a piece waiting to enter and one
    past the last step for bearing off (`0-4`, `14-15` in Finkel's rules).
- **`--`** follows a throw that allows no move, and only such a throw.
- **Nothing** follows the game's last throw when its move is not yet played.
- **The result** is the last word. It must agree with the board when a side has borne all its
  pieces off; `1-0` or `0-1` without that is a resignation.

`{ }` and `;` comments and `%` lines are skipped. There are no variations. A throw or move the
rules refuse stops the game there, with `Error::Refused` and why (`Over`, `OutOfTurn`,
`Illegal`); a word that is not what the grammar has there stops it with `Error::Unreadable`. Each
turn read keeps its throw, its move and the position after it. At most `MAX_TURNS` (50,000)
turns are read.

### Examples

```text
[Game "Senet"]
[Event "Club night"]
[White "Anna"]
[Black "Bram"]
[Result "*"]

1. 1: 4-5 2. 5: 10-15 3. 2: 14-16 4. 5: 3-8 5. 2: 8-10 6. 5: 16-21 7. 1: 3-4
8. 2: 21-23 9. 2: 10-12 *
```

White (the evens) throws 1 and moves from house 4 to 5, swapping with Black's piece there;
a 1 throws again, as does the 5 after it.

```text
[Game "Ur"]
[Variant "finkel"]
[White "Carl"]
[Black "Dora"]
[Result "*"]

1. 2: 0-2 2. 1: 0-1 3. 2: 2-4 4. 2: 0-2 5. 4: 1-5 6. 0: -- *
```

White enters a piece two steps; Black enters one; White's 2-4 lands on a rosette and throws
again. After Black's four, White throws nought, which moves nothing.

## Versions

The crate has its own version, apart from Bragd's. Programs that use it pin an exact version.
Changes are listed in Bragd's [docs/changelog.md](https://github.com/mwo-dk/bragd/blob/master/docs/changelog.md)
and its decision record [docs/adr/0008](https://github.com/mwo-dk/bragd/blob/master/docs/adr/0008-one-game-file-crate-shared-from-bragd.md).

## Licence

MIT.
