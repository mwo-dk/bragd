//! Learn to play: a Family's tutorial steps from `bragd_games::learn`, with their texts in the
//! current language, and each try checked there. Progress is counted in state.json as the
//! usage signal `learn` and one count per step reached, `learn.<step>`; nothing leaves the machine.

use bragd_core::config::Config;
use bragd_core::i18n::{self, tr};
use bragd_core::state::AppState;
use bragd_games::learn::{self, Step, Try, Verdict};
use bragd_games::{Family, GameError, State, Variant};
use serde::Serialize;

/// A step as the page shows it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lesson {
    pub key: &'static str,
    pub variant: &'static str,
    pub variant_name: &'static str,
    pub goal: String,
    pub state: State,
    /// Reached before, on this machine.
    pub done: bool,
    /// A puzzle: a teaching position whose move is to be found.
    pub puzzle: bool,
}

/// How a try went, worded.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    pub verdict: Verdict,
    /// What to say: the rule the step teaches, or why the try missed. Empty when there is nothing to say.
    pub text: String,
}

/// A step's goal or the rule it teaches. A puzzle's are its teaching position's: the goal names
/// its title, and its text is shown once the move is found, as it gives the move away.
fn texts(step: &Step, part: &str) -> String {
    if !learn::is_puzzle(step.key) {
        return tr(&format!("learn.{}.{part}", step.key), &[]);
    }
    match part {
        "goal" => tr("learn.puzzle", &[("title", &tr(&format!("position.{}.title", step.key), &[]))]),
        _ => tr(&format!("position.{}.text", step.key), &[]),
    }
}

fn state(mut s: State) -> State {
    i18n::move_words(&mut s);
    s
}

/// The steps of `family`'s Variants that are on, in teaching order.
pub fn lessons(family: Family, cfg: &Config, st: &AppState) -> Vec<Lesson> {
    learn::STEPS
        .iter()
        .copied()
        .chain(learn::puzzles())
        .filter(|s| Variant::from_key(s.variant).is_some_and(|v| v.family() == family) && cfg.variant_on(s.variant))
        .filter_map(|s| {
            Some(Lesson {
                key: s.key,
                variant: s.variant,
                variant_name: Variant::from_key(s.variant)?.info().name,
                goal: texts(&s, "goal"),
                state: state(s.state().ok()?),
                done: st.feature_uses.get(&format!("learn.{}", s.key)).is_some_and(|n| *n > 0),
                puzzle: learn::is_puzzle(s.key),
            })
        })
        .collect()
}

/// The first move of a Game of `family` was played: Play stops offering Learn to play for it.
pub fn played(family: Family) {
    bragd_core::tips::used(&format!("play.{}", family.key()));
}

/// Whether Play offers Learn to play for `family`: no Game of it played, and none of its steps reached.
pub fn offered(family: Family, st: &AppState) -> bool {
    let used = |k: String| st.feature_uses.get(&k).is_some_and(|n| *n > 0);
    !used(format!("play.{}", family.key()))
        && !learn::STEPS.iter().copied().chain(learn::puzzles()).any(|s| Variant::from_key(s.variant).is_some_and(|v| v.family() == family) && used(format!("learn.{}", s.key)))
}

/// Checks a try at the step `key`; reaching its goal counts.
pub fn answer(key: &str, t: &Try) -> Result<Answer, GameError> {
    let step = learn::find(key).ok_or_else(|| GameError::BadPosition { reason: format!("no step {key}") })?;
    let verdict = match learn::attempt(&step, t)? {
        Verdict::Right { state: s } => Verdict::Right { state: Box::new(state(*s)) },
        Verdict::Part { part, state: s } => Verdict::Part { part, state: Box::new(state(*s)) },
        v => v,
    };
    let puzzle = learn::is_puzzle(key);
    let text = match &verdict {
        Verdict::Right { .. } => texts(&step, "why"),
        Verdict::Illegal if !puzzle => texts(&step, "why"),
        Verdict::Miss if puzzle => tr("learn.puzzle_miss", &[]),
        Verdict::Miss => tr("learn.miss", &[("goal", &texts(&step, "goal"))]),
        _ => String::new(),
    };
    if matches!(verdict, Verdict::Right { .. }) {
        let _ = AppState::update(|st| {
            bragd_core::tips::count(st, "learn");
            bragd_core::tips::count(st, &format!("learn.{key}"));
        });
    }
    Ok(Answer { verdict, text })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_steps_of_variants_that_are_on_show_and_reached_ones_are_marked() {
        let mut cfg = Config::default();
        let mut st = AppState::default();
        st.feature_uses.insert("learn.chess.knight".into(), 1);
        let all = lessons(Family::Chess, &cfg, &st);
        assert!(all.iter().any(|l| l.key == "chess.knight" && l.done));
        assert!(all.iter().any(|l| l.key == "chess.rook" && !l.done));
        cfg.families.variant.insert("chess".into(), false);
        assert!(lessons(Family::Chess, &cfg, &st).iter().all(|l| l.variant != "chess"));
    }

    #[test]
    fn a_wrong_try_names_the_rule_and_a_miss_names_the_goal() {
        let board = |from: &str, to: &str| Try { from: Some(from.into()), to: Some(to.into()), ..Try::default() };
        let illegal = answer("chess.knight", &board("g1", "g3")).unwrap();
        assert_eq!(illegal.text, tr("learn.chess.knight.why", &[]));
        let miss = answer("chess.knight", &board("g1", "h3")).unwrap();
        assert!(miss.text.contains(&tr("learn.chess.knight.goal", &[])), "{}", miss.text);
    }

    #[test]
    fn a_puzzle_keeps_its_answer_until_it_is_found() {
        let p = "chess.back-rank-mate";
        let board = |from: &str, to: &str| Try { from: Some(from.into()), to: Some(to.into()), ..Try::default() };
        let miss = answer(p, &board("g1", "f1")).unwrap();
        assert_eq!(miss.text, tr("learn.puzzle_miss", &[]));
        assert_eq!(answer(p, &board("d1", "e3")).unwrap().text, "");
        let st = AppState::default();
        let lesson = lessons(Family::Chess, &Config::default(), &st).into_iter().find(|l| l.key == p).unwrap();
        assert!(lesson.puzzle && lesson.goal.contains(&tr("position.chess.back-rank-mate.title", &[])));
    }

    #[test]
    fn play_offers_learn_to_play_until_a_game_is_played_or_a_step_reached() {
        let mut st = AppState::default();
        assert!(offered(Family::Go, &st));
        st.feature_uses.insert("play.go".into(), 1);
        assert!(!offered(Family::Go, &st));
        st.feature_uses.insert("learn.chess.rook".into(), 1);
        assert!(!offered(Family::Chess, &st));
        assert!(offered(Family::Shogi, &st));
    }
}
