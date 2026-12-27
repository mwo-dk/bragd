# Changelog of bragd-boards

Its own version, apart from Bragd's. Each release is a pull request of its own ([Shared crates](https://github.com/mwo-dk/bragd/blob/master/docs/reference/shared-crates.md#releasing-a-crate)). Changes not yet published are under *Unreleased*.

## Unreleased

## 0.3.0 (2026-12-26)

**Breaking**: `Limits` gains a field.

- Needs bragd-gamefiles 0.3.2, so a program listing a backgammon match over 16 MiB gets every game.
- `play::line_pgn`, `play::annotated_pgn` and `Game::text` turn control characters in a tag value into spaces, so a line break no longer ends the tag and forges moves (#721). Needs the bragd-gamefiles release with `chess::pgn::tag_value`.
- **Breaking** (`Limits` gains a field): `Limits` is bragd-gamefiles' `chess::table::Limits`, and `Games` lists through its `table::Pass`: one pass for bragd-boards and Bragd (#731). The new `Limits::plies` caps the half-moves of the games listed, in all (no cap by default). A host that builds `Limits` with every field named adds `plies`, or ends with `..Limits::default()`.
- `Games::keep` writes Bragd's kept-table format (`table::Kept`, version 2) in place of its own. **Behaviour change**: files kept by 0.2.1 or earlier are not a whole table to this version, so a host's first `keep` after the upgrade lists the source once more and writes them again. Files that hold a table of a newer version give an `InvalidData` error and are left as they are.

## 0.2.1 (2026-12-26)

Needs bragd-gamefiles 0.3.1 and rules-go 0.1.1.

- `Games::limit` and `Limits`: what listing a file may cost: 256 MiB of memory for names and the rows held in memory, no cap on games, and a streamed file unpacking to at most 50 times its packed size, which the host tells with `Games::packed`. A call to `Games::more_from` reads no more than the memory still free. The pass stops at a limit, `Games::capped` says so, and a kept table cut short is not finished (#719).

  **Behaviour change**, not breaking: a host that upgrades and changes nothing now gets a list cut short at the default limits: about 4.8 million games without `Games::keep`, or 256 MiB of names. Check `Games::capped`, and raise the limits with `Games::limit` if needed.

## 0.2.0 (2026-12-24)

**Breaking**: needs bragd-gamefiles 0.3, whose `chess::pgn` and `go` it re-exports.

- Added `play`: legal moves and a move played from a FEN (`moves`, `play`, `Played`), a line as a PGN game (`line_pgn`), and a reviewed game as annotated PGN (`annotated_pgn`, `Note`).

## 0.1.2 (2026-12-14)

- A file's games table kept in the host's own files (`Games::keep`), and games read from a source that only streams (`Games::stream`).

## 0.1.1 (2026-12-14)

- Shogi, xiangqi and draughts played by picking a piece and its target, with drops and the promotion and capture-path questions.

## 0.1.0 (2026-12-13)

- The first version: a game's board view, its events, a file's games and opening-tree rows by range, and work counters.
