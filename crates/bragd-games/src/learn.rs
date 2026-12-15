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
    let now = crate::step(step.variant, initial, line, &held)?;
    let found: Vec<&LegalMove> = match &t.wire {
        Some(w) => now.state.steps.iter().chain(&now.state.moves).filter(|m| &m.wire == w).collect(),
        None => now.state.steps.iter().filter(|m| fits(m, t)).collect(),
    };
    let Some(m) = found.first() else {
        let reselect = t.from.is_some() && t.to.as_ref().is_some_and(|to| now.state.steps.iter().any(|m| m.from.as_ref() == Some(to)));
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

pub fn find(key: &str) -> Option<&'static Step> {
    STEPS.iter().find(|s| s.key == key)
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
            // A goal anyone reaches by chance teaches nothing: some legal move misses it.
            assert!(state.moves.iter().any(|m| matches!(judge(s, initial, line, &m.wire), Ok(Verdict::Miss))), "{}: every move is right", s.key);
        }
    }

    fn board(from: &str, to: &str) -> Try {
        Try { from: Some(from.into()), to: Some(to.into()), ..Try::default() }
    }

    #[test]
    fn a_knight_try_is_right_legal_or_against_the_rules() {
        let s = find("chess.knight").unwrap();
        assert!(matches!(attempt(s, &board("g1", "f3")), Ok(Verdict::Right { .. })));
        assert_eq!(attempt(s, &board("g1", "h3")), Ok(Verdict::Miss));
        assert_eq!(attempt(s, &board("g1", "g3")), Ok(Verdict::Illegal));
        assert_eq!(attempt(s, &board("g1", "e1")), Ok(Verdict::Reselect));
    }

    #[test]
    fn the_king_may_not_step_into_check() {
        let s = find("chess.king").unwrap();
        assert_eq!(attempt(s, &board("e1", "f2")), Ok(Verdict::Illegal));
        assert!(matches!(attempt(s, &board("e1", "d2")), Ok(Verdict::Right { .. })));
    }

    #[test]
    fn a_promotion_asks_which_piece() {
        let s = find("chess.promotion").unwrap();
        let Ok(Verdict::Choose { moves }) = attempt(s, &board("b7", "b8")) else { panic!() };
        assert_eq!(moves.len(), 4);
        let pick = |w: &str| attempt(s, &Try { wire: Some(w.into()), ..Try::default() });
        assert!(matches!(pick("b7b8q"), Ok(Verdict::Right { .. })));
        assert_eq!(pick("b7b8n"), Ok(Verdict::Miss));
    }

    #[test]
    fn any_mate_reaches_a_mate_goal() {
        let s = find("chess.checkmate").unwrap();
        assert!(matches!(attempt(s, &board("b1", "b8")), Ok(Verdict::Right { .. })));
                assert_eq!(attempt(s, &board("b1", "b6")), Ok(Verdict::Miss));
    }

    #[test]
    fn a_stone_is_placed_on_an_empty_point_only() {
        let s = find("go-9.place").unwrap();
        let place = |to: &str| attempt(s, &Try { to: Some(to.into()), ..Try::default() });
        assert!(matches!(place("e5"), Ok(Verdict::Right { .. })));
        assert_eq!(place("a1"), Ok(Verdict::Miss));
        let s = find("go-9.capture").unwrap();
        assert_eq!(attempt(s, &Try { to: Some("e5".into()), ..Try::default() }), Ok(Verdict::Illegal));
    }
}
