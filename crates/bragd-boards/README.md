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
| Opening tree, position search | `Games::tree`, `Games::reaching` | From a position index the host built with `bragd_gamefiles::chess::positions` and handed over with `set_index`; `None` before |
| Counting the work | `Work` | Plain `u64` counters from `Game::work` and `Games::work`, for speed tests without a clock |

## The view

| Field | What it holds |
|---|---|
| `family`, `on` | The Game family, and whether its pieces stand in cells or on points (Go and xiangqi) |
| `columns`, `rows`, `cells` | The board as drawn, row by row from the top; each cell a piece name and marks |
| `files`, `ranks` | Edge labels as drawn: a to h and 8 to 1; shogi 9 to 1 and 一 to 九; Go A to T without I |
| `hands` | Shogi's pieces in hand, each a piece name and a count |
| `line`, `step` | The line of moves shown (node numbers, `Game::label` names each) and the place in it |
| `branches` | The moves that go on from the position shown, when there is more than one |
| `comment`, `tags`, `result` | The comment at the position shown, the game's tags and result |
| `options` | A question the last pick asked (which piece a pawn promotes to); empty when none |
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
| `Pick(cell)` | Picks a piece, then where it goes; in Go, the point to play |
| `Answer(Some(i))`, `Answer(None)` | Answers the view's question, or goes back to the view before the pick, nothing picked |
| `Flip` | Turns the board round |

`Game::apply` returns whether the view changed. A move picked that is not in the game is added
as a variation. `Game::position` gives the position shown in its notation (FEN, SFEN, SGF set-up)
and `Game::play` makes a move given in notation (UCI or SAN, a Go point): both for engines, which
a host runs itself. `Game::text` writes the game, with what was played, as PGN; `Game::line_text`
writes only the line from the start to the position shown.

## What 0.1.0 plays

| Family | Shown | Played by picking | Formats |
|---|---|---|---|
| Chess | Yes | Yes, with the promotion question | PGN, SCID, ChessBase |
| Go | Yes | Yes | SGF |
| Shogi | Yes, with the hands | Not yet | KIF, CSA |
| Xiangqi | Yes | Not yet | PGN, DhtmlXQ |
| Draughts | Yes | Not yet | PDN |

## Bytes and limits

Every byte comes through the host's own source (`Read + Seek`), or for a SCID or ChessBase
database through `bragd_gamefiles::Files`, which opens each of its files by its ending. Nothing
here opens a path, reads a clock or goes on the network. Every byte is untrusted: the readers'
limits hold, and no input makes a function here panic.

## Licence

MIT.
