# Changelog of bragd-gamefiles

Its own version, apart from Bragd's. Each release is a pull request of its own ([Shared crates](https://github.com/mwo-dk/bragd/blob/master/docs/reference/shared-crates.md#releasing-a-crate)). Changes not yet published are under *Unreleased*.

## Unreleased

## 0.3.3 (2026-12-27)

- Not breaking: no API changes. A backgammon SGF game keeps its `CA` charset cut at `backgammon::MAX_WORD` characters and no longer copies it for every property, so a huge `CA` value no longer makes the file read about 15 times slower (#789). A match's own `Error`'s word is cut at `MAX_WORD` too, as a game's is (#790).

## 0.3.2 (2026-12-26)

- Not breaking: one function added. `chess::pgn::tag_value`: a value as a tag pair holds it, with control characters made spaces. ChessBase, SCID, DhtmlXQ, Senet and Ur games written as text use it, so a line break in a name no longer ends the tag and forges moves (#721).
- Not breaking: one function added. `backgammon::read` reads a match from a `BufRead` as it streams by, handing over one game at a time with the match's header, so a match of any length is read to its end; `backgammon::parse` is `read` over a text, keeping its first `MAX_GAMES` games as before. `scan` lists a backgammon match with it: every game, past the file's first `MAX_GAME` bytes and past `MAX_GAMES` games, with `Head::offset` and `Head::len` in the file's bytes and `Head::text` (with `keep`) up to `MAX_GAME` bytes of the game. A `.mat` file is decoded line by line, an SGF match's values by their own `CA`. A `.mat` line is read up to `MAX_LINE` (1 MiB), the rest read past, where `parse` kept a longer line whole. A match keeps at most `backgammon::MAX_TAGS` (64, a new constant) header tags, each value up to `pgn::MAX_TAG` characters. A game's players' names are cut at `pgn::MAX_TAG` characters, and its `Error`'s word at `backgammon::MAX_WORD` (64, a new constant).
- Not breaking: additions only. `chess::table` has the games pass and the kept table that bragd-boards and Bragd share (#731): `Pass` takes the games the scan hands over and stops at `Limits` (games, memory for names and rows held, half-moves in all; and the unpacking ratio its caller heeds), and `Kept` writes the rows and names to two files, which `stored` reads back (`Stored::Whole`, `Newer` or `Unfinished`). The files' format is `table::VERSION` 2, the one Bragd keeps its Foreign databases' tables in.

## 0.3.1 (2026-12-26)

- Not breaking: no API changes. A kept game's `scan::Head::text` is always a prefix of the game: past a line over `MAX_LINE` or one left out for `MAX_GAME`, no later line is added. It is the whole game exactly when `text.len() == len`, so a caller can tell a cut game.
- Go: `go::stars` is `rules_go::board::stars`, which Bragd's own board draws: 9×9 and 13×13 boards have five star points (the corners and the centre), not nine. Needs rules-go 0.1.1.
- Not breaking: no API changes. `table::Rec::len` holds a game's real length (up to `u32::MAX`), no longer one capped at `scan::MAX_GAME`, and a tafl record's `scan::Head::len` goes past `MAX_GAME` when the file does, so a caller can tell a game it can only read cut short. Rows kept from before hold the capped length.
- A backgammon `.mat` line with many tabs is read in one pass instead of in time that grows with the square of its length.

## 0.3.0 (2026-12-24)

**Breaking**, with rules-tafl 0.2.0, whose changes its tafl reader hands on (`tafl::Ply::after` is a `rules_tafl::Position`).

- Tafl: records of berserk games (`^`, `=` and `^=` moves, `ber`), with knights, commanders, mercenaries and guards, on boards of 7 to 19 squares, under OpenTafl's threefold rule (`tfr`, a draw unless the record says otherwise, in place of a ruleset's ban on repeating). `tafl::Ply::captured` has a mercenary taken, who stays on the board.
- Needs rules-backgammon 0.2.
- SCID and ChessBase: how many games a database says it holds and whether its names file was cut short (`stated`, `names_cut`, `missing`, `has_moves`).

## 0.2.2 (2026-12-15)

- A draughts file with an impossible plain move stops there instead of showing a wrong board.

## 0.2.1 (2026-12-14)

- What bragd-boards 0.1.1 needs to play shogi, xiangqi and draughts.

## 0.2.0 (2026-12-11)

- Senet and Royal Game of Ur games in `.senet` and `.ur` files, backgammon matches from `.mat` and SGF, and tafl games from OpenTafl's `.otg` records.

## 0.1.1 (2026-12-10)

- A FEN with a 0 in a run of empty squares is read again.

## 0.1.0 (2026-12-06)

- The first version: the readers of every Family, the games pass and table, and the position index with its opening tree.
