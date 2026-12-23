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
| Backgammon | GNU Backgammon's match text (`.mat`) and SGF ([below](#backgammon-matches)) | `backgammon` |
| Tafl | OpenTafl's game records (`.otg`, [below](#tafl-game-records)) | `tafl` |

A PGN game tagged `[Variant "Shatranj"]` is played by shatranj's rules: alfils and ferzes, no
castling, and a pawn that becomes a ferz. Its moves name the alfil `E` and the ferz `F`, or
`B` and `Q` as some programs write them; a FEN tag may use either pair of letters too.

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

## Backgammon matches

`backgammon::parse` reads a match: GNU Backgammon's match text (`.mat`, as Jellyfish and other
programs write it too), or an SGF file of backgammon games (`GM[6]`, as GNU Backgammon saves
them; `backgammon::is_sgf` tells one from a Go file). An SGF text starts with `(`; anything else
is read as match text. Each game is played by `rules-backgammon`, and `chess::scan` (with
`Format::Backgammon`) lists a file's games.

For each game it gives the players, the scores before it, the match length, whether it is the
Crawford game, and its outcome (winner, how, and the points). For each action it gives who
acted, what they did, the position after it (checkers on each point of each side, on the bar,
borne off, and the side to move) and the cube (value, and its owner or centred):

| Action | `.mat` | SGF |
|---|---|---|
| A roll and the turn played with it | `52: 13/11 13/8` | `W[52mkmh]` |
| A roll that moves nothing | `66:` | `B[66]` |
| A roll, then a resignation | `52:` with no move, then `Wins` | `RE[W+2R]` |
| A double, a take, a drop | `Doubles => 2`, `Takes`, `Drops` | `W[double]`, `B[take]`, `B[drop]` |

White is the `.mat` file's left-hand player and SGF's `W`; Black the right-hand player and `B`.

### Match text

```text
; [Event "Winter cup"]

 3 point match

 Game 1
 Anna : 0                       Bram : 0
  1) 31: 8/5 6/5                    42: 8/4 6/4
  2)  Doubles => 2                  Drops
      Wins 1 point
```

- `;` and `#` lines before the first game are comments; a `[Name "value"]` comment is a tag.
  `[Variation]` names the array each game starts from: `Backgammon`, `NackGammon`, or
  hypergammon with 1 to 3 checkers a side (`Hypergammon1`, `3-chequer hypergammon`; 3 when no
  number is given). Any other is refused with `Error::Unsupported`. `[Crawford "Off"]` turns the
  Crawford rule off.
- `N point match` gives the match length (0, or none, for money play).
- Each game starts at a `Game N` line. The next line has the players and their scores.
- Each numbered line has White's entry on the left and Black's on the right. An entry alone on a
  line is told by its column: from column 20 on, it is Black's. Tabs stop every 8 columns.
- Moves are in the mover's own point numbers, `25` or `bar` for the bar, `0` or `off` for borne
  off, `*` for a hit. A checker's steps may be written as one (`24/13` for 6-5) and the same move
  twice as `13/7(2)`: the reader plays the legal turn they name, taking the one that hits least
  when they name several.
- `Beavers => N` and `Raccoons => N` are read as the player's take and a double at once
  (`Kind::Take`, then `Kind::Double`), which the other player must take.
- `Wins N points` must agree with how the game ended. When it has not ended, the other player
  resigned: `N` is the cube times one, two or three.
- The Crawford game is the first in which one player, not both, is a point from winning the
  match. Its cube is out of play (`Cube::in_play`).

### SGF

