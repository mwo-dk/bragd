# Coxswain sync

[← README](../README.md)

Bragd started from a copy of coxswain's board-game, engine, container, settings, translation and update code ([ADR 0001](adr/0001-copy-game-code-from-coxswain.md)). The game code now moves into shared crates in Bragd, step by step, which coxswain then uses ([ADR 0008](adr/0008-one-game-file-crate-shared-from-bragd.md)). This page records the last coxswain commit we synced from. The weekly *Coxswain sync* workflow opens one issue listing what changed upstream since then, on the paths we copied, and the coxswain issues touching them.

Each item is ported in a PR or closed as not wanted, with a reason. Once every item is handled, the commit below moves forward.

Last synced: `0fe5f29` (coxswain 3.0.0 plus 25 commits, 2026-12-21; [#371](https://github.com/mwo-dk/bragd/issues/371)). The game code in `crates/bragd-gamefiles` is synced to `12025373` (coxswain 2.39.0, 2026-12-06): see *Game files* below.

## Paths we copied

| coxswain | Bragd |
|---|---|
| `crates/coxswain-core/src/chess/{pgn,lex,openings,polyglot,scid,cbh,cbv}.rs`, `openings.tsv` | `crates/bragd-gamefiles/src/chess/` |
| `crates/coxswain-core/src/chess/games.rs` (the pass over a file) | `crates/bragd-gamefiles/src/chess/scan.rs` |
| `crates/coxswain-core/src/chess/games.rs` and `table.rs` (the table's rows, names and queries) | `crates/bragd-gamefiles/src/chess/table.rs` |
| `crates/coxswain-core/src/chess/positions.rs` (the index's formats, merge and tree) | `crates/bragd-gamefiles/src/chess/positions.rs` |
| `crates/coxswain-core/src/chess/games.rs` (opening files), `mod.rs` (file names) | `crates/bragd-library/src/chess/` |
| `crates/coxswain-core/src/{go,shogi,xiangqi,draughts,bridge}.rs` | `crates/bragd-gamefiles/src/` |
| `crates/coxswain-core/src/store.rs` (positions) | `crates/bragd-library/src/library.rs` |
| `crates/coxswain-core/src/chess/play.rs`, `review.rs` | `crates/bragd-engines/src/` |
| `crates/coxswain-core/src/{images,tools,preview_tools}.rs` | `crates/bragd-engines/src/` |
| `crates/coxswain-core/src/{config,state,settings,i18n,update,notices,features,guide,helper}.rs` | `crates/bragd-core/src/`, `crates/bragd-helper/src/` |
| `crates/coxswain-core/locales/` | `crates/bragd-core/locales/` |
| `gui/src/{looks.css,Settings.svelte,Guide.svelte,i18n.svelte.js}` | `gui/src/` |
| `tools/`, `packaging/`, `.github/workflows/`, `docs/screenshots/` | same |

## Game files

The code in `crates/bragd-gamefiles` was compared with coxswain's `master` at `12025373` (coxswain 2.39.0, 2026-12-06) when it became a crate ([#387](https://github.com/mwo-dk/bragd/issues/387), [ADR 0008](adr/0008-one-game-file-crate-shared-from-bragd.md)). From then on it changes only in Bragd; coxswain deletes its copy and uses the crate.

| coxswain change | In Bragd |
|---|---|
| #880: opening books and Go files inside an archive read in memory | Readers that take any source: `polyglot::Book::new` and `go::Collection::open` read a file or bytes in memory alike, and `Book::sane` tells a book by its bytes. |
| #795: `[%evp …]` left out of a comment | Bragd already reads it as the game's evaluation profile (`pgn::take_evp`), which is more than leaving it out. |
| #877: SCID 5 as SCID 5.2 writes it | Ported before, in [#375](https://github.com/mwo-dk/bragd/issues/375). |
| #824 and after: the games table on the disk | Its row, names, query and row display: `chess::table`. Its SQLite names, cache folders, stamps and packed blocks stay with coxswain. |
| PBN (bridge) in the table, and the pass's `keep` only when the moves are not read | `bridge`, `scan::scan` with `Format::Pbn`. |
| #813, #893, #929, #938, #939, #953, #1018, #1065, #1086, #1186: the position index and the opening tree | Its formats, the merge in ranges, the trees and reading back: `chess::positions`, on `rules-chess`. Building in the background, run files and folders (and #1186's sparse file) stay with coxswain. |
| #825, #1016: positions analysed, kept in the cache (`memory.rs`) | Play and review: [#389](https://github.com/mwo-dk/bragd/issues/389). |
| #1211: a build without games | Coxswain's build features; nothing in the crate. |

## Upstream issues carried as Bragd issues

Coxswain 2.36.0: #702, #701, #700, #685, #684, #683, #677, #676, #668, #660, #630, #624, #615, #590.
