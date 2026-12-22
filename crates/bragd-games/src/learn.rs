//! Learn to play: each Family's tutorial, in short steps. A step sets a position and names a
//! goal; [`attempt`] checks a try with the Family's own rules and says whether it reached the
//! goal, was legal but not the goal, or was not legal at all.
//!
//! A step starts from `diagram`, in the Family's own notation (empty: the Variant's start), and
//! then plays `line`: the throw of the dice a race Game's step is about, or the moves that put
//! pieces in hand where the notation drops them.
//!
//! Its texts are in the locales: `learn.<key>.goal` names what to do, `learn.<key>.why` gives
//! the rule the step teaches, shown when a try breaks it.

use crate::{GameError, LegalMove, State};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    /// A Variant key from the catalogue.
    pub variant: &'static str,
    /// Stable and unique: `<variant>.<slug>`.
    pub key: &'static str,
    pub diagram: &'static str,
    pub line: &'static [&'static str],
    pub goal: Goal,
}

/// What a step asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind", content = "moves")]
pub enum Goal {
    /// One of these entries, in the Family's wire form (for backgammon, the whole turn).
    Moves(&'static [&'static str]),
    /// Any move that wins the Game on the spot.
    Wins,
}

impl Step {
    /// The initial position and entries to hand to [`crate::replay`].
    pub fn start(&self) -> (Option<&'static str>, &'static [&'static str]) {
        (Some(self.diagram).filter(|d| !d.is_empty()), self.line)
    }

    /// The board the step starts from, with its legal moves.
    pub fn state(&self) -> Result<State, GameError> {
        let (initial, line) = self.start();
        crate::replay(self.variant, initial, line)
    }
}

/// A try: a piece moved from `from` (or dropped from hand as `drop`) to `to`, or an entry
/// pressed as a button (`wire`). Backgammon's checkers played so far this turn are in `part`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Try {
    pub from: Option<String>,
    pub to: Option<String>,
    pub drop: Option<String>,
    pub wire: Option<String>,
    pub part: Vec<String>,
}

/// How a try went.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Verdict {
    /// The goal is reached; the board after the move.
    Right { state: Box<State> },
    /// A legal move, but not the goal.
    Miss,
    /// The rules do not allow it.
    Illegal,
    /// Several legal moves fit the try (a promotion, a capture path): pick one by its wire.
    Choose { moves: Vec<LegalMove> },
    /// `to` holds a piece of the side to move: it is the new selection, not a try.
    Reselect,
    /// Backgammon: one checker of the turn is played; the board with it moved.
    Part { part: Vec<String>, state: Box<State> },
}

/// Checks `t` against `step`'s position and goal.
pub fn attempt(step: &Step, t: &Try) -> Result<Verdict, GameError> {
    let (initial, line) = step.start();
    if !t.part.is_empty() || crate::variant(step.variant)?.family() == crate::Family::Backgammon {
        return checker(step, t);
    }
    let state = step.state()?;
    let found: Vec<&LegalMove> = match &t.wire {
        Some(w) => state.moves.iter().filter(|m| &m.wire == w).collect(),
        None => state.moves.iter().filter(|m| fits(m, t)).collect(),
    };
    match found.as_slice() {
        [] if t.from.is_some() && t.to.as_ref().is_some_and(|to| state.moves.iter().any(|m| m.from.as_ref() == Some(to))) => Ok(Verdict::Reselect),
        [] => Ok(Verdict::Illegal),
        [m] => judge(step, initial, line, &m.wire),
        many => Ok(Verdict::Choose { moves: many.iter().map(|m| (*m).clone()).collect() }),
    }
}

/// Whether the legal move `m` is the one the board try `t` describes.
fn fits(m: &LegalMove, t: &Try) -> bool {
    if m.to != t.to {
        return false;
    }
    match (&t.from, &t.drop) {
        (None, None) => m.from.is_none() && m.drop.is_none(),
        (None, Some(d)) => m.from.is_none() && m.drop.as_ref() == Some(d),
        (Some(f), Some(d)) => m.from.as_ref() == Some(f) && m.drop.as_ref() == Some(d),
        (Some(f), None) => m.from.as_ref() == Some(f),
    }
}