As in [the SGF backgammon spec](https://www.red-bean.com/sgf/backgammon.html): points `a` (White's
1-point, Black's 24-point) to `x`, `y` the bar and `z` borne off. A move is the dice, then each
checker's from and to. `MI` gives the match length (`length`) and the scores (`ws`, `bs`); `PW`
and `PB` the players; `RU` the Crawford game (`CrawfordGame`), no cube (`NoCube`) or the array
(`Nackgammon`, `Hypergammon1` to `Hypergammon3`); `AE`, `AW`, `AB`, `PL`, `CV` and `CO` (or `CP`)
a position and cube set up; `DI` the dice of the next move, or at the game's end dice thrown and
not played; `RE` the result, checked like `Wins`. A `double` straight after the other player's
is a beaver or a raccoon. Only each game's main line is read.

### What stops a game

A word that is not what the format has there stops the game with `Error::Unreadable`; an action
the rules refuse with `Error::Refused` and the rules' `PlayError`; another variant or another
SGF game with `Error::Unsupported`; a result that is not
the board's with `Error::Result`. At most `MAX_GAMES` (10,000) games of a match and
`MAX_ACTIONS` (10,000) actions of a game are read.

## Tafl game records

`tafl::parse` reads an OpenTafl game record (`.otg`), as [OpenTafl's notation
spec](https://github.com/jslater89/OpenTafl/blob/master/opentafl-notation-spec.txt) defines it,
and plays its main line with `rules-tafl`. `chess::scan` (with `Format::Tafl`) lists it: one game
a file, the attackers as White and the defenders as Black, and the ruleset's key in the `Opening`
tag.

```text
[attackers:Anna]
[defenders:Bram]
[result:-1]
[rules:dim:7 start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/]

1. b4-b6 e4-e6
2. f4-f6xe6 c4-c6
3. ---
```

- **Tags** are `[name:value]`, kept in the file's order. `attackers`, `defenders`, `event`,
  `site`, `date` and `result` (`1` the attackers won, `-1` the defenders, `0` a draw, `?`) are
  the usual ones. `position` sets up a position on the rules tag's board.
- **The rules tag** is OpenTafl Notation's rules string. Its rules entries are read by
  `rules_tafl::Rules::set_otn`, over OpenTafl's defaults (`rules_tafl::rules::OTN_DEFAULTS`):
  `esc`, `ks` (`s`, `c`, `m`, `w`), `ka` (`y`, `a`, `h`, `n`), `sw`, `efe`, `surf`, the
  throne's `cenp`, `cenhe`, `cenh` and `cenre`, the squares of the corners and the throne
  (`cor`, `cen`) and the corners' `corh`, fortresses (`afor`, `dfor` and their `h`, `p`, `s` and
  `re` lists), speed limits (`spd`), Linnaean capture (`linc`), jumps (`kj`, `nj`, `cj`, `mj`,
  `gj`), berserk moves (`ber`) and the threefold rule (`tfr`, a draw by default; it replaces any
  ban on repeating). The reader finds the one of `rules-tafl`'s rulesets
  (Copenhagen, Fetlar, brandubh, tablut) they describe. When none has those rules, the rules are
  the nearest ruleset of the board's size with the tag's in place of its own, under the nearest
  one's `key`. A board none of them has (13 to 19 squares, odd) takes every ruleset on that
  board, and the nearest of them. `Game::rules` is their `Ruleset`, and `Game::full_rules` the
  `rules_tafl::Rules` with the ones a `Ruleset` cannot say (`ks:c`, `ka:a`, `ka:h`, `cenh` naming
  the defenders, and everything after the throne's lists above). `atkf` says who moves first, and `start` (or `starti`, rank by rank from the
  top) where the pieces stand: soldiers, the king, knights, commanders, mercenaries and guards
  (`t`, `K`, `n`, `c`, `m`, `g`, upper case for the defenders). The rest must say what Bragd's
  rulesets can (only the king on a corner or the throne, no attackers' king, a piece list that
  names a side's other pieces names its soldiers too), or the game stops with
  `Error::Unsupported` and the entry. `name` is not looked at.
- **Turns** are a number and a move of each side: `12. d1-d3 h6-h9`, and in a berserk game the
  extra moves of a piece that captured. A move is `from-to`, a jump `from^to`, a berserk move
  `from=to` and a berserk jump `from^=to`, with an optional piece letter before it (`Ke5-e1`),
  captures after `x` (`f4-f6xe6/g5`) and info symbols after (`+`, `-`, `++`, `--`). A jump must
  pass over a piece and a berserk move must be the berserker's (`Error::Unreadable`). Captures written must be the ones the rules take
  (`Error::Captures`); none written is not checked. `---` is a resignation by the side to move.
- `[...]` blocks after the first turn are comments, and turns of a variation (`2a.1.1a.`) are
  skipped: only the main line is read.

For each move it gives who moved, the move, the squares it captured (a mercenary taken stays,
on the other side) and the position after it
(`Position::piece_at` for each square, and the side to move). A move the rules refuse stops the
game with `Error::Refused` and the rules' `MoveError`; a word that is no move with
`Error::Unreadable`; a `result` tag that the board or a resignation contradicts with
`Error::Result`. The rules end a game at their ply cap (`rules_tafl::PLY_CAP`, 400).

## Versions

The crate has its own version, apart from Bragd's. Programs that use it pin an exact version.
Changes are listed in Bragd's [docs/changelog.md](https://github.com/mwo-dk/bragd/blob/master/docs/changelog.md)
and its decision record [docs/adr/0008](https://github.com/mwo-dk/bragd/blob/master/docs/adr/0008-one-game-file-crate-shared-from-bragd.md).

## Licence

MIT.
