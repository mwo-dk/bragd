# Credits

[← README](../README.md)

| What | Author | Licence | Where |
|---|---|---|---|
| Chess pieces | Colin M.L. Burnett (Cburnett) | BSD-3-Clause; the full notice is in `assets/pieces/basic/LICENSE` and inside each sprite that holds them (chess, capablanca, seirawan) | `assets/pieces/basic/`, `assets/pieces/upstream/`, `gui/src/lib/sprites/` |
| Fairy pieces: ferz, alfil, gaja, archbishop, chancellor, hawk | Bragd's author, composed from Cburnett parts where noted | BSD-3-Clause (Cburnett parts), MIT (own) | `assets/pieces/` |
| Draughts, tafl, Go, backgammon, Ur and senet pieces; Ur's pyramid dice; xiangqi discs, janggi octagons, shogi tiles | Bragd's author | MIT | `assets/pieces/`, `gui/src/lib/sprites/` |
| Shogi, xiangqi and janggi glyph outlines | Adobe, for Google (Noto Sans CJK: JP Regular for shogi, TC Bold for xiangqi, KR Bold for janggi) | SIL OFL 1.1; licence in `assets/pieces/OFL-NotoSansCJK.txt`; outlines only, the fonts are not shipped | `assets/pieces/`, `gui/src/lib/sprites/` |
| Runic font, and the lettering of the wordmark, splash and icons | The Noto Project Authors (Noto Sans Runic 2.002) | SIL OFL 1.1; the font is bundled with `OFL.txt` | `assets/fonts/`, `assets/brand/` |
| Brand art: icon, splash | Bragd's author | MIT | `assets/brand/` |
| Opening names | lichess.org `chess-openings` | CC0 | `crates/bragd-library/` |
| Chat filter word lists | Shutterstock and contributors, *List of Dirty, Naughty, Obscene, and Otherwise Bad Words* (github.com/LDNOOBW, commit 5faf2ba), with words of Bragd's own | CC BY 4.0 (creativecommons.org/licenses/by/4.0). Changed: cut to single words, with everyday words and words ordinary in another language taken out | `crates/bragd-online/src/words/` |
| Chat filter word lists for Armenian, Basque, Catalan, Estonian, Georgian, Greek, Hebrew, Latvian, Lithuanian and Ukrainian | NLLB Team, Meta AI, *Toxicity-200* (github.com/facebookresearch/flores, `toxicity/`; *No Language Left Behind: Scaling Human-Centered Machine Translation*, 2022) | CC BY-SA 4.0 (creativecommons.org/licenses/by-sa/4.0); the ten cut lists are under CC BY-SA 4.0 too. Changed: cut to single words, with mild insults, clinical words, words with an everyday meaning, and words ordinary in another of Bragd's languages taken out. Not yet read by a speaker | `crates/bragd-online/src/words/{ca,el,et,eu,he,hy,ka,lt,lv,uk}.txt` |
| Pikafish's evaluation network (`pikafish.nnue`), not shipped | The Pikafish developers | Pikafish NNUE-License: legal use only, no commercial use without permission. Bragd does not bundle it: with your consent it is downloaded from Pikafish's own release; the licence shown is in `crates/bragd-engines/licences/pikafish-nnue.md` | `<data>/bragd/networks/pikafish/` |
| Leela Chess Zero's network 791556 (`791556.pb.gz`), not shipped | The Leela Chess Zero project | The file states no licence of its own; the project ships it inside its GPL-3.0 releases and publishes its training data under the ODbL. Bragd does not bundle it: with your consent it is downloaded from storage.lczero.org and checked by SHA-256; the note shown is in `crates/bragd-engines/licences/lc0-network.md` | `<data>/bragd/networks/lc0/` |
