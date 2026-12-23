[← README](../../README.md) · [Docs index](../README.md) · [Reference](README.md)

# Shared crates

Some of Bragd's crates are published on [crates.io](https://crates.io) for other programs. Coxswain's games module is built from them, so a Coxswain built without games carries none of them ([ADR 0008](../adr/0008-one-game-file-crate-shared-from-bragd.md), [ADR 0009](../adr/0009-play-review-and-analysis-shared-from-bragd.md)). Each has its own version, apart from Bragd's, and its own `CHANGELOG.md`. None needs a window, Tauri or Svelte, and each builds with its default features off.

## The crates

| Crate | What it holds | What Coxswain uses it for |
|---|---|---|
| [`bragd-gamefiles`](https://crates.io/crates/bragd-gamefiles) | The readers of every Game family's files, the games pass and table, the position index and its opening tree, Polyglot books, the openings list | Reading PGN, SCID, ChessBase, EPD, SGF, KIF, CSA, DhtmlXQ, PDN and PBN in its previews and search; its games table and position index |
| [`bragd-boards`](https://crates.io/crates/bragd-boards) | A game's board view and the events that change it, a file's games and opening-tree rows by range, work counters; `play`: legal moves from a FEN, a line and a reviewed game as PGN | Its interactive games preview in both apps: the board, stepping, picking and playing, the games list and the opening tree; an engine's line as SAN; saving a line played and an analysed game |
| [`bragd-analysis`](https://crates.io/crates/bragd-analysis) | The protocols engines speak (UCI, USI, UCCI, GTP, Hub, GNU Backgammon) as state machines over lines, engine option lines, scores, a move's mark from the scores around it | Talking to its Stockfish, native or in its container, for the live analysis and the game review; reading the engine's options; marking the reviewed moves |
| [`rules-chess`](https://crates.io/crates/rules-chess) | Chess and its Variants: positions, legal moves, SAN, FEN | Positions and moves for playing on and for the engine |
| [`rules-draughts`](https://crates.io/crates/rules-draughts), [`rules-go`](https://crates.io/crates/rules-go), [`rules-shogi`](https://crates.io/crates/rules-shogi), [`rules-xiangqi`](https://crates.io/crates/rules-xiangqi) | Each Family's rules | Through `bragd-boards` and `bragd-gamefiles`: playing and stepping through those Families' games |
| [`rules-backgammon`](https://crates.io/crates/rules-backgammon), [`rules-senet`](https://crates.io/crates/rules-senet), [`rules-tafl`](https://crates.io/crates/rules-tafl), [`rules-ur`](https://crates.io/crates/rules-ur) | Each Family's rules | Through `bragd-gamefiles`, which reads their files |

`bragd-analysis` has a `serde` feature, off by default, which puts `Serialize` and `Deserialize` on its types. The other crates have no features.

## What every shared crate promises

- Pure Rust, no C, and `rust-version = "1.94"`, the Rust OpenBSD 7.9 packages.
- No trait objects, callbacks or threads, and nothing that opens a path, starts a process, reads a clock or goes on the network. The program that uses a crate writes its own adapter.
- Additions only between versions: no public item is renamed or removed, and no field is added to a struct whose fields are all public.
- Tested on Linux, macOS, Windows, static musl, Rust 1.94, and FreeBSD, NetBSD, OpenBSD and illumos in virtual machines with their own packaged Rust, by `.github/workflows/gamefiles.yml`. The same workflow builds each crate on its own with its default features off and with all of them, and checks them for the FreeBSD, NetBSD and illumos targets from Linux. It runs on every pull request that touches one of them and on every push to `master`.

## Releasing a crate

A crate is released from a pull request of its own, not with a Bragd release. A Coxswain fix that needs a change in a shared crate lands in Bragd first.

1. The change lands in an ordinary pull request, with a line under *Unreleased* in the crate's `CHANGELOG.md`.
2. A release pull request on a branch `crates/<crate>-X.Y.Z` raises `version` in the crate's `Cargo.toml`, turns *Unreleased* into `X.Y.Z (date)`, and raises the `version` requirement in each shared crate that needs the new one. Before 1.0 of a crate, additions raise the last number (0.1.2 to 0.1.3); a change that breaks a caller raises the middle one.
3. Its CI runs the whole of `gamefiles.yml`, the BSD and illumos machines included. It merges when green.
4. The owner publishes from `master`, each crate before the ones that use it: `cargo publish -p <crate>`. Rules crates and `bragd-analysis` first (they use no other Bragd crate), then `bragd-gamefiles`, then `bragd-boards`.
5. Coxswain pins each crate with `=X.Y.Z`, so it takes a new version in a pull request of its own that raises the pin.

## Questions

#### Why does Bragd keep code Coxswain uses?

The code is about games, and Bragd is the games app. Coxswain had its own copies once, and the two drifted: a fix made in one was missing in the other. One copy, published, is fixed once.

#### Why are bragd-engines and bragd-positions not published?

They hold Bragd's settings, its Position store in SQLite, its container images and its downloads. crates.io refuses a crate whose dependencies are not published, so what other programs need from them moved into `bragd-analysis`, and they use it from there.

#### Why does a new crate version not reach Coxswain at once?

Coxswain pins an exact version. A new one reaches it only when its own pull request raises the pin and its tests pass with it.

---
[← Previous: Drop-in tournament](drop-in.md) · [Next: Rules →](../rules/README.md)
