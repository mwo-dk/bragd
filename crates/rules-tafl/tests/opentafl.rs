//! The rules OpenTafl plays beyond Bragd's own rulesets, each in a position where it changes what
//! happens: knights, commanders, mercenaries and guards, jumps and berserk turns, the threefold
//! rule, and boards up to 19×19.
//!
//! The positions are OpenTafl's own tests, named in each (github.com/jslater89/OpenTafl,
//! `src/com/manywords/softworks/tafl/test/rules/`), with their coordinates (x, y) read as file x
//! and rank y + 1, as OpenTafl's `Coord` reads them. The rules are its rules strings, in OpenTafl
//! Notation (`opentafl-notation-spec.txt`).

use rules_tafl::rules::OTN_DEFAULTS;
use rules_tafl::{
    AttackerWin, DefenderWin, DrawReason, FETLAR, Game, Move, Outcome, Position, Role, Rules, Ruleset, Side, Square,
    BRANDUBH,
};

fn sq(s: &str) -> Square {
    Square::parse(s).unwrap()
}

/// A rules string's rules on `base`'s board, over OpenTafl's defaults, as a game record reads them.
fn otn(base: Ruleset, entries: &str) -> Rules {
    let mut rules = Rules::from(base);
    for (k, v) in OTN_DEFAULTS {
        assert!(rules.set_otn(k, v), "{k}:{v}");
    }
    for entry in entries.split_whitespace() {
        let (k, v) = entry.split_once(':').unwrap();
        assert!(rules.set_otn(k, v), "{entry}");
    }
    rules
}

/// OpenTafl's Berserk, "dim:11 surf:n atkf:n kj:r ber:c" (OpenTafl Notation §3), with its
/// threefold rule `THIRD_REPETITION_LOSES` (`Berserk.java`), which is `tfr:l`.
fn berserk() -> Rules {
    otn(FETLAR, "surf:n kj:r ber:c tfr:l")
}

fn play(game: &mut Game, from: &str, to: &str) {
    game.play(Move::new(sq(from), sq(to))).unwrap_or_else(|e| panic!("{from}-{to}: {e}\n{:?}", game.position()));
}

fn role(game: &Game, square: &str) -> Option<(Side, Role)> {
    game.position().piece_at(sq(square)).map(|p| (p.side, p.role))
}

/// JumpCaptureBerserkerTest, on its board (`JumpCaptureTestAttackers`, `…Defenders`).
#[test]
fn jumps_captures_by_jumping_and_a_berserk_turn() {
    let board = Position::from_picture(
        &[
            "..X........",
            "O.O.......O",
            ".....X....c",
            "O..........",
            "c....X.....",
            ".....Kc....",
            "....N......",
            "....X......",
            "...........",
            "....c......",
            "...........",
        ],
        Side::Defenders,
    );
    let mut game = Game::from_rules(berserk(), board);
    // The knight jumps e4 and takes him (`nj:c`), and has nothing more to take: the turn passes.
    play(&mut game, "e5", "e3");
    assert_eq!((role(&game, "e3"), role(&game, "e4")), (Some((Side::Defenders, Role::Knight)), None));
    assert_eq!(game.position().to_move(), Side::Attackers);
    // The commander jumps the defender on a8 without taking him (`cj:j`) and takes a10 against the
    // corner; it has a capture left, so it moves again.
    play(&mut game, "a7", "a9");
    assert_eq!((role(&game, "a8"), role(&game, "a10")), (Some((Side::Defenders, Role::Soldier)), None));
    assert_eq!((game.position().to_move(), game.position().berserker()), (Side::Attackers, Some(sq("a9"))));
    // Only its captures: c9, which takes c10. Jumping back over a8 takes nothing.
    assert_eq!(game.legal_moves(), [Move::new(sq("a9"), sq("c9"))]);
    play(&mut game, "a9", "c9");
    assert_eq!((role(&game, "c10"), game.position().to_move()), (None, Side::Defenders));
    // The king jumps out of the throne (`kj:r`) and takes f7 against the empty throne; he may not
    // jump f9, between two plain squares.
    assert!(game.legal_moves().contains(&Move::new(sq("f6"), sq("f8"))));
    play(&mut game, "f6", "f8");
    assert_eq!(role(&game, "f7"), None);
    assert!(!Rules::destinations(game.full_rules(), game.position(), sq("f8")).contains(sq("f10")));
    // Without berserk the commander's turn ends at a9.
    let mut plain = Game::from_rules(otn(FETLAR, "surf:n kj:r"), board);
    play(&mut plain, "e5", "e3");
    play(&mut plain, "a7", "a9");
    assert_eq!(plain.position().to_move(), Side::Defenders);
}

