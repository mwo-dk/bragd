# Changelog of rules-shogi

Its own version, apart from Bragd's. Each release is a pull request of its own ([Shared crates](https://github.com/mwo-dk/bragd/blob/master/docs/reference/shared-crates.md#releasing-a-crate)). Changes not yet published are under *Unreleased*.

## Unreleased

## 0.1.1 (2026-12-26)

- An SFEN with a hand count over 18 of a piece, or a rank that runs past nine files, is refused instead of overflowing its counter.
- An SFEN whose move number is as big as it can be no longer overflows on the next move: it stays at its largest.

## 0.1.0 (2026-12-06)

- The first version.
