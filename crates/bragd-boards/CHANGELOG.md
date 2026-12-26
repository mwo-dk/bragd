# Changelog of bragd-boards

Its own version, apart from Bragd's. Each release is a pull request of its own ([Shared crates](https://github.com/mwo-dk/bragd/blob/master/docs/reference/shared-crates.md#releasing-a-crate)). Changes not yet published are under *Unreleased*.

## Unreleased

- `play::line_pgn`, `play::annotated_pgn` and `Game::text` turn control characters in a tag value into spaces, so a line break no longer ends the tag and forges moves (#721). Needs the bragd-gamefiles release with `chess::pgn::tag_value`.

## 0.2.0 (2026-12-24)

**Breaking**: needs bragd-gamefiles 0.3, whose `chess::pgn` and `go` it re-exports.

- Added `play`: legal moves and a move played from a FEN (`moves`, `play`, `Played`), a line as a PGN game (`line_pgn`), and a reviewed game as annotated PGN (`annotated_pgn`, `Note`).

## 0.1.2 (2026-12-14)

- A file's games table kept in the host's own files (`Games::keep`), and games read from a source that only streams (`Games::stream`).

## 0.1.1 (2026-12-14)

- Shogi, xiangqi and draughts played by picking a piece and its target, with drops and the promotion and capture-path questions.

## 0.1.0 (2026-12-13)

- The first version: a game's board view, its events, a file's games and opening-tree rows by range, and work counters.