/// CommanderCaptureVictoryTest: two commanders take the king off the throne, not on it. "When the
/// king is not on or next to the throne, two Viking commanders can sandwich and capture the king"
/// (Berserk Hnefatafl, rule 5b, aagenielsen.dk/berserk_rules.php); a soldier and a commander
/// cannot.
#[test]
fn two_commanders_take_the_king_away_from_the_throne() {
    let board = |west: char| {
        let row = format!("..{west}..Kc....");
        Position::from_picture(
            &["...........", "...........", "...........", "...........", ".....c.....", &row, "....N......", ".....c.....", "...........", "...........", "..........."],
            Side::Defenders,
        )
    };
    let mut game = Game::from_rules(berserk(), board('c'));
    play(&mut game, "e5", "a5");
    play(&mut game, "f4", "f5");
    assert_eq!((role(&game, "f6").map(|r| r.1), game.outcome()), (Some(Role::King), None), "not on the throne");
    play(&mut game, "f6", "d6");
    play(&mut game, "g6", "e6");
    assert_eq!(game.outcome(), Some(Outcome::Attackers(AttackerWin::KingCaptured)));

    let mut soldier = Game::from_rules(berserk(), board('X'));
    for (from, to) in [("e5", "a5"), ("f4", "f5"), ("f6", "d6"), ("g6", "e6")] {
        play(&mut soldier, from, to);
    }
    assert_eq!(soldier.outcome(), None);
}

/// GuardTest: "dim:7 name:Guard_Test atkf:y sw:s linc:y starti:/3tT2/1tG3t/3tt2/t1tKG1t/3tt2/1TTG3/1tt4/".
/// A guard is not taken between two attackers, takes nobody, is not taken by a Linnaean capture,
/// and closes no shieldwall.
#[test]
fn a_guard_neither_captures_nor_is_captured() {
    let start = Position::from_picture(&["...XO..", ".XG...X", "...XX..", "X.XKG.X", "...XX..", ".OOG...", ".XX...."], Side::Attackers);
    let mut game = Game::from_rules(otn(BRANDUBH, "sw:s linc:y"), start);
    play(&mut game, "g6", "d6");
    assert_eq!(role(&game, "c6"), Some((Side::Defenders, Role::Guard)));
    play(&mut game, "c6", "c7");
    assert_eq!(role(&game, "d7"), Some((Side::Attackers, Role::Soldier)));
    play(&mut game, "g4", "f4");
    assert_eq!((role(&game, "d4"), role(&game, "e4")), (Some((Side::Defenders, Role::King)), Some((Side::Defenders, Role::Guard))));
    play(&mut game, "d2", "d1");
    assert_eq!((role(&game, "b1"), role(&game, "c1")), (Some((Side::Attackers, Role::Soldier)), Some((Side::Attackers, Role::Soldier))));
    // A soldier in the guard's place closes the shieldwall.
    let soldier = Position::from_picture(&["...XO..", ".XG...X", "...XX..", "X.XKG.X", "...XX..", ".OOO...", ".XX...."], Side::Defenders);
    let mut game = Game::from_rules(otn(BRANDUBH, "sw:s linc:y"), soldier);
    play(&mut game, "d2", "d1");
    assert_eq!((role(&game, "b1"), role(&game, "c1")), (None, None));
}

/// MercenarySideSwitchTest: a mercenary taken changes sides where he stands.
#[test]
fn a_mercenary_taken_changes_sides() {
    let rules = otn(BRANDUBH, "surf:n ks:w nj:n cj:n mj:r cenh: cenhe:");
    let start = |c6: char| Position::from_picture(&["...X...", &format!("..{c6}m..."), "...O...", "XXOKOXX", "...O...", "...m...", "...X..."], Side::Defenders);
    let mut game = Game::from_rules(rules, start('O'));
    play(&mut game, "e4", "e6");
    assert_eq!(role(&game, "d6"), Some((Side::Defenders, Role::Mercenary)));
    let mut game = Game::from_rules(rules, start('M').pass_to(Side::Attackers));
    play(&mut game, "b4", "b6");
    assert_eq!(role(&game, "c6"), Some((Side::Attackers, Role::Mercenary)));
}

