# Play, review and analysis are shared from Bragd as plain types in two crates

Step 2 of [ADR 0008](0008-one-game-file-crate-shared-from-bragd.md) ([#389](https://github.com/mwo-dk/bragd/issues/389)). Coxswain plays on from a position, asks a UCI engine about it, and reviews a whole game, in its own `chess/play.rs` and `chess/review.rs`. Bragd does all of that too, for every Game family, but in crates that also hold Bragd's settings, its Position store and its windows, so nothing of it could be published. This ADR names the crates the shared part lives in and where each one stops.

The owner's rule holds for both: plain Rust types and functions in Bragd, and the program that uses them writes its own adapter. No trait objects, callbacks, wrappers or threads in the shared crates, and nothing added for flexibility nobody uses.

## The crates

| Crate | New or extended | What it holds |
|---|---|---|
| `bragd-boards` | Extended | Play: every legal chess move from a FEN with its SAN, UCI and the position after it (`play::moves`, `play::play`), a line written out as a new PGN game (`play::line_pgn`), and a reviewed game written out as annotated PGN (`play::annotated_pgn`): marks as NAGs, `[%eval]` comments, the engine's line as a variation |
| `bragd-analysis` | New | Analysis and review without a board: the protocols engines speak (UCI, USI, UCCI, GTP, Hub, GNU Backgammon) as state machines over lines, an engine's option lines, the score types, and the judging of a move from the evaluations before and after it (`annotation::mark`, `gap`, `missed_mate`, `Mark`, `Motif`) |
| `bragd-gamefiles`, `rules-*` | Unchanged | Readers and rules, as ADR 0008 says |

`bragd-analysis` is a new crate because a boundary demands one. The protocols and the judging have no board in them and no Game family's rules, so they do not belong in `bragd-boards`. They lived in `bragd-engines` and `bragd-positions`, which also hold Bragd's settings, its container images, the network and SQLite; crates.io refuses a crate whose dependencies, optional ones too, are not published. So they move out, and those two crates use `bragd-analysis` instead of their own copy. Nothing is kept twice.

## Where the line is

| In the shared crates | Stays with each program |
|---|---|
| The lines to send an engine and what its lines mean (`Dialect::hello`, `greeted`, `position`, `go`, `read`, `stop`, `quit`): plain `String`s in, `Event`s out | Starting the engine's process, native or in a container; reading its output on a thread; deadlines (`Limit::cap` only says how long) and the user's stop |
| An engine's offered options (`options::parse_option`), its name without its version (`options::engine_key`), which options a host sets itself (`EngineOption::settable`) | Where the user's values are kept, and checking them against this machine's memory and processors |
| A move's mark from two `Score`s, by the thresholds of its kind (centipawns, win rate, equity) | Which engine reviews, which positions it is asked about, a cache of what it found, the review's thread |
| Legal moves, a move played, a line and a review as PGN text | Saving that text to a file and naming it |
| `Score::shown` (`+0.35`, `#−2`) | Every other word a user reads |

The dialect is one `enum Dialect` with a variant per protocol, not a trait object, so a call is a `match` and costs nothing more. Serde's derives are behind an optional `serde` feature, off by default: Bragd turns it on for its windows, a program that does not need it builds without serde.

A Coxswain review keeps its own run: for each position of the main line it asks its engine through `Dialect`, turns the line into a `Score`, and marks each move with `annotation::mark`. Its file of the review comes from `play::annotated_pgn`.

cozy-chess already left Coxswain in its #1350, for `rules-chess`. Go, shogi, xiangqi and draughts are played and stepped through `bragd_boards::Game`, chess too; `play` adds the FEN-only calls Coxswain uses for an engine's line.

## Publishing

As ADR 0008: own versions, from 0.1.0 for `bragd-analysis`, published by the owner only, rules crates first, and pinned by Coxswain with `=X.Y.Z`. `bragd-analysis` has no Bragd dependency, so it can be published before `bragd-boards`. The order and the release flow are in [Shared crates](../reference/shared-crates.md).

They promise the same systems as ADR 0008 (pure Rust, `rust-version = "1.94"`, tested on the BSDs and illumos in virtual machines by `.github/workflows/gamefiles.yml`), and each builds with its default features off.
