# One crate of game file readers, kept in Bragd and used by coxswain

Supersedes [ADR 0001](0001-copy-game-code-from-coxswain.md).

Bragd and coxswain stay separate apps, but their game code is no longer copied: a fix made twice drifted, and coxswain's chess code kept moving ahead of Bragd's copy. The game code moves into Bragd in steps, each a crate of its own that coxswain then depends on:

| Step | Issue | What moves |
|---|---|---|
| 1 | [#387](https://github.com/mwo-dk/bragd/issues/387) | `crates/bragd-gamefiles`, in one move: the game file readers of every Family (PGN, SCID, ChessBase, Polyglot, EPD, SGF, KIF, CSA, DhtmlXQ, PDN, PBN, the openings list), the games pass, the games table's rows and queries, and the position index with its opening tree |
| 2 | [#389](https://github.com/mwo-dk/bragd/issues/389) | Play, review and engines ([ADR 0009](0009-play-review-and-analysis-shared-from-bragd.md)) |
| 3 | [#390](https://github.com/mwo-dk/bragd/issues/390) | Every crate coxswain's games module needs is on crates.io, with its own release flow |

The games table, the position index and the opening tree were to be a step of their own (#388). The owner folded them into step 1 on 19 Nov 2026, to be moved at once after coxswain 2.38.0 shipped.

After each step, coxswain switches to the crate in a pull request of its own and deletes its copy. The shared crates live in Bragd, because they are about games. Board logic comes only from the `rules-*` crates, never from cozy-chess.

## Where the line is

The crate reads and indexes. It returns typed data and `std::io::Error`s by kind. It never opens a path, writes a file, goes on the network or reads a clock. Each app keeps what is about its own folders, texts and screens.

| In `bragd-gamefiles` | Stays with each app |
|---|---|
| Every reader, on a `Read + Seek` source; a database of several files through `Files`, which opens each by its ending | Opening files, unpacking `.gz`, `.zst`, `.bz2`, `.zip`, `.7z`, the `.cbv` unpack folder, which file is which format by its name |
| The games pass (`chess::scan`) over any `BufRead`, PBN deals too | The thread that runs it, the progress shown, limits taken from settings |
| The table's row (`chess::table::Rec`, 52 bytes), `Indexer` (rows and names from the pass), `query` and `row` | Where rows and names are kept (coxswain: SQLite and cache folders; Bragd: memory), how names sort (`Names`), the cache's stamps and pruning, packed blocks of an archived PGN |
| The position index: playing games out (`walk`), the postings, blocks and tree formats (`Writer`, `read_block`, `Sums`), the merge in ranges on threads (`merge_to`, through the caller's `Files`), the trees (`TreePart`), reading back (`Index`), the opening tree (`tree`) | Run files, folders, the `done` file, building in the background, keeping an index up to date, when to build again |
| Polyglot books on a source | Which books are installed |
| | The engines' memory of analysed positions, play, review, every word a user reads |

The index's files carry no header. Their form is `chess::positions::FORM` (1), which the app keeps with them. A test keeps the files of a few games (`src/chess/positions/form-1`) and fails when they change while `FORM` does not. The form is the one coxswain wrote before: a xiangqi position is keyed by the BLAKE3 hash of its FEN, and a chess move's code stores castling as the king going to its rook's square.

Senet and the Royal Game of Ur have no common saved-game format, so Bragd defined one ([#544](https://github.com/mwo-dk/bragd/issues/544)): `.senet` and `.ur` files, read and written by the crate's `senet` and `ur` modules (format in [its README](../../crates/bragd-gamefiles/README.md#senet-and-ur-files)). Backgammon matches are read from GNU Backgammon's match text (`.mat`) and SGF by the crate's `backgammon` module ([#553](https://github.com/mwo-dk/bragd/issues/553)), and tafl games from OpenTafl's game records (`.otg`) by its `tafl` module ([#565](https://github.com/mwo-dk/bragd/issues/565)). A PGN game tagged `[Variant "Shatranj"]` is played by `rules-chess`'s shatranj rules ([#543](https://github.com/mwo-dk/bragd/issues/543)).

Coxswain's interactive previews (its PR #1327, `docs/plugins/interactive.md`) draw boards it can step through and play on. What they need from Bragd is in `crates/bragd-boards` ([#593](https://github.com/mwo-dk/bragd/issues/593)): a game's view (cells with piece names and marks, the moves, a question when a pick needs an answer), the events that change it, a file's games and opening-tree rows by range, and work counters for its speed gate. Plain types and functions over `bragd-gamefiles` and the rules crates; the adapter to Coxswain's preview trait is Coxswain's.

## Publishing and versions

Coxswain is published on crates.io and cannot depend on a git repository, so the shared crates are published there too. `bragd-gamefiles` and the `rules-*` crates it uses (`rules-backgammon`, `rules-chess`, `rules-draughts`, `rules-go`, `rules-senet`, `rules-shogi`, `rules-tafl`, `rules-ur`, `rules-xiangqi`) have versions of their own, apart from Bragd's, starting at 0.1.0. `bragd-boards` is published the same way, after `bragd-gamefiles`. Only the owner publishes, rules crates first. Coxswain pins each with `=X.Y.Z`, so a new version reaches it only when it bumps the pin.

Once a step's crate exists, the code it holds changes only there: a fix to game-file reading is made in `bragd-gamefiles`, published, and taken up by coxswain through its pin. Coxswain's own copy is deleted, not kept beside the crate.

## Systems

Coxswain ships on FreeBSD, NetBSD, OpenBSD, illumos and static musl as well as Linux, macOS and Windows, and builds with each BSD's packaged Rust. So the crate and its rules crates:

- are pure Rust with no C (BLAKE3 with its `pure` feature);
- set `rust-version = "1.94"`, OpenBSD 7.9's packaged Rust, and CI tests them with 1.94;
- use only licences in both apps' `deny.toml`, and `cargo deny` refuses yanked versions;
- are tested on every one of those systems by `.github/workflows/gamefiles.yml`, the BSDs and illumos in virtual machines with their own Rust, when a pull request touches them and on every push to master;
- have their readers fuzzed for a minute on each such run (`crates/bragd-gamefiles/fuzz`).
