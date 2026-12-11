# Fuzzing the game file readers

`cargo +nightly fuzz run readers` feeds random bytes to every reader of `bragd-gamefiles`: PGN
and its games pass, the games table, Polyglot books, SCID and ChessBase databases, `.cbv`
archives, SGF, KIF and CSA, xiangqi PGN and DhtmlXQ, PDN, PBN, Senet and Ur (each game written and read back), backgammon `.mat` and SGF, OpenTafl tafl records, and the position index read
back. The first byte picks the reader. None may panic, hang or grow without bound. CI runs it
for a short while on every pull request that touches the crate (`.github/workflows/gamefiles.yml`).
Corpora and crashes stay out of the repository; a crash found becomes a test of the reader it is
about.
