//! Senet games in Bragd's own format (`.senet`): PGN-style tags, then turns of a throw and its
//! move, played by `rules_senet` (Kendall's rules). The format is in this crate's README.
//!
//! ```text
//! [Game "Senet"]
//! [White "Anna"]
//! [Black "Bram"]
//! [Result "*"]
//!
//! 1. 1: 14-15 2. 3: 15-18 3. 2: 13-15 4. 5: -- *
//! ```

use rules_senet::{Move, Position, Side, Throw};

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
    /// The position after the turn: pieces per house (`Position::occupant`), borne off
    /// (`Position::off`) and the side to move.
    pub after: Position,
}

/// A game read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    /// The game's tags in the file's order, but for `Game`, `Position` and `Result`, which are
    /// read into `start` and `result`.
    pub tags: Vec<(String, String)>,
    /// The `Position` tag (`Position::to_picture`), else the opening array.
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

struct Senet {
    game: rules_senet::Game,
    turn: Option<(Side, Throw)>,
}

fn why(e: rules_senet::PlayError) -> Option<Why> {
    match e {
        rules_senet::PlayError::Over => Some(Why::Over),
        rules_senet::PlayError::OutOfTurn => Some(Why::OutOfTurn),
        rules_senet::PlayError::Illegal => Some(Why::Illegal),
        rules_senet::PlayError::Unreadable(_) => None,
    }
}

impl Play for Senet {
    type Turn = Turn;

    fn throw(&mut self, w: &str) -> Result<bool, Option<Why>> {
        let throw = Throw::parse(w).ok_or(None)?;
        let side = self.game.position().to_move();
        self.game.throw(throw).map_err(why)?;
        self.turn = Some((side, throw));
        Ok(self.game.pending_throw().is_some())
    }

    fn play(&mut self, w: Option<&str>) -> Result<Turn, Option<Why>> {
        let chosen = w.map(|w| Move::parse(w).ok_or(None)).transpose()?;
        if let Some(m) = chosen {
            self.game.play(m).map_err(why)?;
        }
        let (side, throw) = self.turn.take().ok_or(Some(Why::OutOfTurn))?;
        Ok(Turn { side, throw, chosen, after: self.game.position().clone() })
    }
}

/// A game's text (as `chess::scan` finds it in a `.senet` file), read and played out. Any text
/// is read without a panic; what cannot be read stops the game with `error`.
pub fn parse(text: &str) -> Game {
    let (mut tags, moves) = pgn::tags(text);
    let found = throws::take(&mut tags, ["Game", "Position", "Result"]);
    let mut g = Game { tags, start: Position::starting(), turns: vec![], result: "*".into(), error: None };
    g.error = found.and_then(|[kind, start, result]| read(&mut g, kind, start, result, moves)).err();
    g
}

fn read(g: &mut Game, kind: Option<String>, start: Option<String>, result: Option<String>, moves: &str) -> Result<(), Error> {
    if kind.is_some_and(|k| !k.trim().eq_ignore_ascii_case("Senet")) {
        return Err(Error::Tag("Game".into()));
    }
    if let Some(p) = start {
        g.start = Position::from_picture(&p).ok_or(Error::Tag("Position".into()))?;
    }
    let words = throws::words(moves)?;
    let (r, words) = throws::result(&words, result.as_deref())?;
    g.result = r.into();
    let mut s = Senet { game: rules_senet::Game::from_position(g.start.clone()), turn: None };
    throws::turns(&mut s, words, &mut g.turns)?;
    throws::won(s.game.position().winner().map(|w| w == Side::White), r)
}

