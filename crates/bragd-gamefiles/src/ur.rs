//! Royal Game of Ur games in Bragd's own format (`.ur`): PGN-style tags, then turns of a throw
//! and its move, played by `rules_ur` under the rule set the `Variant` tag names. The format is
//! in this crate's README.
//!
//! ```text
//! [Game "Ur"]
//! [Variant "finkel"]
//! [White "Anna"]
//! [Black "Bram"]
//! [Result "*"]
//!
//! 1. 2: 0-2 2. 0: -- 3. 4: 2-6 4. 1: 0-1 *
//! ```
//!
//! A move is two steps along the mover's own path: `0` is waiting to enter, one past the path's
//! last step is borne off (`15` in Finkel's rules).

use rules_ur::{Move, Position, Rules, Side, Throw};

use crate::chess::pgn;
pub use crate::throws::{Error, MAX_TURNS, Why};
use crate::throws::{self, Play};

/// One turn: a throw and what it moved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    /// Who threw.
    pub side: Side,
    pub throw: Throw,
    /// The move played; `None` when the throw allowed none, or when it is the game's last and
    /// its move not yet played.
    pub chosen: Option<Move>,
    /// The position after the turn: pieces per square (`Position::occupant`), waiting
    /// (`Position::waiting`), borne off (`Position::off`) and the side to move.
    pub after: Position,
}

/// A game read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    /// The game's tags in the file's order, but for `Game`, `Variant`, `First`, `Position` and
    /// `Result`, which are read into `start` and `result`.
    pub tags: Vec<(String, String)>,
    /// The `Position` tag (`Position::to_picture`), else every piece waiting and the `First`
    /// tag's side (White without one) to throw; under the `Variant` tag's rule set
    /// (`Position::rules`: `finkel`, `masters`, `blitz` or `aseb`, Finkel's without one).
    pub start: Position,
    /// The turns read, up to `error`'s.
    pub turns: Vec<Turn>,
    /// `1-0` (White won), `0-1` or `*`.
    pub result: String,
    /// Why the game was not read to its end.
    pub error: Option<Error>,
}

