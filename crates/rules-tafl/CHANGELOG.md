# Changelog of rules-tafl

Its own version, apart from Bragd's. Each release is a pull request of its own ([Shared crates](https://github.com/mwo-dk/bragd/blob/master/docs/reference/shared-crates.md#releasing-a-crate)). Changes not yet published are under *Unreleased*.

## Unreleased

## 0.2.0 (2026-12-24)

It breaks callers once, so that later rules are additions again.

- **Breaking.** Boards of every odd size from 7 to 19 squares (`board::SIZES`), so Alea Evangelii's 19×19 too. `board::STRIDE` and `MAX_SIZE` are 19, `Square` holds a `u16` index (`Square::at`, `new`, `index`), files run a–s, and `Bitboard` is six words with a private field; `Bitboard::minus` is new. A stored square index from 0.1 means another square now: store squares by name (`a1`).
- **Breaking.** `Role`, `Outcome`, `AttackerWin`, `DefenderWin`, `DrawReason`, `MoveError`, `Escape`, `KingCapture` and `Shieldwall` are `#[non_exhaustive]`.
- Knights, commanders, mercenaries and guards (`Role::Knight`, `Commander`, `Mercenary`, `Guard`), in pictures as OpenTafl's letters (`Piece::picture`, `Piece::from_picture`) and by role (`Position::role`). A commander or knight takes the king away from the throne with another, or a corner, on his far side; a mercenary taken changes sides (`Position::capture`); a guard neither takes nor is taken but by a capturing jump.
- Jumps (`Rules::jumps`, `Jump`, `Jumps`) and berserk turns (`Rules::berserk`, `Berserk`, `Position::berserker`, `Position::with_berserker`). `Rules::play` plays a move, its captures and a berserk turn; `Rules::move_captures` gives what it takes, a jumped piece too.
- OpenTafl's threefold rule (`Rules::threefold`, `Threefold`), with `DrawReason::Repetition`, `AttackerWin::Repetition` and `DefenderWin::Repetition`.
- `Rules::set_otn` and `otn_words` read and write `kj`, `nj`, `cj`, `mj`, `gj`, `ber` and `tfr`; `tfr` replaces the ruleset's ban on repeating. `OTN_DEFAULTS` holds `tfr:d`. A piece list that names a side's knights, commanders, mercenaries or guards and not its soldiers, and speed limits that differ between a side's pieces, are not played.
- `Rules`, `Pieces` and `Fortress`: the rules a `Ruleset` cannot say, OpenTafl Notation's rules entries (`Rules::set_otn`, `Rules::otn_words`, `OTN_DEFAULTS`), corners, thrones, fortresses, speed limits and Linnaean capture.

## 0.1.0 (2026-12-11)

- The first version.