fn judge(step: &Step, initial: Option<&str>, line: &[&str], wire: &str) -> Result<Verdict, GameError> {
    let after = crate::apply(step.variant, initial, line, wire)?;
    let right = match step.goal {
        Goal::Moves(ws) => ws.contains(&wire),
        Goal::Wins => {
            let mover = step.state()?.to_move.map(|s| s.index);
            after.outcome.as_ref().is_some_and(|o| o.winner.map(|w| w.index) == mover && mover.is_some())
        }
    };
    Ok(if right { Verdict::Right { state: Box::new(after) } } else { Verdict::Miss })
}

/// Backgammon moves one checker at a time; the turn is judged once the dice are used.
fn checker(step: &Step, t: &Try) -> Result<Verdict, GameError> {
    let (initial, line) = step.start();
    let held: Vec<&str> = t.part.iter().map(String::as_str).collect();
    // `step` judges a turn under way; before its first checker the plain board has the steps.
    let now = if held.is_empty() { step.state()? } else { crate::step(step.variant, initial, line, &held)?.state };
    // A whole turn named by its entry, as a puzzle's answer is.
    if let Some(w) = t.wire.as_ref().filter(|w| held.is_empty() && now.moves.iter().any(|m| &m.wire == *w)) {
        return judge(step, initial, line, w);
    }
    let found: Vec<&LegalMove> = match &t.wire {
        Some(w) => now.steps.iter().filter(|m| &m.wire == w).collect(),
        None => now.steps.iter().filter(|m| fits(m, t)).collect(),
    };
    let Some(m) = found.first() else {
        let reselect = t.from.is_some() && t.to.as_ref().is_some_and(|to| now.steps.iter().any(|m| m.from.as_ref() == Some(to)));
        return Ok(if reselect { Verdict::Reselect } else { Verdict::Illegal });
    };
    let mut part = t.part.clone();
    part.push(m.wire.clone());
    let held: Vec<&str> = part.iter().map(String::as_str).collect();
    let next = crate::step(step.variant, initial, line, &held)?;
    match next.entry {
        Some(entry) => {
            let right = matches!(step.goal, Goal::Moves(ws) if ws.contains(&entry.as_str()));
            Ok(if right { Verdict::Right { state: Box::new(next.state) } } else { Verdict::Miss })
        }
        None => Ok(Verdict::Part { part, state: Box::new(next.state) }),
    }
}

/// Backgammon: from the opening, Black left a checker alone on White's 1-point, and White threw 6-1.
const BG_HIT: [&str; 5] = ["3-1", "8/5 6/5", "6-5", "24/18 18/13", "6-1"];
/// Then White hit it and Black threw 4-2, with a checker on the bar.
const BG_BAR: [&str; 7] = ["3-1", "8/5 6/5", "6-5", "24/18 18/13", "6-1", "8/2 2/1*", "4-2"];
/// A Game played on until White has one checker left outside home, and threw 4-3.
const BG_HOME: [&str; 45] = ["3-1", "8/5 6/5", "6-5", "8/2 8/3", "6-4", "8/2 6/2", "5-4", "8/3 6/2", "6-6", "8/2 13/7 13/7 13/7", "5-5", "13/8 8/3 13/8 8/3", "4-3", "6/2 5/2", "6-3", "13/7 6/3", "5-3", "7/2 5/2", "6-2", "13/7 6/4", "4-4", "6/2 6/2 7/3 7/3", "6-5", "13/7 7/2", "6-4", "13/7 7/3", "5-4", "7/2 6/2", "6-6", "13/7 24/18* 18/12 12/6", "5-5", "bar/20 6/1* 20/15 15/10", "4-3", "bar/21* 6/3", "6-3", "bar/19 10/7", "5-3", "7/2 21/18*", "6-2", "bar/19 3/1", "4-4", "18/14 14/10", "6-5", "19/13 13/8", "4-3"];

/// The step or puzzle `key`.
pub fn find(key: &str) -> Option<Step> {
    STEPS.iter().copied().chain(puzzles()).find(|s| s.key == key)
}