/// A game as text, which `parse` reads back as the same game. `error` is not written: a game
/// read only in part is written up to where it stopped.
pub fn write(g: &Game) -> String {
    let mut tags = vec![("Game".to_string(), "Senet".to_string())];
    if g.start != Position::starting() {
        tags.push(("Position".into(), g.start.to_picture()));
    }
    tags.extend(g.tags.iter().cloned());
    tags.push(("Result".into(), g.result.clone()));
    let turns = g.turns.iter().enumerate().map(|(i, t)| {
        let chosen = match t.chosen {
            Some(m) => m.to_wire(),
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

    const FULL: &str = include_str!("senet-test/full.senet");
    const SHORT: &str = include_str!("senet-test/short.senet");

    fn moves(text: &str) -> Game {
        parse(&format!("[Game \"Senet\"]\n\n{text}"))
    }

    #[test]
    fn the_games_read_and_are_written_back_as_they_were() {
        for (text, turns, result) in [(FULL, 278, "0-1"), (SHORT, 9, "*")] {
            let g = parse(text);
            assert_eq!(g.error, None);
            assert_eq!((g.turns.len(), g.result.as_str(), g.tag("White"), g.tag("Result")), (turns, result, Some("Anna"), None));
            assert_eq!(write(&g), text);
            assert_eq!(parse(&write(&g)), g);
        }
    }

    #[test]
    fn the_short_game_checked_by_hand() {
        let g = parse(SHORT);
        let t = &g.turns;
        // A one and a five throw again: White throws three times, then Black.
        let sides: Vec<Side> = t.iter().take(5).map(|t| t.side).collect();
        assert_eq!(sides, [Side::White, Side::White, Side::White, Side::Black, Side::Black]);
        // 4-5 exchanges: White's piece on 5, Black's sent back to 4.
        assert_eq!((t[0].after.occupant(4), t[0].after.occupant(5)), (Some(Side::Black), Some(Side::White)));
        assert_eq!(t[0].chosen, Move::parse("4-5"));
        assert_eq!(t[2].after.to_picture(), format!("BWBBWWBWB.BWB.WW{} 00 b", ".".repeat(14)));
    }

    #[test]
    fn bearing_off_and_a_throw_that_moves_nothing() {
        let g = parse(FULL);
        let pass = g.turns.iter().position(|t| t.chosen.is_none()).unwrap();
        assert_eq!(g.turns[pass].after.to_move(), g.turns[pass].side.other());
        let off = g.turns.iter().position(|t| t.chosen.is_some_and(|m| m.to == rules_senet::Spot::Off)).unwrap();
        assert_eq!(g.turns[off].after.off(g.turns[off].side), 1);
        let last = &g.turns.last().unwrap().after;
        assert_eq!((last.winner(), last.off(Side::Black)), (Some(Side::Black), 7));
    }

    #[test]
    fn a_move_the_rules_refuse_stops_the_game() {
        let refused = |turn, word: &str, why| Some(Error::Refused { turn, word: word.into(), why });
        let unreadable = |turn, word: &str| Some(Error::Unreadable { turn, word: word.into() });
        // 14-15 is a one, not a two.
        let g = moves("1. 1: 14-15 2. 2: 14-16 *");
        assert_eq!((g.error, g.turns.len()), (refused(2, "14-16", Why::Illegal), 1));
        assert_eq!(moves("1. 6: 4-10 *").error, unreadable(1, "6:"));
        assert_eq!(moves("1. 1 4-5 *").error, unreadable(1, "1"));
        assert_eq!(moves("2. 1: 4-5 *").error, unreadable(1, "2."));
        assert_eq!(moves("1. 1: 4-x *").error, unreadable(1, "4-x"));
        assert_eq!(moves("1. 1: 4-5 2. *").error, unreadable(2, "2."));
        // A throw that allows a move is not passed, and a pass is written.
        assert_eq!(moves("1. 1: -- *").error, unreadable(1, "--"));
        assert_eq!(moves("1. 1: (4-5) *").error, unreadable(1, "("));
        // Comments are no words.
        assert_eq!(moves("1. 1: {exchange} 4-5 ; a note\n*").error, None);
        // A result: there, as the tag says it, and as the board has it.
        assert_eq!(moves("1. 1: 4-5").error, Some(Error::Result));
        assert_eq!(parse("[Result \"1-0\"]\n\n1. 1: 4-5 *").error, Some(Error::Result));
        assert_eq!(parse("[Result \"1-0\"]\n\n1. 1: 4-5 1-0").error, None, "a resignation");
        assert_eq!(parse("[Game \"Ur\"]\n\n*").error, Some(Error::Tag("Game".into())));
        assert_eq!(parse("[Position \"W\"]\n\n*").error, Some(Error::Tag("Position".into())));
        let g = parse(FULL);
        let won = FULL.replace("[Result \"0-1\"]", "[Result \"*\"]").replace("0-1\n", "*\n");
        assert_eq!(parse(&won).error, Some(Error::Result));
        assert_eq!(g.error, None);
        let over = format!("{} 279. 2: 4-6 0-1\n", FULL.strip_suffix(" 0-1\n").unwrap());
        assert_eq!(parse(&over).error, refused(279, "2:", Why::Over));
    }

    #[test]
    fn a_position_and_a_throw_not_yet_moved() {
        let start = format!("{}W{}B 66 w", ".".repeat(24), ".".repeat(4));
        let text = format!("[Game \"Senet\"]\n[Position \"{start}\"]\n[Result \"*\"]\n\n1. 2: *\n");
        let g = parse(&text);
        assert_eq!(g.error, None);
        assert_eq!((g.start.to_picture(), g.turns[0].chosen, g.turns[0].after.to_move()), (start, None, Side::White));
        assert_eq!(write(&g), text);
    }

    #[test]
    fn whatever_the_text() {
        for t in ["", "[", "*", "1.", "1. :", "1. 5:", "[Position \"\"]", "1. 1: <4-5 *", "1. 1: 4-off *", "1. 1: 99999999999-1 *", "\u{feff}[Game \"Senet\"]", "1. 1: é-5 *", "((((", "}{"] {
            let g = parse(t);
            let _ = write(&g);
        }
        let long = "1. 1: 4-5 ".repeat(MAX_TURNS * 2);
        assert_eq!(moves(&long).error, Some(Error::TooLong));
    }
}
