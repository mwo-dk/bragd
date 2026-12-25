# Changelog of bragd-analysis

Its own version, apart from Bragd's. Each release is a pull request of its own ([Shared crates](https://github.com/mwo-dk/bragd/blob/master/docs/reference/shared-crates.md#releasing-a-crate)). Changes not yet published are under *Unreleased*.

## Unreleased

## 0.1.0 (2026-12-23)

- The first version: the engine protocols (UCI, USI, UCCI, GTP, Hub, GNU Backgammon) as one `Dialect` enum over lines, engine option lines, `Score`, and a move's `Mark` from the scores around it (`annotation::mark`, `gap`, `missed_mate`). Serde's derives behind the `serde` feature.