/// The teaching positions ([`crate::positions`]) whose move is the one to find: Learn to play's
/// puzzles, after the steps. A puzzle's key is its position's, and so are its texts.
pub const PUZZLES: &[&str] = &[
    "chess.back-rank-mate",
    "chess.stalemate-thrown-away",
    "chess.knight-fork-on-the-queen",
    "chess960.castling-goes-somewhere-else",
    "shatranj.baring-the-king",
    "chaturanga.the-elephant-steps-forward",
    "seirawan.the-hawk-does-not-come-back",
    "capablanca.the-archbishop-mates-alone",
    "capablanca.a-fork-with-two-different-legs",
    "kingofthehill.the-hill-is-four-squares",
    "racingkings.the-check-you-cannot-play",
    "xiangqi.cannon-needs-a-screen",
    "xiangqi.generals-may-not-face",
    "janggi.cannon-with-nothing-to-leap",
    "janggi.bikjang",
    "shogi.pawn-drop-that-may-not-mate",
    "shogi.knight-out-of-nowhere",
    "go-9.the-vital-point",
    "go-13.the-cut-that-hits-both",
    "go-19.the-ladder",
    "draughts.must-take-the-most",
    "hnefatafl.shieldwall",
    "hnefatafl.caught-beside-the-throne",
    "brandubh.captured-against-the-corner",
    "tablut.lines-before-material",
    "backgammon.the-two-dice-are-one-move",
    "ur.the-safe-square-is-worth-sitting-on",
    "senet.the-water-is-not-progress",
];

/// Each puzzle as a step: its position, and its answer as the goal.
pub fn puzzles() -> impl Iterator<Item = Step> {
    PUZZLES.iter().filter_map(|key| crate::positions::POSITIONS.iter().find(|p| p.key == *key)).filter_map(|p| {
        Some(Step {
            variant: p.variant,
            key: p.key,
            diagram: if p.line.is_empty() { p.diagram } else { "" },
            line: p.line,
            goal: Goal::Moves(std::slice::from_ref(p.answer.as_ref()?)),
        })
    })
}

pub fn is_puzzle(key: &str) -> bool {
    PUZZLES.contains(&key)
}

const fn at(variant: &'static str, key: &'static str, diagram: &'static str, goal: Goal) -> Step {
    Step { variant, key, diagram, line: &[], goal }
}