/// ThreefoldDrawTest and ThreefoldVictoryTest: f4-e4, f2-e2 and back, twice, bring the start back a
/// third time on the eighth move, the attackers having made it.
#[test]
fn the_threefold_rule() {
    let shuffle = |rules: Rules, start: Position| {
        let mut game = Game::from_rules(rules, start);
        for (n, (from, to)) in [("f4", "e4"), ("f2", "e2"), ("e4", "f4"), ("e2", "f2")].repeat(2).into_iter().enumerate() {
            assert_eq!(game.outcome(), None, "after {n} moves");
            play(&mut game, from, to);
        }
        game.outcome()
    };
    let fetlar = Position::standard().pass_to(Side::Defenders);
    assert_eq!(shuffle(otn(FETLAR, ""), fetlar), Some(Outcome::Draw(DrawReason::Repetition)));
    assert_eq!(shuffle(otn(FETLAR, "tfr:i"), fetlar), None);
    // OpenTafl's Berserk: "the player forcing the repetition loses" with `tfr:l` as it reads it,
    // so the attackers, who made the last move, win; with `tfr:w` the defenders do.
    let start = Position::from_picture(
        &[
            "...XXXXX...",
            ".....c.....",
            "...........",
            "X....O....X",
            "X...OOO...X",
            "Xc.OOKOO.cX",
            "X...NOO...X",
            "X....O....X",
            "...........",
            ".....c.....",
            "...XXXXX...",
        ],
        Side::Defenders,
    );
    assert_eq!(shuffle(berserk(), start), Some(Outcome::Attackers(AttackerWin::Repetition)));
    assert_eq!(shuffle(otn(FETLAR, "surf:n kj:r ber:c tfr:w"), start), Some(Outcome::Defenders(DefenderWin::Repetition)));
}

/// A board of nineteen: OpenTafl's Alea Evangelii (`unbuilt/external-rules.conf`), whose corners
/// are two squares by two (`cor:a1,a2,b1,b2,…`). The king escapes on r18, which is no corner of a
/// board of seventeen.
#[test]
fn alea_evangelii_on_nineteen_squares() {
    let rows = [
        "..X..X.......X..X..",
        "...................",
        "X....X.......X....X",
        ".......X.X.X.......",
        "......X.O.O.X......",
        "X.X..X.......X..X.X",
        "....X....O....X....",
        "...X....O.O....X...",
        "....O..O.O.O..O....",
        "...X..O.OKO.O..X...",
        "....O..O.O.O..O....",
        "...X....O.O....X...",
        "....X....O....X....",
        "X.X..X.......X..X.X",
        "......X.O.O.X......",
        ".......X.X.X.......",
        "X....X.......X....X",
        "...................",
        "..X..X.......X..X..",
    ];
    let start = Position::from_picture(&rows, Side::Attackers);
    assert_eq!((start.size(), start.side(Side::Attackers).count(), start.side(Side::Defenders).count()), (19, 48, 25));
    assert_eq!(start.king_square(), Some(sq("j10")));
    let base = Ruleset { size: 19, ..FETLAR };
    let alea = otn(base, "esc:c cor:a1,a2,b1,b2,a18,b18,a19,b19,r1,r2,s1,s2,r18,r19,s18,s19, cens: cenp:tcnkTCNK cenh: cenhe:tcnkTCNK tfr:w");
    let moves = Game::from_rules(alea, start).legal_moves();
    // a17 runs down to a15, stopped by a14; nothing leaves the board.
    let from_a17: Vec<Square> = moves.iter().filter(|m| m.from == sq("a17")).map(|m| m.to).collect();
    assert!(from_a17.contains(&sq("a15")) && !from_a17.contains(&sq("a14")), "{from_a17:?}");
    assert!(moves.iter().all(|m| m.to.is_on(19)));
    // A king alone on r12 runs to r18.
    let mut lone = vec![".".repeat(19); 19];
    lone[7].replace_range(17..18, "K");
    lone[18].replace_range(10..11, "X");
    let lone: Vec<&str> = lone.iter().map(String::as_str).collect();
    let mut game = Game::from_rules(alea, Position::from_picture(&lone, Side::Defenders));
    play(&mut game, "r12", "r18");
    assert_eq!(game.outcome(), Some(Outcome::Defenders(DefenderWin::Escape)));
}
