//! Learn the app: walkthroughs of the flows a new user finds long. A walkthrough opens where its
//! feature lives (the feature's `open`, as a Tip's *Show me*), then points at one control after
//! another, each with a line on what to do there. It points and never covers: the page stays
//! usable, and clicking the control the step points at moves on to the next step.
//!
//! A step names its control by an anchor, which the desktop app writes as `data-walk="<anchor>"`
//! on that control; a test checks that every anchor is still on a page. Its texts are
//! `walk.<id>.title` and `walk.<id>.<n>`, from 1. Each step done is counted in state.json, as
//! Learn to play's are (`walk.<id>.<n>`), so a walkthrough left half way resumes where it was.

use serde::Serialize;

use crate::config::Config;
use crate::features;
use crate::state::AppState;

pub struct Walkthrough {
    pub id: &'static str,
    /// The F1 feature it walks through: where it opens, and whom it shows to.
    pub feature: &'static str,
    /// The anchor of each step's control, in order.
    pub steps: &'static [&'static str],
}

const fn w(id: &'static str, feature: &'static str, steps: &'static [&'static str]) -> Walkthrough {
    Walkthrough { id, feature, steps }
}

/// The usage signal and the F1 feature of Learn the app.
pub const FEATURE: &str = "walkthroughs";

pub const WALKTHROUGHS: &[Walkthrough] = &[
    w("tournament", "tournaments", &["clubs-create", "clubs-add-member", "tournaments-create", "tournaments-add", "tn-tab-round", "tournaments-pair", "tournaments-result"]),
    w("import", "databases", &["db-tab-files", "db-open", "db-import", "db-tab-libraries", "lib-review", "lib-dedupe"]),
    w("engine", "engines", &["engines-known", "engines-pick", "engines-by-variant"]),
    w("peer", "peers", &["peers-show-code", "peers-look", "peers-pair", "peers-paired"]),
    w("friends", "friends", &["sidebar-friends", "friends-sign-in", "friends-ask", "friends-invite", "friends-games"]),
];

pub fn find(id: &str) -> Option<&'static Walkthrough> {
    WALKTHROUGHS.iter().find(|w| w.id == id)
}

/// A step as the app shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Step {
    pub anchor: &'static str,
    pub text: String,
}

/// A walkthrough as the app shows it, in the current language.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct View {
    pub id: &'static str,
    pub feature: &'static str,
    pub title: String,
    /// Where it starts: the feature's `open` (`features::Feature::open`).
    pub open: &'static str,
    pub steps: Vec<Step>,
    /// How many steps were done on this machine: the last one done, counted from 1. It resumes
    /// at the step after it.
    pub reached: usize,
}

/// The last step of `w` done, from 1; 0 when none was.
fn reached(w: &Walkthrough, st: &AppState) -> usize {
    (1..=w.steps.len()).rev().find(|n| st.feature_uses.get(&format!("walk.{}.{n}", w.id)).is_some_and(|c| *c > 0)).unwrap_or(0)
}

/// The walkthroughs whose features show to the user of `cfg` (a Family that is off, a Bragd
/// server not set), with what was reached of each.
pub fn list(cfg: &Config, st: &AppState) -> Vec<View> {
    WALKTHROUGHS
        .iter()
        .filter_map(|w| {
            let f = features::find(w.feature).filter(|f| features::shown(cfg, f))?;
            Some(View {
                id: w.id,
                feature: w.feature,
                title: crate::i18n::tr(&format!("walk.{}.title", w.id), &[]),
                open: f.open,
                steps: w.steps.iter().enumerate().map(|(i, a)| Step { anchor: a, text: crate::i18n::tr(&format!("walk.{}.{}", w.id, i + 1), &[]) }).collect(),
                reached: reached(w, st),
            })
        })
        .collect()
}

/// The walkthrough `id` started over (`n` 0), forgetting what was reached, or its step `n`
/// (from 1) was done.
pub fn reach(st: &mut AppState, id: &str, n: usize) {
    let Some(w) = find(id) else { return };
    if n == 0 {
        for k in 1..=w.steps.len() {
            st.feature_uses.remove(&format!("walk.{id}.{k}"));
        }
        crate::tips::count(st, "walkthroughs");
    } else if n <= w.steps.len() {
        crate::tips::count(st, &format!("walk.{id}.{n}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_walkthrough_walks_a_feature_and_has_its_texts() {
        let reference = crate::i18n::catalogue(crate::i18n::REFERENCE);
        let mut ids = HashSet::new();
        for w in WALKTHROUGHS {
            assert!(ids.insert(w.id), "{}: twice", w.id);
            assert!(features::find(w.feature).is_some(), "{}: no feature {}", w.id, w.feature);
            assert!(!w.steps.is_empty());
            let keys = std::iter::once("title".to_string()).chain((1..=w.steps.len()).map(|n| n.to_string()));
            for k in keys {
                let key = format!("walk.{}.{k}", w.id);
                assert!(reference.get(&key).and_then(|v| v.as_str()).is_some_and(|t| !t.is_empty()), "no text {key}");
            }
        }
    }

    /// Screens change: every control a step points at is still on a page of the desktop app.
    #[test]
    fn every_step_points_at_a_control_the_app_has() {
        fn walk(d: &std::path::Path, out: &mut String) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.extension().is_some_and(|x| x == "svelte") {
                    out.push_str(&std::fs::read_to_string(&p).unwrap_or_default());
                }
            }
        }
        let mut gui = String::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gui/src"), &mut gui);
        assert!(!gui.is_empty(), "the desktop app's pages are not where they were");
        for w in WALKTHROUGHS {
            for a in w.steps {
                // An anchor built from a loop's id (`db-tab-{id}`) is found by its stem.
                let found = gui.contains(&format!("data-walk=\"{a}\"")) || a.rsplit_once('-').is_some_and(|(stem, _)| gui.contains(&format!("data-walk=\"{stem}-{{")));
                assert!(found, "{}: no control has data-walk=\"{a}\"", w.id);
            }
        }
    }

    #[test]
    fn a_walkthrough_resumes_after_the_last_step_reached_and_starts_over_clean() {
        let mut st = AppState::default();
        let all = |st: &AppState| list(&Config::default(), st).into_iter().find(|v| v.id == "engine").unwrap();
        assert_eq!(all(&st).reached, 0);
        reach(&mut st, "engine", 0);
        reach(&mut st, "engine", 1);
        reach(&mut st, "engine", 2);
        assert_eq!(all(&st).reached, 2);
        assert_eq!(st.feature_uses.get(FEATURE), Some(&1));
        reach(&mut st, "engine", 9);
        assert_eq!(all(&st).reached, 2, "no such step");
        reach(&mut st, "engine", 0);
        assert_eq!(all(&st).reached, 0, "starting over forgets the old place");
        assert_eq!(st.feature_uses.get(FEATURE), Some(&2));
    }

    #[test]
    fn a_walkthrough_shows_only_where_its_feature_does() {
        let ids = |cfg: &Config| list(cfg, &AppState::default()).iter().map(|v| v.id).collect::<Vec<_>>();
        // Play with Friends needs a Bragd server address: a fresh config has one, an emptied one not.
        let emptied = Config::parse("[online]\nserver = \"\"\n").unwrap();
        assert!(ids(&Config::default()).contains(&"friends") && !ids(&emptied).contains(&"friends"));
        assert!(ids(&emptied).contains(&"tournament") && ids(&emptied).contains(&"engine"));
    }
}
