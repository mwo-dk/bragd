# bragd-analysis

Board-game analysis without a board, as [Bragd](https://github.com/mwo-dk/bragd) does it: the
protocols engines speak, the options an engine offers, its scores, and the mark of a move from the
evaluations before and after it.

Plain Rust types and functions. There are no trait objects, callbacks or threads, and nothing here
starts a process, reads a clock, opens a file or goes on the network: the host runs the engine,
writes the texts a dialect gives to the engine's input, and hands each line the engine writes back
to the dialect.

| Part | Module | Use |
|---|---|---|
| Talking to an engine | `protocol` | `Protocol::Uci.dialect()` (or `Usi`, `Ucci`, `Gtp`, `Hub`, `Gnubg`); send `hello()`, pass each line to `greeted(line, &mut about)` until `Step::Ready`; then `position(&about, &p)`, `go(&about, limit, lines)`, and pass each line to `read(line)`, which gives `Event::Info` (depth, line number, score, nodes, the line in the engine's notation) and `Event::Best`; `stop()` and `quit()` |
| Its options | `options` | `parse_option` (UCI, USI) and `parse_ucci_option` read an `option` line into an `EngineOption`; `settable()` leaves out the ones a host sets itself; `engine_key("Stockfish 17.1")` is `"Stockfish"` |
| Judging a move | `annotation` | `mark(before, after, mover_first, gap)` gives a `Mark` (`??`, `?`, `?!`, `!`, `!!`) from two `Score`s, by the thresholds of their kind (centipawns, Go's win rate, backgammon's equity); `gap` from the engine's first and second lines; `missed_mate`; `Mark::nag()` for PGN |

A dialect reads scores from the side to move's view (`protocol::Score`); `flipped()` turns one
to the first Side's view (White, Red; Black in shogi and Go), which `annotation::Score` takes, and
`From` converts between the two.

## Features

| Feature | Default | What it adds |
|---|---|---|
| `serde` | off | `Serialize` and `Deserialize` on the types |

## Licence

MIT.
