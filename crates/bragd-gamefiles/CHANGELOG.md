# Changelog of bragd-gamefiles

Its own version, apart from Bragd's. Each release is a pull request of its own ([Shared crates](https://github.com/mwo-dk/bragd/blob/master/docs/reference/shared-crates.md#releasing-a-crate)). Changes not yet published are under *Unreleased*.

## Unreleased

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
