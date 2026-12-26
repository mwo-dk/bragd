# bragd-boards

Interactive board views of game files, as [Bragd](https://github.com/mwo-dk/bragd) plays them, for
a host program that draws them in its own way: a board's cells with pieces and marks, the moves,
stepping through them, picking a piece and then its target, and a file's games and opening-tree
rows by range.

Plain Rust types and functions over
[`bragd-gamefiles`](https://crates.io/crates/bragd-gamefiles) and the `rules-*` crates. There are
no trait objects, callbacks or threads: a host calls a function, reads a plain value back, and
writes whatever adapter its own screens need.

| Part | Type | Use |
|---|---|---|
| One game | `Game` | `Game::open(format, bytes)`; `apply(Event)`, then `view() -> &View`, whose buffers are reused |
| A file's games | `Games` | `Games::open(source, range, format)`; `more(n)` reads on; `count()` is "at least" until done; `rows(from, n, &mut out)`; `game(n)` |
| A file's games kept on disk | `Games::keep` | `keep(rows, names)`: the rows go to two files the host keeps, not memory, and are read back by seeking; true when the files already hold the whole table, which is then done without reading the source; files of a newer version give an `InvalidData` error and are left as they are |
| A source that only streams | `Games::stream` | `Games::stream(format)` for an unpacker (`.gz`, `.zst`, an archive member); `more_from(&mut source, n)` lists on from the same stream; `game_from(n, &mut source, at)` reads on from byte `at` (0: unpacked again from the start, or a seek point the host keeps) and gives where the source is now |
| Opening tree, position search | `Games::tree`, `Games::reaching` | From a position index the host built with `bragd_gamefiles::chess::positions` and handed over with `set_index`; `None` before |
| Playing on from a FEN | `play` | `moves(fen)` and `play(fen, uci)` give each move's SAN, UCI, the position after and its squares (an engine's line turned into SAN); `line_pgn(tags, start, sans)` writes a line as a new PGN game; `annotated_pgn(game, annotator, notes)` writes a reviewed game with each `Note`'s NAG, `[%eval]` and the engine's line as a variation |
| Counting the work | `Work` | Plain `u64` counters from `Game::work` and `Games::work`, for speed tests without a clock |

## The view

| Field | What it holds |
|---|---|
| `family`, `on` | The Game family, and whether its pieces stand in cells or on points (Go and xiangqi) |
| `columns`, `rows`, `cells` | The board as drawn, row by row from the top; each cell a piece name and marks |
| `files`, `ranks` | Edge labels as drawn: a to h and 8 to 1; shogi 9 to 1 and 一 to 九; Go A to T without I |
| `hands` | Shogi's pieces in hand, each a piece name and a count; `Game::hand_marks()` gives their marks |
| `line`, `step` | The line of moves shown (node numbers, `Game::label` names each) and the place in it |
| `branches` | The moves that go on from the position shown, when there is more than one |
| `comment`, `tags`, `result` | The comment at the position shown, the game's tags and result |
| `options` | A question the last pick asked: which piece a pawn promotes to, whether a shogi piece promotes, which capture path a draughts piece takes; empty when none. `Game::option_text(i)` writes option `i` as a move (`a7a8n`, `8h2b+`, `30x23x14`) |
| `marks_drawn` | The squares and arrows the comment at the position shown draws (`[%csl]`, `[%cal]`), with their colours, as drawn cells (chess) |

`Game::tree()` lends the game's moves as `bragd-gamefiles` read them, with the moves played here
added: each node's SAN, NAGs, comments, parent and children, the roots, and `layout()` to write
every variation and comment inline. `Game::go_tree()` does the same for Go.

Piece names are `&'static str`, `family:code`: `chess:wN`, `shogi:+R`, `xiangqi:rC`, `go:b`,
`draughts:wK`. A name a host does not know is drawn as text; `text:?` is a piece this crate does
not know.

Marks are bit flags: `Marks::SELECTED` (the piece picked), `TARGET` (where it can go), `LAST`
(the last move), `CHECK` (a king in check) and `PICKABLE` (a piece the side to move can move, or
a point it can play on).

## Events

| Event | Does |
|---|---|
| `Step(n)`, `First`, `Last`, `Go(step)` | Moves through the line shown |
| `Branch(i)` | Takes the move `view.branches[i]` |
| `Pick(cell)` | Picks a piece, then where it goes; in Go, the point to play; `cells.len() + i` picks shogi's piece in hand `i` (the first player's hand, then the second's) |
| `Answer(Some(i))`, `Answer(None)` | Answers the view's question, or goes back to the view before the pick, nothing picked |
| `Flip` | Turns the board round |

`Game::apply` returns whether the view changed. A move picked that is not in the game is added
as a variation. `Game::position` gives the position shown in its notation (FEN, SFEN, SGF set-up)
and `Game::play` makes a move given in notation (UCI or SAN, USI, ICCS, PDN squares, a Go point): both for engines, which
a host runs itself. `Game::text` writes the game, with what was played, as PGN; `Game::line_text`
writes only the line from the start to the position shown.

## What it plays

Legal moves come from the `rules-*` crates. Every family is played by picking from 0.1.1;
0.1.0 played chess and Go only.

| Family | Shown | Played by picking | `play` takes | Formats |
|---|---|---|---|---|
| Chess | Yes | Yes, with the promotion question | UCI, SAN | PGN, SCID, ChessBase |
| Go | Yes | Yes | A point (`Q16`), `pass` | SGF |
| Shogi | Yes, with the hands | Yes, with drops from the hand and the promotion question | USI (`7g7f`, `8h2b+`, `B*5e`) | KIF, CSA |
| Xiangqi | Yes | Yes | ICCS (`h2e2`, `H2-E2`) | PGN, DhtmlXQ |
| Draughts | Yes | International, English and Brazilian draughts, with the capture-path question; other variants are shown only | PDN squares (`32-28`, `28x19x10`; a capture by its ends only when one path fits) | PDN |

A move played that is not in the game is added as a variation, written as the file writes its
moves: in Japanese for shogi (`▲５五角打`), in ICCS for xiangqi, in PDN squares for draughts.
`Game::text` writes xiangqi and draughts games; shogi and Go are not written back.

## Bytes and limits

Every byte comes through the host's own source (`Read + Seek`), or for a SCID or ChessBase
database through `bragd_gamefiles::Files`, which opens each of its files by its ending. Nothing
here opens a path, reads a clock or goes on the network. Every byte is untrusted: the readers'
limits hold, and no input makes a function here panic.

## Licence

MIT.