impl Game {
    pub fn tag(&self, name: &str) -> Option<&str> {
        self.tags.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

struct Ur {
    game: rules_ur::Game,
    turn: Option<(Side, Throw)>,
}

fn why(e: rules_ur::PlayError) -> Option<Why> {
    match e {
        rules_ur::PlayError::Over => Some(Why::Over),
        rules_ur::PlayError::OutOfTurn => Some(Why::OutOfTurn),
        rules_ur::PlayError::Illegal => Some(Why::Illegal),
        rules_ur::PlayError::Unreadable(_) => None,
    }
}

impl Play for Ur {
    type Turn = Turn;

    fn throw(&mut self, w: &str) -> Result<bool, Option<Why>> {
        let throw = Throw::parse(w).ok_or(None)?;
        let side = self.game.position().to_move();
        self.game.throw(throw).map_err(why)?;
        self.turn = Some((side, throw));
        Ok(self.game.pending_throw().is_some())
    }

    fn play(&mut self, w: Option<&str>) -> Result<Turn, Option<Why>> {
        let rules = self.game.rules();
        let chosen = w
            .map(|w| {
                let (from, to) = Move::parse(w)?;
                Some(Move { from: rules.spot(from)?, to: rules.spot(to)? })
            })
            .map(|m| m.ok_or(None))
            .transpose()?;
        if let Some(m) = chosen {
            self.game.play(m).map_err(why)?;
        }
        let (side, throw) = self.turn.take().ok_or(Some(Why::OutOfTurn))?;
        Ok(Turn { side, throw, chosen, after: self.game.position().clone() })
    }
}

/// A game's text (as `chess::scan` finds it in a `.ur` file), read and played out. Any text is
/// read without a panic; what cannot be read stops the game with `error`.
pub fn parse(text: &str) -> Game {
    let (mut tags, moves) = pgn::tags(text);
    let found = throws::take(&mut tags, ["Game", "Variant", "First", "Position", "Result"]);
    let mut g = Game { tags, start: Position::starting_with(&rules_ur::FINKEL, Side::White), turns: vec![], result: "*".into(), error: None };
    g.error = found.and_then(|found| read(&mut g, found, moves)).err();
    g
}

fn read(g: &mut Game, [kind, variant, first, start, result]: [Option<String>; 5], moves: &str) -> Result<(), Error> {
    let tag = |name: &str| Error::Tag(name.into());
    if kind.is_some_and(|k| !k.trim().eq_ignore_ascii_case("Ur")) {
        return Err(tag("Game"));
    }
    let rules: &'static Rules = match variant {
        Some(v) => rules_ur::ALL.into_iter().find(|r| r.name.eq_ignore_ascii_case(v.trim())).ok_or_else(|| tag("Variant"))?,
        None => &rules_ur::FINKEL,
    };
    g.start = match (first, start) {
        (Some(_), Some(_)) => return Err(tag("First")),
        (None, Some(p)) => Position::from_picture(rules, &p).ok_or_else(|| tag("Position"))?,
        (first, None) => {
            let side = first.map_or(Some(Side::White), |f| Side::parse(&f.trim().to_ascii_lowercase())).ok_or_else(|| tag("First"))?;
            Position::starting_with(rules, side)
        }
    };
    let words = throws::words(moves)?;
    let (r, words) = throws::result(&words, result.as_deref())?;
    g.result = r.into();
    let mut u = Ur { game: rules_ur::Game::from_position(g.start.clone()), turn: None };
    throws::turns(&mut u, words, &mut g.turns)?;
    throws::won(u.game.position().winner().map(|w| w == Side::White), r)
}

/// A game as text, which `parse` reads back as the same game. `error` is not written: a game
/// read only in part is written up to where it stopped.
pub fn write(g: &Game) -> String {
    let rules = g.start.rules();
    let mut tags = vec![("Game".to_string(), "Ur".to_string()), ("Variant".into(), rules.name.into())];
    if g.start == Position::starting_with(rules, Side::Black) {
        tags.push(("First".into(), "Black".into()));
    } else if g.start != Position::starting_with(rules, Side::White) {
        tags.push(("Position".into(), g.start.to_picture()));
    }
    tags.extend(g.tags.iter().cloned());
    tags.push(("Result".into(), g.result.clone()));
    let turns = g.turns.iter().enumerate().map(|(i, t)| {
        let chosen = match t.chosen {
            Some(m) => m.to_wire(rules),
            // The game's last throw, its move not yet played: the side still to move.
            None if t.after.to_move() == t.side => String::new(),
            None => "--".into(),
        };
        format!("{}. {}: {chosen}", i + 1, t.throw).trim_end().to_string()
    });
    throws::write(&tags, turns, &g.result)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FINKEL: &str = include_str!("ur-test/finkel.ur");
    const MASTERS: &str = include_str!("ur-test/masters.ur");
    const ASEB: &str = include_str!("ur-test/aseb.ur");

    fn moves(text: &str) -> Game {
        parse(&format!("[Game \"Ur\"]\n\n{text}"))
    }

    #[test]
    fn the_games_read_and_are_written_back_as_they_were() {
        for (text, rules, first, turns, result) in [
            (FINKEL, "finkel", Side::White, 164, "0-1"),
            (MASTERS, "masters", Side::Black, 236, "1-0"),
            (ASEB, "aseb", Side::White, 12, "*"),
        ] {
            let g = parse(text);
            assert_eq!(g.error, None, "{rules}");
            assert_eq!((g.start.rules().name, g.start.to_move(), g.turns.len(), g.result.as_str()), (rules, first, turns, result));
            assert_eq!((g.tag("White"), g.tag("Variant"), g.tag("First")), (Some("Carl"), None, None));
            assert_eq!(write(&g), text);
            assert_eq!(parse(&write(&g)), g);
        }
    }

    #[test]
    fn a_line_break_in_a_tag_is_written_as_a_space() {
        let mut g = parse(ASEB);
        g.tags.retain(|(k, _)| k != "White");
        g.tags.insert(0, ("White".into(), "Carl\n\n1. 4: a\n[Game \"Ur".into()));
        let again = parse(&write(&g));
        assert_eq!((again.tag("White"), again.turns.len(), &again.error), (Some("Carl  1. 4: a [Game \"Ur"), 12, &None));
    }

    #[test]
    fn the_finkel_game_checked_by_hand() {
        let g = parse(FINKEL);
        let t = &g.turns;
        // 2-4 lands on the rosette at White's fourth step: White throws again.
        let sides: Vec<Side> = t.iter().take(5).map(|t| t.side).collect();
        assert_eq!(sides, [Side::White, Side::Black, Side::White, Side::White, Side::Black]);
        assert_eq!(t[3].after.to_picture(), format!("W.W{}B.. 56 00 b", ".".repeat(14)));
        // A throw of nought moves nothing.
        assert_eq!((t[23].throw.marks(), t[23].chosen, t[23].after.to_move()), (0, None, t[23].side.other()));
        // 14-15 bears off: one past the fourteen steps.
        let last = t.last().unwrap();
        assert_eq!((last.chosen.map(|m| m.to), last.after.off(Side::Black), last.after.winner()), (Some(rules_ur::Spot::Off), 7, Some(Side::Black)));
    }

    #[test]
    fn a_move_the_rules_refuse_stops_the_game() {
        let refused = |turn, word: &str, why| Some(Error::Refused { turn, word: word.into(), why });
        let unreadable = |turn, word: &str| Some(Error::Unreadable { turn, word: word.into() });
        let g = moves("1. 2: 0-2 2. 1: 0-2 *");
        assert_eq!((g.error, g.turns.len()), (refused(2, "0-2", Why::Illegal), 1));
        assert_eq!(moves("1. 5: 0-5 *").error, unreadable(1, "5:"));
        // Finkel's rules throw four dice, Masters' three.
        assert_eq!(moves("1. 4: 0-4 *").error, None);
        assert_eq!(parse("[Variant \"Masters\"]\n\n1. 4: 0-4 *").error, refused(1, "4:", Why::Illegal));
        assert_eq!(moves("1. 2: 0-16 *").error, unreadable(1, "0-16"));
        // Nought moves nothing in Finkel's rules: written `--`, and nothing else.
        assert_eq!(moves("1. 0: -- 2. 1: 0-1 *").error, None);
        assert_eq!(moves("1. 0: 2. 1: 0-1 *").error, unreadable(1, "2."));
        assert_eq!(moves("1. 0: 0-1 *").error, unreadable(1, "0-1"));
        // `0-1` is a move or a result by where it stands: the result is the last word.
        let g = moves("1. 1: 0-1 0-1");
        assert_eq!((g.error, g.turns.len(), g.result.as_str()), (None, 1, "0-1"));
        let g = moves("1. 1: 0-1");
        assert_eq!((g.error, g.turns[0].chosen, g.result.as_str()), (None, None, "0-1"), "a throw not yet moved, then a result");
        for (tags, tag) in [("[Variant \"bell\"]", "Variant"), ("[First \"Red\"]", "First"), ("[Game \"Senet\"]", "Game"), ("[Position \"x\"]", "Position"), ("[Variant \"finkel\"]\n[variant \"masters\"]", "Variant")] {
            assert_eq!(parse(&format!("{tags}\n\n*")).error, Some(Error::Tag(tag.into())));
        }
        let start = Position::starting_with(&rules_ur::FINKEL, Side::Black).to_picture();
        assert_eq!(parse(&format!("[First \"Black\"]\n[Position \"{start}\"]\n\n*")).error, Some(Error::Tag("First".into())));
        let over = format!("{} 165. 2: 0-2 0-1\n", FINKEL.strip_suffix(" 0-1\n").unwrap());
        assert_eq!(parse(&over).error, refused(165, "2:", Why::Over));
    }

    #[test]
    fn a_position_and_a_throw_not_yet_moved() {
        let start = format!("{}W{}B. 50 16 b", ".".repeat(5), ".".repeat(12));
        let text = format!("[Game \"Ur\"]\n[Variant \"finkel\"]\n[Position \"{start}\"]\n[Result \"*\"]\n\n1. 1: *\n");
        let g = parse(&text);
        assert_eq!(g.error, None);
        assert_eq!((g.start.to_picture(), g.turns[0].chosen, g.turns[0].after.to_move()), (start, None, Side::Black));
        assert_eq!(write(&g), text);
    }

    /// The README's examples, both games, read as it says.
    #[test]
    fn the_examples_read() {
        let readme = include_str!("../README.md");
        let examples: Vec<&str> = readme.split("```text").skip(2).map(|b| b.split("```").next().unwrap_or_default()).collect();
        let (senet, ur) = (crate::senet::parse(examples[0]), parse(examples[1]));
        assert_eq!((senet.error, senet.turns.len()), (None, 9));
        assert_eq!((ur.error, ur.turns.len(), ur.turns[5].side), (None, 6, Side::White));
        assert_eq!(senet.turns[0].after.occupant(4), Some(rules_senet::Side::Black));
    }

    #[test]
    fn whatever_the_text() {
        for t in ["", "[", "*", "1.", "1. :", "1. 4:", "[Variant \"\"]", "[Position \"\"]", "1. 1: 0-255 *", "1. 1: 99999999999-1 *", "1. 1: -1 *", "1. 1: + *", "\u{feff}[Game \"Ur\"]", "((((", "1. 1: 0-1 0-1 0-1"] {
            let g = parse(t);
            let _ = write(&g);
        }
        let long = "1. 1: 0-1 ".repeat(MAX_TURNS * 2);
        assert_eq!(moves(&long).error, Some(Error::TooLong));
    }

    #[test]
    fn the_games_pass_lists_each_game_with_its_tags() {
        use crate::chess::scan::{RESULT, WHITE, scan};
        use crate::chess::{Format, table};
        let file = format!("{FINKEL}\n{MASTERS}\n{ASEB}");
        let (mut heads, mut ix) = (vec![], table::Indexer::new(Format::Ur));
        scan(file.as_bytes(), &std::sync::atomic::AtomicBool::new(false), Format::Ur, true, false, |h| {
            let r = table::row(0, &ix.rec(h), Format::Ur, &|_| String::new());
            heads.push((h.offset as usize, h.len as usize, h.tag(WHITE).to_string(), h.tag(RESULT).to_string(), h.plies, r.moves));
            true
        })
        .unwrap();
        let found: Vec<_> = heads.iter().map(|h| (h.2.as_str(), h.3.as_str(), h.4, h.5)).collect();
        assert_eq!(found, [("Carl", "0-1", 164, 164), ("Carl", "1-0", 236, 236), ("Carl", "*", 12, 12)]);
        let (at, len, ..) = heads[1];
        assert_eq!(parse(&file[at..at + len]), parse(MASTERS));
    }
}