/// Every step, Family by Family, each Family's in teaching order.
pub const STEPS: &[Step] = &[
    at("chess", "chess.rook", "4k3/8/8/8/8/8/8/R3K3 w - - 0 1", Goal::Moves(&["a1a5"])),
    at("chess", "chess.bishop", "4k3/p7/8/8/8/8/8/2B1K3 w - - 0 1", Goal::Moves(&["c1h6"])),
    at("chess", "chess.queen", "4k3/8/8/8/8/8/8/3QK3 w - - 0 1", Goal::Moves(&["d1a4"])),
    at("chess", "chess.knight", "4k3/p7/8/8/8/8/8/4K1N1 w - - 0 1", Goal::Moves(&["g1f3"])),
    at("chess", "chess.king", "4k3/8/8/8/8/8/3r4/4K3 w - - 0 1", Goal::Moves(&["e1d2"])),
    at("chess", "chess.pawn", "4k3/8/8/8/8/8/4P3/4K3 w - - 0 1", Goal::Moves(&["e2e4"])),
    at("chess", "chess.pawn-takes", "4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1", Goal::Moves(&["e4d5"])),
    at("chess", "chess.en-passant", "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 2", Goal::Moves(&["e5d6"])),
    at("chess", "chess.promotion", "4k3/1P6/8/8/8/8/8/4K3 w - - 0 1", Goal::Moves(&["b7b8q"])),
    at("chess", "chess.castling", "4k3/8/8/8/8/8/8/4K2R w K - 0 1", Goal::Moves(&["e1g1"])),
    at("chess", "chess.out-of-check", "4k3/8/8/8/8/1N6/3PPP2/r3K3 w - - 0 1", Goal::Moves(&["b3a1"])),
    at("chess", "chess.checkmate", "7k/8/6K1/8/8/8/8/1Q6 w - - 0 1", Goal::Wins),
    at("chess960", "chess960.castling", "4k3/p7/8/8/8/8/8/1K5R w H - 0 1", Goal::Moves(&["b1h1"])),
    at("shatranj", "shatranj.alfil", "4k3/p7/8/8/8/8/8/2E1K3 w - - 0 1", Goal::Moves(&["c1e3"])),
    at("shatranj", "shatranj.ferz", "4k3/p7/8/8/8/8/3F4/4K3 w - - 0 1", Goal::Moves(&["d2c3"])),
    at("chaturanga", "chaturanga.elephant", "4k3/p7/8/8/8/8/2G5/4K3 w - - 0 1", Goal::Moves(&["c2b3"])),
    at("kingofthehill", "kingofthehill.hill", "4k3/p7/8/8/8/3K4/8/8 w - - 0 1", Goal::Wins),
    at("racingkings", "racingkings.race", "8/6K1/8/8/8/8/k7/7R w - - 0 1", Goal::Wins),
    Step { variant: "seirawan", key: "seirawan.gating", diagram: "", line: &["e2e4", "e7e5"], goal: Goal::Moves(&["g1f3h"]) },
    at("capablanca", "capablanca.archbishop", "5k4/p9/10/10/10/10/10/2A2K4 w - - 0 1", Goal::Moves(&["c1d3"])),
    at("capablanca", "capablanca.chancellor", "5k4/p9/10/10/10/10/10/2C2K4 w - - 0 1", Goal::Moves(&["c1c8"])),
    at("xiangqi", "xiangqi.chariot", "3k5/9/9/9/9/9/9/9/9/R3K4 w - - 0 1", Goal::Moves(&["a1a7"])),
    at("xiangqi", "xiangqi.horse", "3k5/9/9/9/9/9/9/9/1R7/1N2K4 w - - 0 1", Goal::Moves(&["b1d2"])),
    at("xiangqi", "xiangqi.elephant", "3k5/9/9/9/9/2B6/9/9/9/4K4 w - - 0 1", Goal::Moves(&["c5e3"])),
    at("xiangqi", "xiangqi.advisor", "3k5/9/9/9/9/9/9/9/9/3AK4 w - - 0 1", Goal::Moves(&["d1e2"])),
    at("xiangqi", "xiangqi.general", "3k5/9/9/9/9/9/9/9/9/4K4 w - - 0 1", Goal::Moves(&["e1f1"])),
    at("xiangqi", "xiangqi.cannon", "3k5/9/9/2n6/9/2p6/9/9/9/2C1K4 w - - 0 1", Goal::Moves(&["c1c7"])),
    at("xiangqi", "xiangqi.soldier", "3k5/9/9/9/4P4/9/9/9/9/4K4 w - - 0 1", Goal::Moves(&["e6d6"])),
    at("janggi", "janggi.cannon", "3k5/9/9/9/9/9/9/2R6/4K4/2C6 w - - 0 1", Goal::Moves(&["c1c6"])),
    at("janggi", "janggi.elephant", "3k5/9/9/9/9/9/9/9/4K4/2B6 w - - 0 1", Goal::Moves(&["c1e4"])),
    at("janggi", "janggi.palace", "3k5/9/9/9/9/9/9/3A5/4K4/9 w - - 0 1", Goal::Moves(&["e2f3"])),
    at("janggi", "janggi.pass", "3k5/9/9/9/9/9/9/3A5/4K4/9 w - - 0 1", Goal::Moves(&["e2e2"])),
    at("shogi", "shogi.pawn", "4k4/9/9/9/9/9/4P4/9/4K4 b - 1", Goal::Moves(&["5g5f"])),
    at("shogi", "shogi.silver", "4k4/9/9/9/9/9/9/4S4/4K4 b - 1", Goal::Moves(&["5h4g"])),
    at("shogi", "shogi.gold", "4k4/9/9/9/9/9/9/4G4/4K4 b - 1", Goal::Moves(&["5h6h"])),
    at("shogi", "shogi.knight", "4k4/9/9/9/9/9/9/9/1N2K4 b - 1", Goal::Moves(&["8i7g"])),
    at("shogi", "shogi.promotion", "4k4/9/9/9/9/9/9/7R1/4K4 b - 1", Goal::Moves(&["2h2c+", "2h2b+", "2h2a+"])),
    at("shogi", "shogi.drop", "4k4/9/9/9/9/9/9/9/4K4 b P 1", Goal::Moves(&["P*5e"])),
    Step { variant: "checkers", key: "checkers.move", diagram: "", line: &[], goal: Goal::Moves(&["11-15"]) },
    Step { variant: "checkers", key: "checkers.capture", diagram: "", line: &["11-15", "22-18"], goal: Goal::Moves(&["15x22:18"]) },
    Step {
        variant: "draughts",
        key: "draughts.take-the-most",
        diagram: "",
        line: &["31-27", "18-23", "32-28", "23x21:27:28", "33-29", "20-24", "29x20:24", "14x25:20", "38-32", "25-30", "34x25:30", "9-14", "25-20", "15x24:20", "43-38", "17-22", "32-27"],
        goal: Goal::Moves(&["21x34:38:39:27"]),
    },
    Step {
        variant: "draughts",
        key: "draughts.crowning",
        diagram: "",
        line: &["35-30", "20-24", "40-35", "15-20", "31-26", "10-15", "33-28", "19-23", "28x10:23:14", "5x14:10", "30x10:24:14", "16-21"],
        goal: Goal::Moves(&["10-5"]),
    },
    Step {
        variant: "draughts-brazilian",
        key: "draughts-brazilian.flying-king",
        diagram: "",
        line: &["22-18", "9-14", "18x9:14", "5x14:9", "21-17", "14x21:17", "23-19", "1-5", "27-23", "10-15", "19x1:15:6", "2-6"],
        goal: Goal::Moves(&["1x19:6"]),
    },
    at("hnefatafl", "hnefatafl.move", "...XXXXX.../.....X...../.........../X....O....X/X...OOO...X/XX.OOKOO.XX/X...OOO...X/X....O....X/.........../.....X...../...XXXXX...", Goal::Moves(&["d1d3"])),
    at("hnefatafl", "hnefatafl.capture", ".........../.........../.........../.........../.........../.....K...../.........../.......X.../..O......../..X......../...........", Goal::Moves(&["h4c4"])),
    Step { variant: "hnefatafl", key: "hnefatafl.escape", diagram: ".........../.........../.........../.........../.........../X........../.........../.........../K........../.........../..........X", line: &["k1k2"], goal: Goal::Wins },
    Step { variant: "backgammon", key: "backgammon.move", diagram: "", line: &["3-1"], goal: Goal::Moves(&["8/5 6/5"]) },
    Step { variant: "backgammon", key: "backgammon.hit", diagram: "", line: &BG_HIT, goal: Goal::Moves(&["8/2 2/1*", "8/7 7/1*"]) },
    Step { variant: "backgammon", key: "backgammon.bar", diagram: "", line: &BG_BAR, goal: Goal::Moves(&["bar/21 6/4", "bar/21 8/6", "bar/21 13/11", "bar/23 6/2", "bar/23 8/4", "bar/23 13/9"]) },
    Step { variant: "backgammon", key: "backgammon.bear-off", diagram: "", line: &BG_HOME, goal: Goal::Moves(&["10/6* 3/off"]) },
    Step { variant: "ur", key: "ur.enter", diagram: "", line: &["2"], goal: Goal::Moves(&["0-2"]) },
    Step { variant: "ur", key: "ur.rosette", diagram: ".W...............B.. 66 00 w", line: &["1"], goal: Goal::Moves(&["3-4"]) },
    Step { variant: "ur", key: "ur.capture", diagram: "......W.B........B.. 65 00 w", line: &["2"], goal: Goal::Moves(&["5-7"]) },
    Step { variant: "ur", key: "ur.bear-off", diagram: ".....W...........B.. 66 00 w", line: &["2"], goal: Goal::Moves(&["13-15"]) },
    Step { variant: "ur-masters", key: "ur-masters.rosette", diagram: ".......W.B.......... 66 00 w", line: &["2"], goal: Goal::Moves(&["6-8"]) },
    Step { variant: "ur-blitz", key: "ur-blitz.far-end", diagram: "............W.....B. 44 00 w", line: &["2"], goal: Goal::Moves(&["11-13"]) },
    Step { variant: "ur-aseb", key: "ur-aseb.bear-off", diagram: "...............W...B 44 00 w", line: &["1"], goal: Goal::Moves(&["16-17"]) },
    Step { variant: "senet", key: "senet.move", diagram: "", line: &["3"], goal: Goal::Moves(&["14-17"]) },
    Step { variant: "senet", key: "senet.swap", diagram: "BWBWBWBWBWBW.W.B.............. 00 w", line: &["2"], goal: Goal::Moves(&["14-16"]) },
    Step { variant: "senet", key: "senet.beauty", diagram: "BWBWBWBWBWB.........WBW....... 00 w", line: &["3"], goal: Goal::Moves(&["23-26"]) },
    Step { variant: "senet", key: "senet.bear-off", diagram: "BWBWBWBWBWB.........WB.......W 00 w", line: &["1"], goal: Goal::Moves(&["30-off"]) },
    at("go-9", "go-9.place", "........./........./........./........./........./........./........./........./......... b", Goal::Moves(&["e5"])),
    at("go-9", "go-9.capture", "........./........./........./....X..../...XO..../....X..../........./........./......... b", Goal::Moves(&["f5"])),
    at("go-9", "go-9.edge", "........./........./........./........./........./........./........./........./OX....... b", Goal::Moves(&["a2"])),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_step_plays_and_its_goal_can_be_reached() {
        let mut keys = HashSet::new();
        for s in STEPS {
            assert!(keys.insert(s.key), "{}: twice", s.key);
            assert!(s.key.starts_with(&format!("{}.", s.variant)), "{}: key not under its Variant", s.key);
            let state = s.state().unwrap_or_else(|e| panic!("{}: {e}", s.key));
            let (initial, line) = s.start();
            match s.goal {
                Goal::Moves(ws) => {
                    for w in ws {
                        crate::apply(s.variant, initial, line, w).unwrap_or_else(|e| panic!("{}: {w}: {e}", s.key));
                    }
                }
                Goal::Wins => assert!(
                    state.moves.iter().any(|m| matches!(judge(s, initial, line, &m.wire), Ok(Verdict::Right { .. }))),
                    "{}: no move wins",
                    s.key
                ),
            }
        }
    }

    fn board(from: &str, to: &str) -> Try {
        Try { from: Some(from.into()), to: Some(to.into()), ..Try::default() }
    }

    #[test]
    fn a_knight_try_is_right_legal_or_against_the_rules() {
        let s = &find("chess.knight").unwrap();
        assert!(matches!(attempt(s, &board("g1", "f3")), Ok(Verdict::Right { .. })));
        assert_eq!(attempt(s, &board("g1", "h3")), Ok(Verdict::Miss));
        assert_eq!(attempt(s, &board("g1", "g3")), Ok(Verdict::Illegal));
        assert_eq!(attempt(s, &board("g1", "e1")), Ok(Verdict::Reselect));
    }

    #[test]
    fn the_king_may_not_step_into_check() {
        let s = &find("chess.king").unwrap();
        assert_eq!(attempt(s, &board("e1", "f2")), Ok(Verdict::Illegal));
        assert!(matches!(attempt(s, &board("e1", "d2")), Ok(Verdict::Right { .. })));
    }

    #[test]
    fn a_promotion_asks_which_piece() {
        let s = &find("chess.promotion").unwrap();
        let Ok(Verdict::Choose { moves }) = attempt(s, &board("b7", "b8")) else { panic!() };
        assert_eq!(moves.len(), 4);
        let pick = |w: &str| attempt(s, &Try { wire: Some(w.into()), ..Try::default() });
        assert!(matches!(pick("b7b8q"), Ok(Verdict::Right { .. })));
        assert_eq!(pick("b7b8n"), Ok(Verdict::Miss));
    }

    #[test]
    fn any_mate_reaches_a_mate_goal() {
        let s = &find("chess.checkmate").unwrap();
        assert!(matches!(attempt(s, &board("b1", "b8")), Ok(Verdict::Right { .. })));
                assert_eq!(attempt(s, &board("b1", "b6")), Ok(Verdict::Miss));
    }

    #[test]
    fn a_stone_is_placed_on_an_empty_point_only() {
        let s = &find("go-9.place").unwrap();
        let place = |to: &str| attempt(s, &Try { to: Some(to.into()), ..Try::default() });
        assert!(matches!(place("e5"), Ok(Verdict::Right { .. })));
        assert_eq!(place("a1"), Ok(Verdict::Miss));
        let s = &find("go-9.capture").unwrap();
        assert_eq!(attempt(s, &Try { to: Some("e5".into()), ..Try::default() }), Ok(Verdict::Illegal));
    }

    #[test]
    fn a_backgammon_turn_is_judged_once_both_dice_are_played_in_either_order() {
        let s = &find("backgammon.move").unwrap();
        for order in [["8", "5", "6", "5"], ["6", "5", "8", "5"]] {
            let Ok(Verdict::Part { part, .. }) = attempt(s, &board(order[0], order[1])) else { panic!("{order:?}") };
            let t = Try { part, ..board(order[2], order[3]) };
            assert!(matches!(attempt(s, &t), Ok(Verdict::Right { .. })), "{order:?}");
        }
        let Ok(Verdict::Part { part, .. }) = attempt(s, &board("13", "10")) else { panic!() };
        assert_eq!(attempt(s, &Try { part, ..board("10", "9") }), Ok(Verdict::Miss));
        assert_eq!(attempt(s, &board("6", "1")), Ok(Verdict::Illegal));
    }

    #[test]
    fn a_checker_on_the_bar_must_come_in_first() {
        let s = &find("backgammon.bar").unwrap();
        assert_eq!(attempt(s, &board("13", "9")), Ok(Verdict::Illegal));
    }

    #[test]
    fn a_seirawan_gate_is_a_drop_with_a_start() {
        let s = &find("seirawan.gating").unwrap();
        let Ok(Verdict::Choose { moves }) = attempt(s, &board("g1", "f3")) else { panic!() };
        assert_eq!(moves.len(), 3);
        let gate = moves.iter().find(|m| m.wire == "g1f3h").and_then(|m| m.drop.clone()).unwrap();
        let t = Try { drop: Some(gate), ..board("g1", "f3") };
        assert!(matches!(attempt(s, &t), Ok(Verdict::Right { .. })));
    }

    #[test]
    fn a_tafl_capture_takes_the_piece_off() {
        let s = &find("hnefatafl.capture").unwrap();
        let Ok(Verdict::Right { state }) = attempt(s, &board("h4", "c4")) else { panic!() };
        assert!(state.board.pieces.iter().all(|p| p.square != "c3"));
        assert_eq!(attempt(s, &board("h4", "g3")), Ok(Verdict::Illegal));
    }

    #[test]
    fn a_man_on_the_far_row_is_crowned() {
        let s = &find("draughts.crowning").unwrap();
        let Ok(Verdict::Right { state }) = attempt(s, &board("10", "5")) else { panic!() };
        assert!(state.board.pieces.iter().any(|p| p.square == "5" && p.sprite == "draughts-wK"));
        assert!(!s.state().unwrap().board.pieces.iter().any(|p| p.sprite.ends_with('K')));
    }

    #[test]
    fn janggi_passes_by_its_button() {
        let s = &find("janggi.pass").unwrap();
        assert!(matches!(attempt(s, &Try { wire: Some("e2e2".into()), ..Try::default() }), Ok(Verdict::Right { .. })));
        assert_eq!(attempt(s, &board("e2", "f3")), Ok(Verdict::Miss));
    }

    #[test]
    fn a_race_piece_enters_from_waiting_and_leaves_for_home() {
        let s = &find("ur.bear-off").unwrap();
        let t = |from: &str, to: &str| attempt(s, &board(from, to));
        let state = s.state().unwrap();
        let off = state.moves.iter().find(|m| m.wire == "13-15").unwrap();
        assert!(matches!(t(off.from.as_deref().unwrap(), off.to.as_deref().unwrap()), Ok(Verdict::Right { .. })));
        let enter = state.moves.iter().find(|m| m.wire == "0-2").unwrap();
        assert_eq!(t("waiting", enter.to.as_deref().unwrap()), Ok(Verdict::Miss));
    }

    #[test]
    fn every_puzzle_is_a_teaching_position_whose_answer_is_right() {
        assert_eq!(puzzles().count(), PUZZLES.len(), "a puzzle names no position with an answer");
        for p in puzzles() {
            let Goal::Moves([answer]) = p.goal else { panic!("{}", p.key) };
            let t = Try { wire: Some((*answer).into()), ..Try::default() };
            assert!(matches!(attempt(&p, &t), Ok(Verdict::Right { .. })), "{}", p.key);
            assert!(is_puzzle(p.key) && find(p.key) == Some(p));
        }
        assert!(!is_puzzle("chess.knight"));
    }
}
