# Changelog of rules-chess

Its own version, apart from Bragd's. Each release is a pull request of its own ([Shared crates](https://github.com/mwo-dk/bragd/blob/master/docs/reference/shared-crates.md#releasing-a-crate)). Changes not yet published are under *Unreleased*.

## Unreleased

## 0.1.2 (2026-12-26)

- A FEN whose move counters are as big as they can be no longer overflows on the next move: the counters stay at their largest.

## 0.1.1 (2026-12-10)

- A FEN with a 0 in a run of empty squares is read again.

## 0.1.0 (2026-12-06)

- The first version.
