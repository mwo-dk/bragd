//! Backgammon matches: GNU Backgammon's match text (`.mat`, which Jellyfish and other programs
//! write too) and its SGF (`GM[6]`). Each game is played by `rules_backgammon`: every action
//! keeps its side, its dice, the position after it and the cube. The formats are in this
//! crate's README.
//!
//! ```text
//!  3 point match
//!
//!  Game 1
//!  Anna : 0                             Bram : 0
//!   1) 31: 8/5 6/5                      42: 8/4 6/4
//!   2)  Doubles => 2                     Drops
//!       Wins 1 point
//! ```
//!
//! Nackgammon and hypergammon (1 to 3 checkers a side) start each game from their own array,
//! `Game::start`. A beaver or a raccoon is two actions by the player who makes it: a take, then a
//! double.

use std::io::{self, BufRead};
use std::rc::Rc;

use rules_backgammon::{Concession, Cube, Destination, Layout, Origin, Outcome, Play, PlayError, Position, Roll, Side, Turn};

use crate::chess::lex::{Lexer, Sgf};
use crate::chess::pgn;

/// The most games `parse` keeps of one match. `read` hands every game over, one at a time.
pub const MAX_GAMES: usize = 10_000;
/// The most header tags kept of one match, the rest read past.
pub const MAX_TAGS: usize = 64;
/// The most characters kept of the word an `Error` names.
pub const MAX_WORD: usize = 64;
/// The most actions read of one game: a long game has about 150.
pub const MAX_ACTIONS: usize = 10_000;
/// A `.mat` entry that starts at this column or later is the right-hand player's (`Black`).
const RIGHT: usize = 20;

/// A match read: its header and its games.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    /// The header's tags in the file's order: a `.mat` file's `; [Event "…"]` lines; an SGF's
    /// first game's `EV`, `RO`, `PC` and `DT` as `Event`, `Round`, `Site` and `Date`.
    pub tags: Vec<(String, String)>,
    /// The match length in points; 0 for money play or when the file does not say.
    pub length: u16,
    pub games: Vec<Game>,
    /// Why the match was not read: a variant `rules_backgammon` does not play.
    pub error: Option<Error>,
}

impl Match {
    /// A header tag, kept while there are fewer than `MAX_TAGS`, its value up to `pgn::MAX_TAG`
    /// characters.
    fn add_tag(&mut self, k: String, v: &str) {
        if self.tags.len() < MAX_TAGS {
            self.tags.push((k, v.chars().take(pgn::MAX_TAG).collect()));
        }
    }

    pub fn tag(&self, name: &str) -> Option<&str> {
        self.tags.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

/// One game of a match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    /// Its place in the file, from 1.
    pub number: u32,
    /// White's and Black's names: a `.mat` file's left and right columns, an SGF's `PW` and `PB`.
    pub players: [String; 2],
    /// White's and Black's scores before the game.
    pub score: [u16; 2],
    /// The Crawford game: the cube is out of play (`Cube::in_play`).
    pub crawford: bool,
    /// The position before the first action: the opening array with the side that moved first
    /// to move, or a position the file sets up.
    pub start: Position,
    /// The cube before the first action.
    pub cube: Cube,
    /// The actions read, up to `error`'s.
    pub actions: Vec<Action>,
    /// How the game ended, when it did: on the board, by a dropped double or a resignation.
    pub outcome: Option<Outcome>,
    /// Why the game was not read to its end.
    pub error: Option<Error>,
    /// Where the game is in the text (`read`: in what was read), in bytes: its `Game` line or
    /// its `(`, and its length.
    pub offset: usize,
    pub len: usize,
}

impl Game {
    /// `1-0` (White won), `0-1` or `*`.
    pub fn result(&self) -> &'static str {
        match self.outcome {
            Some(o) if o.winner == Side::White => "1-0",
            Some(_) => "0-1",
            None => "*",
        }
    }
}

/// One thing a player did, and the game after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    /// Who did it: the mover, the doubler, the player answering a double, the one resigning.
    pub side: Side,
    pub kind: Kind,
    /// The position after it: checkers per point (`Position::point`), on the bar
    /// (`Position::bar`), borne off (`Position::off`), and the side to move.
    pub after: Position,
    /// The cube after it: its value, and who owns it (`None`: centred).
    pub cube: Cube,
}

/// What a player did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The dice and the turn played with them, in the rules' own spelling (a pass when nothing
    /// could be played). `None`: the dice were thrown and nothing was played, as before a
    /// resignation.
    Move {
        roll: Roll,
        turn: Option<Turn>,
    },
    /// A double; straight after the same player's take, a beaver or a raccoon.
    Double,
    Take,
    Drop,
    /// The player resigned at this grade.
    Resign(Concession),
}

/// Why a game or a match was not read to its end. `action` counts a game's actions from 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The word is not what the format has there.
    Unreadable { action: u32, word: String },
    /// The rules refuse the action.
    Refused { action: u32, word: String, why: PlayError },
    /// What the file asks for is not backgammon as `rules_backgammon` plays it: a variant other
    /// than nackgammon and hypergammon, or another SGF game (`GM`).
    Unsupported(String),
    /// The result written (`Wins 2 points`, `RE`) differs from the board's, or is no result.
    Result,
    /// More than `MAX_ACTIONS` actions.
    TooLong,
}

/// A match's text (a `.mat` file, or an SGF file of backgammon games), read and played out:
/// `read`, its first `MAX_GAMES` games kept. Any text is read without a panic; what cannot be
/// read stops its game with `Game::error`.
pub fn parse(text: &str) -> Match {
    let mut games = vec![];
    let mut m = read(text.as_bytes(), |_, g| {
        games.push(g);
        games.len() < MAX_GAMES
    })
    .expect("a text in memory reads without an error");
    m.games = games;
    m
}

/// A match read from `r` as it streams by, a game at a time, so a file of any length is read
/// to its end with one game in memory: each game is handed to `each`, with the match's header
/// as far as it is read (`games` empty), until `each` says to stop. Gives the header. A `.mat`
/// file is decoded line by line (`chess::scan::text`).
pub fn read(mut r: impl BufRead, mut each: impl FnMut(&Match, Game) -> bool) -> io::Result<Match> {
    let head = r.fill_buf()?;
    let head = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    // shortcut: told by the first buffer's bytes; a file opening with more whitespace than a
    // buffer holds is taken for `.mat`.
    if head.trim_ascii_start().starts_with(b"(") { sgf(r, &mut each) } else { mat(r, &mut each) }
}

/// Whether an SGF file's first game is backgammon (`GM[6]`), from its first bytes: what tells
/// it from a Go file, which is `.sgf` too.
pub fn is_sgf(head: &[u8]) -> bool {
    let mut lex = Lexer::new(head);
    while let Ok(Some((_, tok))) = lex.sgf(true) {
        match tok {
            Sgf::Prop(name, values) if name == "GM" => {
                return values.first().is_some_and(|v| v.trim_ascii() == b"6");
            }
            Sgf::Node | Sgf::Open => {}
            Sgf::Prop(..) => {}
            Sgf::Close => return false,
        }
    }
    false
}

/// The array each game starts from.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Array {
    Backgammon,
    Nackgammon,
    /// With 1 to 3 checkers a side.
    Hypergammon(u8),
}

impl Array {
    /// A variant's name, as `.mat`'s `Variation` tag or SGF's `RU` writes it: `NackGammon`,
    /// `Hypergammon2`, `3-chequer hypergammon`. `None` for any other variant.
    fn named(name: &str) -> Option<Array> {
        let n = name.trim().to_ascii_lowercase();
        if n.contains("hypergammon") {
            let digits: Vec<u8> = n.bytes().filter(u8::is_ascii_digit).collect();
            return match digits[..] {
                [] => Some(Array::Hypergammon(3)),
                [d @ b'1'..=b'3'] => Some(Array::Hypergammon(d - b'0')),
                _ => None,
            };
        }
        match n.as_str() {
            "backgammon" | "standard" | "standard backgammon" => Some(Array::Backgammon),
            "nackgammon" => Some(Array::Nackgammon),
            _ => None,
        }
    }

    fn start(self, to_move: Side) -> Position {
        match self {
            Array::Backgammon => Position::starting_with(to_move),
            Array::Nackgammon => Position::nackgammon_with(to_move),
            Array::Hypergammon(n) => Position::hypergammon_with(to_move, n).expect("1 to 3 checkers"),
        }
    }
}

/// A game being read: the record, and the rules it is played by.
struct Reading {
    game: Game,
    rules: rules_backgammon::Game,
    array: Array,
}

impl Reading {
    fn new(number: u32, offset: usize, players: [String; 2], score: [u16; 2], crawford: bool, array: Array) -> Reading {
        let cube = if crawford { Cube::out_of_play() } else { Cube::centred() };
        let start = array.start(Side::White);
        Reading {
            game: Game { number, players, score, crawford, start, cube, actions: vec![], outcome: None, error: None, offset, len: 0 },
            rules: Reading::rules(start, cube),
            array,
        }
    }

    /// The rules a game is read by. Beavers are allowed: a match file has none, and a money
    /// game's beaver is played as written.
    fn rules(start: Position, cube: Cube) -> rules_backgammon::Game {
        rules_backgammon::Game::with_cube(start, cube).with_beavers(true)
    }

    /// The game set up again from `start` with `cube`, before its first action or within it.
    fn set_up(&mut self, start: Position, cube: Cube) {
        if self.game.actions.is_empty() {
            (self.game.start, self.game.cube) = (start, cube);
        }
        self.rules = Reading::rules(start, cube);
    }

    /// Every game starts from `array`'s, from the next action on.
    fn play_from(&mut self, array: Array) {
        self.array = array;
        self.set_up(array.start(self.rules.position().to_move()), self.game.cube);
    }

    /// Plays `kind` by `side`, as the file spells it in `word`.
    fn act(&mut self, side: Side, kind: Kind, word: &str) -> Result<(), Error> {
        if self.game.actions.len() >= MAX_ACTIONS {
            return Err(Error::TooLong);
        }
        let action = self.game.actions.len() as u32 + 1;
        let refused = |why| Error::Refused { action, word: word.into(), why };
        // Who moves first is the first mover: the opening roll is not in the files.
        if self.rules.is_opening() && side != self.rules.position().to_move() {
            self.set_up(self.array.start(side), self.game.cube);
        }
        // Doubled again, at once: a beaver or a raccoon, taken and redoubled.
        if kind == Kind::Double && self.rules.cube().offer() == Some(side.other()) {
            self.act(side, Kind::Take, word)?;
            let action = action + 1;
            self.rules.beaver(side).map_err(|why| Error::Refused { action, word: word.into(), why })?;
            let r = &self.rules;
            self.game.actions.push(Action { side, kind, after: *r.position(), cube: r.cube() });
            return Ok(());
        }
        let r = &mut self.rules;
        let kind = match kind {
            Kind::Move { roll, turn } => {
                if side != r.position().to_move() {
                    return Err(refused(PlayError::NotYourTurn));
                }
                r.roll(roll).map_err(refused)?;
                let pass = r.turns() == [Turn::pass()];
                let turn = match turn {
                    Some(t) => Some(r.position().turn_as_written(roll, &t).ok_or(refused(PlayError::NotLegal))?),
                    // Nothing written: a pass, or dice thrown and not played.
                    None => pass.then(Turn::pass),
                };
                if let Some(t) = &turn {
                    r.play_turn(t).map_err(refused)?;
                }
                Kind::Move { roll, turn }
            }
            Kind::Double => {
                if side != r.position().to_move() {
                    return Err(refused(PlayError::NotYourTurn));
                }
                r.offer_double(side).map_err(refused)?;
                Kind::Double
            }
            Kind::Take => {
                r.take(side).map_err(refused)?;
                Kind::Take
            }
            Kind::Drop => {
                r.drop(side).map_err(refused)?;
                Kind::Drop
            }
            Kind::Resign(c) => {
                r.resign(side, c).map_err(refused)?;
                Kind::Resign(c)
            }
        };
        self.game.actions.push(Action { side, kind, after: *r.position(), cube: r.cube() });
        Ok(())
    }

    /// `winner` won `points`: as the board has it, else by the other side's resignation.
    fn won(&mut self, winner: Side, points: u16, resigned: bool, word: &str) -> Result<(), Error> {
        if let Some(o) = self.rules.outcome() {
            return if o.winner == winner && o.points == points { Ok(()) } else { Err(Error::Result) };
        }
        let cube = self.rules.cube().value();
        if !resigned || !points.is_multiple_of(cube) {
            return Err(Error::Result);
        }
        let grade = match points / cube {
            1 => Concession::Single,
            2 => Concession::Gammon,
            3 => Concession::Backgammon,
            _ => return Err(Error::Result),
        };
        self.act(winner.other(), Kind::Resign(grade), word)
    }

    /// The game read to `end`, its players' names cut at `pgn::MAX_TAG` characters and its
    /// error's word at `MAX_WORD`, so a match kept whole grows with its games, not its lines.
    fn finish(mut self, end: usize) -> Game {
        self.game.outcome = self.rules.outcome();
        self.game.len = end - self.game.offset;
        for p in &mut self.game.players {
            cut(p, pgn::MAX_TAG);
        }
        if let Some(Error::Unreadable { word, .. } | Error::Refused { word, .. } | Error::Unsupported(word)) = &mut self.game.error {
            cut(word, MAX_WORD);
        }
        self.game
    }
}

/// `s` cut after `n` characters.
fn cut(s: &mut String, n: usize) {
    if let Some((i, _)) = s.char_indices().nth(n) {
        s.truncate(i);
    }
}

/// The `.mat` text: header lines (`; [Event "…"]`, `N point match`), then each game: a `Game N`
/// line, the players' names and scores, and numbered lines of White's (left) and Black's
/// (right) actions.
fn mat(input: impl BufRead, each: &mut impl FnMut(&Match, Game) -> bool) -> io::Result<Match> {
    let mut m = Match { tags: vec![], length: 0, games: vec![], error: None };
    let mut crawford_rule = true;
    let mut crawford_played = false;
    let mut array = Array::Backgammon;
    let mut game: Option<(Reading, bool)> = None;
    let mut lex = Lexer::new(input);
    let mut raw = vec![];
    loop {
        let start = lex.at as usize;
        if lex.line(&mut raw)? == 0 {
            break;
        }
        let decoded = crate::chess::scan::text(&raw);
        let line = decoded.trim_end().trim_start_matches('\u{feff}');
        let t = line.trim_start();
        // A game's first line.
        if let Some(n) = t.strip_prefix("Game ").and_then(|n| n.trim().parse::<u32>().ok()) {
            if let Some((r, _)) = game.take()
                && !each(&m, r.finish(start))
            {
                return Ok(m);
            }
            if m.error.is_some() {
                return Ok(m);
            }
            let placeholder = Reading::new(n, start, Default::default(), [0, 0], false, array);
            game = Some((placeholder, false));
            continue;
        }
        let Some((r, named)) = &mut game else {
            // The header.
            if let Some(c) = t.strip_prefix([';', '#']) {
                if let Some((k, v)) = pgn::tag_pair(c.trim()) {
                    if k.eq_ignore_ascii_case("Variation") {
                        match Array::named(&v) {
                            Some(a) => array = a,
                            None => {
                                let mut word = v.clone();
                                cut(&mut word, MAX_WORD);
                                m.error = Some(Error::Unsupported(word));
                            }
                        }
                    }
                    if k.eq_ignore_ascii_case("Crawford") {
                        crawford_rule = !v.trim().eq_ignore_ascii_case("Off");
                    }
                    m.add_tag(k, &v);
                }
            } else if let [n, p, w, ..] = t.split_whitespace().collect::<Vec<_>>()[..]
                && p.eq_ignore_ascii_case("point")
                && w.get(..5).is_some_and(|w| w.eq_ignore_ascii_case("match"))
            {
                m.length = n.parse().unwrap_or(0);
            }
            continue;
        };
        if t.is_empty() || r.game.error.is_some() {
            continue;
        }
        if !*named {
            *named = true;
            let Some((players, score)) = score_line(t) else {
                r.game.error = Some(Error::Unreadable { action: 0, word: t.into() });
                continue;
            };
            let l = m.length;
            let crawford = crawford_rule && l > 0 && !crawford_played && ((score[0] + 1 == l) ^ (score[1] + 1 == l));
            crawford_played |= crawford;
            *r = Reading::new(r.game.number, r.game.offset, players, score, crawford, array);
            continue;
        }
        if let Err(e) = mat_line(r, line) {
            r.game.error = Some(e);
        }
    }
    if let Some((r, _)) = game {
        each(&m, r.finish(lex.at as usize));
    }
    Ok(m)
}

/// A game's players and scores: `Anna : 0      Bram : 2`.
fn score_line(t: &str) -> Option<([String; 2], [u16; 2])> {
    let (a, rest) = t.split_once(':')?;
    let rest = rest.trim_start();
    let digits = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    let (b, n1) = rest[digits..].rsplit_once(':')?;
    Some(([a.trim().into(), b.trim().into()], [rest[..digits].parse().ok()?, n1.trim().parse().ok()?]))
}

/// One line of a game: its number (`12)`), then White's entry, Black's or both. An entry on
/// its own is told by its column.
fn mat_line(r: &mut Reading, line: &str) -> Result<(), Error> {
    let cols = expand_tabs(line);
    let mut words: Vec<(usize, &str)> = vec![];
    let mut col = 0;
    for w in cols.split(' ') {
        if !w.is_empty() {
            words.push((col, w));
        }
        col += w.chars().count() + 1;
    }
    // The line's number.
    if words.first().is_some_and(|(_, w)| w.strip_suffix(')').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))) {
        words.remove(0);
    }
    let starts = |w: &str| dice(w).is_some() || ["doubl", "take", "drop", "win", "beaver", "raccoon"].iter().any(|s| w.to_ascii_lowercase().starts_with(s));
    let mut entries: Vec<(usize, Vec<&str>)> = vec![];
    for (col, w) in words {
        match entries.last_mut() {
            Some((_, e)) if !starts(w) => e.push(w),
            None if !starts(w) => {
                return Err(Error::Unreadable { action: r.game.actions.len() as u32 + 1, word: w.into() });
            }
            _ => entries.push((col, vec![w])),
        }
    }
    let sides = match entries.len() {
        0 => return Ok(()),
        1 => [if entries[0].0 >= RIGHT { Side::Black } else { Side::White }; 1].to_vec(),
        2 => vec![Side::White, Side::Black],
        _ => {
            return Err(Error::Unreadable { action: r.game.actions.len() as u32 + 1, word: line.trim().into() });
        }
    };
    for ((_, e), side) in entries.iter().zip(sides) {
        mat_entry(r, side, e)?;
    }
    Ok(())
}

/// The text being built by `expand_tabs`: in the tests, one that counts the characters read back from it.
#[cfg(not(test))]
type Columns = String;
#[cfg(test)]
type Columns = tests::Counted;

/// A line's columns as written, tabs every 8. The column is kept as the text grows, so a line is walked once.
fn expand_tabs(line: &str) -> String {
    let mut cols = Columns::with_capacity(line.len());
    let mut col = 0;
    for c in line.chars() {
        if c == '\t' {
            let n = 8 - col % 8;
            cols.extend(std::iter::repeat_n(' ', n));
            col += n;
        } else {
            cols.push(c);
            col += 1;
        }
    }
    #[allow(clippy::useless_conversion)] // A `String` already, except in the tests.
    cols.into()
}

/// The dice of `52:`.
fn dice(w: &str) -> Option<Roll> {
    match w.as_bytes() {
        [a, b, b':'] => Roll::new(a.wrapping_sub(b'0'), b.wrapping_sub(b'0')),
        _ => None,
    }
}

/// One entry: `52: 13/11 13/8`, `Doubles => 2`, `Takes`, `Drops`, `Wins 2 points`.
fn mat_entry(r: &mut Reading, side: Side, e: &[&str]) -> Result<(), Error> {
    let word = e.join(" ");
    let bad = |r: &Reading| Error::Unreadable { action: r.game.actions.len() as u32 + 1, word: word.clone() };
    let first = e[0].to_ascii_lowercase();
    if let Some(roll) = dice(e[0]) {
        let moves = e[1..].join(" ");
        // Written for a roll that moves nothing, or by some programs before a resignation.
        let none = moves.is_empty() || moves.eq_ignore_ascii_case("cannot move") || moves.starts_with("???");
        let turn = if none { None } else { Some(Turn::parse(&moves).ok_or_else(|| bad(r))?) };
        return r.act(side, Kind::Move { roll, turn }, &word);
    }
    // `Beavers => 4`, `Raccoons => 8`: the double taken and doubled again.
    let again = first.starts_with("beaver") || first.starts_with("raccoon");
    if first.starts_with("doubl") || again {
        // `Doubles => 4`: the cube's value once taken.
        let to = e.get(2).map(|n| n.parse::<u16>());
        let times = if again { 4 } else { 2 };
        if to.is_some_and(|n| n != Ok(r.rules.cube().value().saturating_mul(times))) {
            return Err(bad(r));
        }
        if again && r.rules.cube().offer() != Some(side.other()) {
            return Err(bad(r));
        }
        return r.act(side, Kind::Double, &word);
    }
    if first.starts_with("take") {
        return r.act(side, Kind::Take, &word);
    }
    if first.starts_with("drop") {
        return r.act(side, Kind::Drop, &word);
    }
    // `Wins 2 points [and the match]`.
    let points = e.get(1).and_then(|n| n.parse::<u16>().ok()).ok_or_else(|| bad(r))?;
    r.won(side, points, true, &word)
}

/// An SGF file of backgammon games, one game a tree. Only each tree's main line is read.
fn sgf(input: impl BufRead, each: &mut impl FnMut(&Match, Game) -> bool) -> io::Result<Match> {
    let mut m = Match { tags: vec![], length: 0, games: vec![], error: None };
    let mut lex = Lexer::new(input);
    let (mut depth, mut main, mut number) = (0usize, false, 0u32);
    let mut game: Option<SgfGame> = None;
    while let Some((at, tok)) = lex.sgf(true)? {
        let at = at as usize;
        match tok {
            Sgf::Open if depth == 0 => {
                depth = 1;
                main = true;
                number += 1;
                game = Some(SgfGame { r: Reading::new(number, at, Default::default(), [0, 0], false, Array::Backgammon), result: None, setup: None, dice: None, charset: Default::default() });
            }
            Sgf::Open => depth += 1,
            Sgf::Close if depth == 0 => {}
            Sgf::Close => {
                depth -= 1;
                // The main line ends where its first variation does.
                main = false;
                if depth == 0
                    && let Some(g) = game.take()
                    && !each(&m, g.finish(at + 1))
                {
                    return Ok(m);
                }
            }
            Sgf::Node if main => {
                // A node's set-up is played from before the next node.
                if let Some(g) = &mut game
                    && g.r.game.error.is_none()
                    && g.setup.is_some()
                    && g.flush().is_none()
                {
                    g.r.game.error = Some(Error::Unreadable { action: g.r.game.actions.len() as u32 + 1, word: "set-up".into() });
                }
            }
            Sgf::Prop(name, values) if main => {
                if let Some(g) = &mut game
                    && g.r.game.error.is_none()
                    && let Err(e) = g.prop(&mut m, &name, &values)
                {
                    g.r.game.error = Some(e);
                }
            }
            _ => {}
        }
    }
    if let Some(g) = game {
        each(&m, g.finish(lex.at as usize));
    }
    Ok(m)
}

/// A set-up position and cube, as an SGF node writes it, before it is played from.
struct Setup {
    /// Per side, checkers on its own points 1 to 24 and the bar (25).
    board: [[u8; 26]; 2],
    /// Each side's checkers: 15, or hypergammon's 1 to 3.
    checkers: u8,
    to_move: Side,
    value: u16,
    owner: Option<Option<Side>>,
}

struct SgfGame {
    r: Reading,
    /// `RE`: settled once the moves are read.
    result: Option<String>,
    setup: Option<Setup>,
    /// `DI`: dice thrown and not yet played, for the next move or, with none, for the game's end.
    dice: Option<Roll>,
    /// `CA`, cut at `MAX_WORD` characters, shared with each property's values as they are read.
    charset: Rc<str>,
}

impl SgfGame {
    fn setup(&mut self) -> &mut Setup {
        let (p, c) = (self.r.rules.position(), self.r.rules.cube());
        self.setup.get_or_insert_with(|| {
            let mut board = [[0u8; 26]; 2];
            for side in Side::ALL {
                for n in 1..=24 {
                    let point = p.point(side, n);
                    if point.held_by(side) {
                        board[side.index()][n as usize] = point.count();
                    }
                }
                board[side.index()][25] = p.bar(side);
            }
            Setup { board, checkers: p.checkers(Side::White), to_move: p.to_move(), value: c.value(), owner: c.in_play().then_some(c.owner()) }
        })
    }

    /// A node's set-up, played from.
    fn flush(&mut self) -> Option<()> {
        let s = self.setup.take()?;
        let layout = |side: Side| {
            let b = &s.board[side.index()];
            let points: Vec<(u8, u8)> = (1..=24u8).filter(|&n| b[n as usize] > 0).map(|n| (n, b[n as usize])).collect();
            let on: u16 = b.iter().map(|&c| c as u16).sum();
            (points, b[25], u16::from(s.checkers).checked_sub(on))
        };
        let (w, b) = (layout(Side::White), layout(Side::Black));
        let position = Position::from_parts_of(Layout { points: &w.0, bar: w.1, off: w.2? as u8 }, Layout { points: &b.0, bar: b.1, off: b.2? as u8 }, s.to_move, s.checkers)?;
        let cube = match s.owner {
            None => Cube::out_of_play(),
            Some(owner) => Cube::new(s.value, owner)?,
        };
        self.r.set_up(position, cube);
        Some(())
    }

    fn prop(&mut self, m: &mut Match, name: &str, values: &[Vec<u8>]) -> Result<(), Error> {
        let action = self.r.game.actions.len() as u32 + 1;
        let charset = Rc::clone(&self.charset);
        let v = |i: usize| crate::go::text(values.get(i).map_or(&[][..], |v| v), &charset, true);
        let bad = |word: String| Error::Unreadable { action, word };
        match name {
            "GM" if v(0) != "6" => return Err(Error::Unsupported(format!("GM[{}]", v(0)))),
            "CA" => {
                let mut c = v(0);
                cut(&mut c, MAX_WORD);
                self.charset = c.into();
            }
            "PW" => self.r.game.players[0] = v(0),
            "PB" => self.r.game.players[1] = v(0),
            "EV" | "RO" | "PC" | "DT" if self.r.game.number == 1 => {
                let k = match name {
                    "EV" => "Event",
                    "RO" => "Round",
                    "PC" => "Site",
                    _ => "Date",
                };
                m.add_tag(k.into(), &v(0));
            }
            "MI" => {
                for i in 0..values.len() {
                    let pair = v(i);
                    let (k, n) = pair.split_once(':').unwrap_or((&pair, ""));
                    let n = || n.trim().parse::<u16>().map_err(|_| bad(format!("MI[{pair}]")));
                    match k.trim().to_ascii_lowercase().as_str() {
                        "length" if m.length == 0 => m.length = n()?,
                        "ws" => self.r.game.score[0] = n()?,
                        "bs" => self.r.game.score[1] = n()?,
                        _ => {}
                    }
                }
            }
            "RU" => {
                for rule in v(0).split(':') {
                    match rule.trim().to_ascii_lowercase().as_str() {
                        "crawfordgame" => {
                            self.r.game.crawford = true;
                            self.setup().owner = None;
                        }
                        "nocube" => self.setup().owner = None,
                        "crawford" | "jacoby" | "" => {}
                        r => match Array::named(r) {
                            Some(array) => self.r.play_from(array),
                            None => return Err(Error::Unsupported(rule.trim().into())),
                        },
                    }
                }
            }
            "RE" => self.result = Some(v(0)),
            "PL" => self.setup().to_move = if v(0).starts_with(['B', 'b', '1', 'X', 'x']) { Side::Black } else { Side::White },
            "CV" => self.setup().value = v(0).parse().map_err(|_| bad(format!("CV[{}]", v(0))))?,
            "CO" | "CP" => {
                self.setup().owner = match v(0).as_str() {
                    "c" => Some(None),
                    "w" => Some(Some(Side::White)),
                    "b" => Some(Some(Side::Black)),
                    "n" => None,
                    o => return Err(bad(format!("{name}[{o}]"))),
                }
            }
            "AE" | "AW" | "AB" => {
                for i in 0..values.len() {
                    let p = v(i);
                    let (a, z) = p.split_once(':').unwrap_or((&p, &p));
                    let (Some(a), Some(z)) = (letter(a), letter(z)) else {
                        return Err(bad(format!("{name}[{p}]")));
                    };
                    for l in a.min(z)..=a.max(z) {
                        let s = self.setup();
                        // White's own point, Black's own point, from the letter (`y`: the bar).
                        let (w, b) = if l == 24 { (25, 25) } else { (l as usize + 1, 24 - l as usize) };
                        match name {
                            "AE" => (s.board[0][w], s.board[1][b]) = (0, 0),
                            "AW" => s.board[0][w] = s.board[0][w].saturating_add(1),
                            _ => s.board[1][b] = s.board[1][b].saturating_add(1),
                        }
                    }
                }
            }
            "DI" => {
                let w = v(0);
                let roll = match w.as_bytes() {
                    [a, b] => Roll::new(a.wrapping_sub(b'0'), b.wrapping_sub(b'0')),
                    _ => None,
                };
                self.dice = Some(roll.ok_or_else(|| bad(format!("DI[{w}]")))?);
            }
            "B" | "W" => {
                if self.setup.is_some() && self.flush().is_none() {
                    return Err(bad("set-up".into()));
                }
                let side = if name == "B" { Side::Black } else { Side::White };
                let word = v(0);
                let kind = match word.as_str() {
                    "double" => Kind::Double,
                    "take" => Kind::Take,
                    "drop" => Kind::Drop,
                    w => sgf_move(side, w).ok_or_else(|| bad(word.clone()))?,
                };
                // The dice set before are the ones this move is played with.
                if let Some(dice) = self.dice.take()
                    && !matches!(kind, Kind::Move { roll, .. } if roll == dice)
                {
                    return Err(bad(format!("DI[{dice}]")));
                }
                self.r.act(side, kind, &word)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn finish(mut self, end: usize) -> Game {
        if self.r.game.error.is_none() {
            if self.setup.is_some() && self.flush().is_none() {
                self.r.game.error = Some(Error::Unreadable { action: self.r.game.actions.len() as u32 + 1, word: "set-up".into() });
            } else if let Some(roll) = self.dice.take()
                && let Err(e) = self.r.act(self.r.rules.position().to_move(), Kind::Move { roll, turn: None }, &format!("DI[{roll}]"))
            {
                // The game ends on dice thrown and not played.
                self.r.game.error = Some(e);
            } else if let Some(re) = self.result.take()
                && let Err(e) = sgf_result(&mut self.r, &re)
            {
                self.r.game.error = Some(e);
            }
        }
        self.r.finish(end)
    }
}

/// A point's letter: `a` to `x` are 0 to 23, `y` the bar (24).
fn letter(s: &str) -> Option<u8> {
    match s.trim().as_bytes() {
        [l @ b'a'..=b'y'] => Some(l - b'a'),
        _ => None,
    }
}

/// `31hefe`: the dice, then each checker's from and to. `a` is White's 1-point and Black's
/// 24-point, `y` the bar, `z` off.
fn sgf_move(side: Side, w: &str) -> Option<Kind> {
    let b = w.as_bytes();
    if b.len() < 2 || b.len() % 2 == 1 || b.len() > 10 {
        return None;
    }
    let roll = Roll::new(b[0].wrapping_sub(b'0'), b[1].wrapping_sub(b'0'))?;
    let own = |l: u8| if side == Side::White { l + 1 } else { 24 - l };
    let mut plays = vec![];
    for pair in b[2..].chunks(2) {
        let from = match pair[0] {
            b'y' => Origin::Bar,
            l @ b'a'..=b'x' => Origin::Point(own(l - b'a')),
            _ => return None,
        };
        let to = match pair[1] {
            b'z' => Destination::Off,
            l @ b'a'..=b'x' => Destination::Point(own(l - b'a')),
            _ => return None,
        };
        plays.push(Play::new(from, to));
    }
    Some(Kind::Move { roll, turn: (!plays.is_empty()).then(|| Turn::new(plays)) })
}

/// `RE[W+2]`, `RE[B+6R]`, `RE[W+2Resign]`: the winner and the points, and whether the loser
/// resigned.
fn sgf_result(r: &mut Reading, re: &str) -> Result<(), Error> {
    let (who, rest) = re.trim().split_once('+').ok_or(Error::Result)?;
    let winner = match who {
        "W" => Side::White,
        "B" => Side::Black,
        _ => return Err(Error::Result),
    };
    let digits = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    let points = rest[..digits].parse().map_err(|_| Error::Result)?;
    r.won(winner, points, rest[digits..].starts_with('R'), re)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rules_backgammon::WinReason;

    const MAT: &str = include_str!("backgammon-test/club.mat");
    const SGF: &str = include_str!("backgammon-test/club.sgf");

    fn roll(a: u8, b: u8) -> Roll {
        Roll::new(a, b).unwrap()
    }

    /// White's and Black's checkers on their own points, high to low, then bar and off.
    fn sides(p: &Position) -> [String; 2] {
        Side::ALL.map(|side| {
            let mut s: Vec<String> =
                (1..=24u8).rev().filter(|&n| p.point(side, n).held_by(side)).map(|n| format!("{n}:{}", p.point(side, n).count())).collect();
            s.push(format!("bar:{} off:{}", p.bar(side), p.off(side)));
            s.join(" ")
        })
    }

    fn outcome(g: &Game) -> Option<(Side, WinReason, u16)> {
        g.outcome.map(|o| (o.winner, o.reason, o.points))
    }

    thread_local! {
        /// Characters read back from a `Counted` text: the work of finding each tab's column.
        static READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    /// `expand_tabs`'s text in the tests: a `String` that counts every character read back from it.
    pub(super) struct Counted(String);

    impl Counted {
        pub(super) fn with_capacity(n: usize) -> Self {
            Counted(String::with_capacity(n))
        }
        pub(super) fn push(&mut self, c: char) {
            self.0.push(c);
        }
        #[allow(dead_code)] // Kept so the old, recounting line still builds when put back to prove the test.
        pub(super) fn push_str(&mut self, s: &str) {
            self.0.push_str(s);
        }
        #[allow(dead_code)]
        pub(super) fn chars(&self) -> impl Iterator<Item = char> + '_ {
            self.0.chars().inspect(|_| READ.with(|r| r.set(r.get() + 1)))
        }
    }

    impl Extend<char> for Counted {
        fn extend<I: IntoIterator<Item = char>>(&mut self, it: I) {
            self.0.extend(it);
        }
    }

    impl From<Counted> for String {
        fn from(c: Counted) -> String {
            c.0
        }
    }

    #[test]
    fn many_tabs_on_a_line_are_read_in_one_pass() {
        let tabs = 20_000;
        let text = format!(" Game 1\n A : 0   B : 0\n 1) {}x\n", "\t".repeat(tabs));
        READ.with(|r| r.set(0));
        let m = parse(&text);
        let read = READ.with(|r| r.get());
        assert!(matches!(m.games[0].error, Some(Error::Unreadable { ref word, .. }) if word == "x"));
        // Rereading the text for each tab's column reads about 8 × tabs² / 2 characters.
        assert!(read <= tabs + 5, "{read} characters read back for a line of {} characters", tabs + 5);
        assert_eq!(expand_tabs("1)\tab\tc\t\td"), "1)      ab      c               d");
    }

    #[test]
    fn a_match_file_read() {
        let m = parse(MAT);
        assert_eq!((m.length, m.tag("Event"), m.tag("Site"), m.error.clone()), (3, Some("Winter cup"), Some("Club night"), None));
        let g: Vec<_> = m.games.iter().map(|g| (g.number, g.players.clone(), g.score, g.crawford, g.actions.len(), g.result(), g.error.clone())).collect();
        let names = || ["Anna".to_string(), "Bram".to_string()];
        assert_eq!(g, [(1, names(), [0, 0], false, 10, "1-0", None), (2, names(), [2, 0], true, 5, "0-1", None), (3, names(), [2, 1], false, 5, "*", None),]);
        // Each game's text runs from its `Game` line to the next.
        assert!(MAT[m.games[1].offset..].starts_with(" Game 2\n"));
        assert_eq!(m.games[0].offset + m.games[0].len, m.games[1].offset);
        assert_eq!(m.games[2].offset + m.games[2].len, MAT.len());
    }

    #[test]
    fn the_first_game_checked_by_hand() {
        let g = &parse(MAT).games[0];
        let a = &g.actions;
        assert_eq!((g.start, g.cube), (Position::starting_with(Side::White), Cube::centred()));
        assert_eq!((a[0].side, &a[0].kind), (Side::White, &Kind::Move { roll: roll(3, 1), turn: Turn::parse("8/5 6/5") }));
        assert_eq!(sides(&a[1].after)[1], "24:2 13:5 8:2 6:4 4:2 bar:0 off:0");
        // 24/14 is one checker's 6 and 4, played as two.
        let Kind::Move { turn: Some(t), .. } = &a[2].kind else { panic!("{:?}", a[2]) };
        assert_eq!(t.plays().len(), 2);
        // Bram doubles, Anna takes and owns the cube at 2.
        assert_eq!((a[3].side, &a[3].kind, a[4].side, &a[4].kind), (Side::Black, &Kind::Double, Side::White, &Kind::Take));
        assert_eq!((a[4].cube.value(), a[4].cube.owner()), (2, Some(Side::White)));
        // 13/11* sends Anna's blot to the bar; 25/22 brings it back.
        assert_eq!((a[5].after.bar(Side::White), a[6].after.bar(Side::White)), (1, 0));
        // 13/7(2) with 3-3: two checkers, each two threes.
        assert_eq!(sides(&a[7].after)[1], "24:2 13:1 11:1 8:3 7:2 6:4 4:2 bar:0 off:0");
        // Anna redoubles to 4, Bram drops: Anna wins the 2 the cube stood at.
        assert_eq!((a[8].side, &a[8].kind, a[9].side, &a[9].kind), (Side::White, &Kind::Double, Side::Black, &Kind::Drop));
        assert_eq!(outcome(g), Some((Side::White, WinReason::DoubleDeclined, 2)));
    }

    #[test]
    fn the_crawford_game_and_a_resignation() {
        let m = parse(MAT);
        let g = &m.games[1];
        // Bram threw first: the opening array with Black to move.
        assert_eq!((g.start.to_move(), g.cube.in_play(), g.actions[0].side), (Side::Black, false, Side::Black));
        // Anna threw 5-2, did not play it, and resigned a single game.
        assert_eq!(g.actions[3].kind, Kind::Move { roll: roll(5, 2), turn: None });
        assert_eq!((g.actions[4].side, &g.actions[4].kind), (Side::White, &Kind::Resign(Concession::Single)));
        assert_eq!(outcome(g), Some((Side::Black, WinReason::Resignation(Concession::Single), 1)));
        // After the Crawford game the cube is back, and the game not finished has no result.
        let g = &m.games[2];
        assert_eq!((g.crawford, g.cube.in_play(), g.outcome), (false, true, None));
        assert_eq!((g.actions[2].cube.value(), g.actions[2].cube.owner()), (2, Some(Side::White)));
    }

    #[test]
    fn an_sgf_match_read() {
        let m = parse(SGF);
        assert_eq!((m.length, m.tag("Event"), m.tag("Date"), m.games.len()), (5, Some("Winter cup"), Some("2026-12-11"), 2));
        let g = &m.games[0];
        assert_eq!((g.error.clone(), g.players.clone(), g.score), (None, ["Anna".to_string(), "Bram".to_string()], [0, 0]));
        // The main line only: its first variation, not the second.
        let kinds: Vec<_> = g.actions.iter().map(|a| (a.side, a.kind.clone())).collect();
        assert_eq!(kinds.len(), 7);
        assert_eq!(kinds[0], (Side::White, Kind::Move { roll: roll(3, 1), turn: Turn::parse("8/5 6/5") }));
        assert_eq!(kinds[1], (Side::Black, Kind::Move { roll: roll(4, 2), turn: Turn::parse("8/4 6/4") }));
        assert_eq!(kinds[4], (Side::White, Kind::Move { roll: roll(6, 4), turn: Turn::parse("24/18 18/14") }));
        assert_eq!((g.actions[5].cube.value(), g.actions[5].cube.offer()), (2, Some(Side::Black)));
        assert_eq!(outcome(g), Some((Side::Black, WinReason::DoubleDeclined, 2)));
        assert_eq!(&SGF[g.offset..g.offset + g.len].chars().last(), &Some(')'));
    }

    #[test]
    fn an_sgf_position_set_up_a_dance_and_a_gammon() {
        let g = &parse(SGF).games[1];
        assert_eq!(g.error, None);
        assert_eq!(sides(&g.start), ["2:2 1:2 bar:0 off:11", "6:14 bar:1 off:0"]);
        assert_eq!((g.start.to_move(), g.cube.value(), g.cube.owner()), (Side::Black, 2, Some(Side::Black)));
        // 2-1 cannot enter against White's 1 and 2 points: a pass.
        assert_eq!(g.actions[0].kind, Kind::Move { roll: roll(2, 1), turn: Some(Turn::pass()) });
        // bar/19 19/14: in with the six, on with the five.
        assert_eq!(sides(&g.actions[2].after)[1], "14:1 6:14 bar:0 off:0");
        assert_eq!(outcome(g), Some((Side::White, WinReason::Gammon, 4)));
    }

    fn game(moves: &str) -> Game {
        let text = format!(" 5 point match\n\n Game 1\n Anna : 0                       Bram : 0\n{moves}");
        parse(&text).games.remove(0)
    }

    #[test]
    fn what_the_rules_refuse_stops_the_game() {
        let refused = |action, word: &str, why| Some(Error::Refused { action, word: word.into(), why });
        // 13/8 is no 3-1.
        let g = game("  1) 31: 13/8\n");
        assert_eq!((g.error, g.actions.len()), (refused(1, "31: 13/8", PlayError::NotLegal), 0));
        // A double before the opening roll, and the opening roll a double.
        assert_eq!(game("  1)  Doubles => 2\n").error, refused(1, "Doubles => 2", PlayError::BeforeOpening));
        assert_eq!(game("  1) 33: 8/5(2)\n").error, refused(1, "33: 8/5(2)", PlayError::OpeningDouble));
        // A take with nothing doubled; the cube doubled to the wrong value.
        assert_eq!(game("  1) 31: 8/5 6/5                    Takes\n").error, refused(2, "Takes", PlayError::Cube(rules_backgammon::CubeError::NoOffer)));
        let unreadable = |action, word: &str| Some(Error::Unreadable { action, word: word.into() });
        assert_eq!(game("  1) 31: 8/5 6/5                    Doubles => 4\n").error, unreadable(2, "Doubles => 4"));
        assert_eq!(game("  1) 31: 8/x 6/5\n").error, unreadable(1, "31: 8/x 6/5"));
        assert_eq!(game("  1) Hello\n").error, unreadable(1, "Hello"));
        // A beaver is a take and a double by the player doubled, a raccoon the same by the doubler;
        // either is refused anywhere else, and at the wrong value.
        let g = game("  1) 31: 8/5 6/5                    42: 8/4 6/4\n  2)  Doubles => 2                     Beavers => 4\n  3)  Raccoons => 8                    Takes\n");
        let kinds: Vec<_> = g.actions.iter().map(|a| (a.side, a.kind.clone())).collect();
        let (w, b) = (Side::White, Side::Black);
        assert_eq!(kinds[2..], [(w, Kind::Double), (b, Kind::Take), (b, Kind::Double), (w, Kind::Take), (w, Kind::Double), (b, Kind::Take)]);
        assert_eq!((g.error, g.actions[7].cube.value(), g.actions[7].cube.owner()), (None, 8, Some(w)));
        assert_eq!(game("  1) 31: 8/5 6/5                    Beavers => 4\n").error, unreadable(2, "Beavers => 4"));
        assert_eq!(game("  1) 31: 8/5 6/5                    Doubles => 2\n  2)                                  Beavers => 8\n").error, unreadable(3, "Beavers => 8"));
        let g = game("  1) 31: 8/5 6/5                    42: 8/4 6/4\n  2)  Doubles => 2                     Beavers => 4\n  3)  Drops\n");
        assert_eq!(g.error, refused(6, "Drops", PlayError::Cube(rules_backgammon::CubeError::MustTake)));
        // A result that is not the board's: the drop is worth the cube before the double.
        let g = game("  1) 31: 8/5 6/5                    Doubles => 2\n  2)  Drops\n                                  Wins 2 points\n");
        assert_eq!(g.error, Some(Error::Result));
        assert_eq!(game("  1) 31: 8/5 6/5\n      Wins 5 points\n").error, Some(Error::Result));
        // The Crawford game has no cube.
        let text = " 3 point match\n\n Game 1\n A : 2   B : 0\n  1) 31: 8/5 6/5                    Doubles => 2\n";
        assert_eq!(parse(text).games[0].error, refused(2, "Doubles => 2", PlayError::Cube(rules_backgammon::CubeError::OutOfPlay)));
        // A variant the rules do not play.
        assert_eq!(parse("; [Variation \"Acey-deucey\"]\n 1 point match\n Game 1\n").error, Some(Error::Unsupported("Acey-deucey".into())));
    }

    /// Nackgammon and hypergammon games start from their own arrays, from the `.mat`
    /// `Variation` tag or the SGF `RU`; the first mover's is the array with them to move.
    #[test]
    fn nackgammon_and_hypergammon_start_from_their_arrays() {
        let text = "; [Variation \"NackGammon\"]\n 0 point match\n\n Game 1\n A : 0   B : 0\n  1)                                  31: 8/5 6/5\n";
        let m = parse(text);
        let g = &m.games[0];
        assert_eq!((m.error.as_ref(), g.error.as_ref(), g.start), (None, None, Position::nackgammon_with(Side::Black)));
        let sgf = |ru: &str| parse(&format!("(;GM[6]RU[{ru}];W[21xvwv])")).games.remove(0);
        let g = sgf("Hypergammon2");
        assert_eq!((g.start, g.error, g.actions.len()), (Position::hypergammon_with(Side::White, 2).unwrap(), None, 1));
        assert_eq!(sgf("Hypergammon").start, Position::hypergammon_with(Side::White, 3).unwrap());
        assert_eq!(sgf("Hypergammon4").error, Some(Error::Unsupported("Hypergammon4".into())));
        let g = parse("(;GM[6]RU[Nackgammon];W[31hefe])").games.remove(0);
        assert_eq!((g.start, g.error), (Position::nackgammon_with(Side::White), None));
        // A money game of hypergammon with a beaver, as the docs' picture shows it.
        let g = parse(include_str!("backgammon-test/hypergammon.sgf")).games.remove(0);
        assert_eq!((g.error, g.actions.len(), g.start.checkers(Side::Black)), (None, 10, 3));
        assert_eq!((g.actions[8].cube.value(), g.actions[8].cube.owner()), (4, Some(Side::Black)));
    }

    /// SGF's `DI` sets the dice of the next move, or, at the game's end, dice thrown and not
    /// played; a beaver is a second `double` in a row.
    #[test]
    fn sgf_dice_and_a_beaver() {
        let one = |s: &str| parse(s).games.remove(0);
        let g = one("(;GM[6]DI[31];W[31hefe])");
        assert_eq!((g.error, g.actions.len()), (None, 1));
        assert_eq!(one("(;GM[6]DI[42];W[31hefe])").error, Some(Error::Unreadable { action: 1, word: "DI[4-2]".into() }));
        let g = one("(;GM[6];W[31hefe];DI[42])");
        assert_eq!((g.error, g.actions.last().map(|a| (a.side, a.kind.clone()))), (None, Some((Side::Black, Kind::Move { roll: roll(4, 2), turn: None }))));
        let g = one("(;GM[6];W[31hefe];B[42qusu];W[double];B[double];W[take])");
        assert_eq!(g.error, None);
        let last = g.actions.last().unwrap();
        assert_eq!((g.actions.len(), last.cube.value(), last.cube.owner()), (6, 4, Some(Side::Black)));
    }

    #[test]
    fn what_an_sgf_file_has_that_the_rules_refuse() {
        let one = |s: &str| parse(s).games.remove(0).error;
        assert_eq!(one("(;GM[1];B[dd])"), Some(Error::Unsupported("GM[1]".into())));
        assert_eq!(one("(;GM[6]RU[Tapa])"), Some(Error::Unsupported("Tapa".into())));
        assert_eq!(one("(;GM[6];W[31hefe];W[42qusu])"), Some(Error::Refused { action: 2, word: "42qusu".into(), why: PlayError::NotYourTurn }));
        assert_eq!(one("(;GM[6];W[31hefq])"), Some(Error::Refused { action: 1, word: "31hefq".into(), why: PlayError::NotLegal }));
        assert_eq!(one("(;GM[6];W[71hefe])"), Some(Error::Unreadable { action: 1, word: "71hefe".into() }));
        assert_eq!(one("(;GM[6]RE[W+1];W[31hefe])"), Some(Error::Result));
        assert_eq!(one("(;GM[6]RE[W+1R];W[31hefe])"), None);
        // Sixteen checkers.
        assert_eq!(one("(;GM[6];AW[a];W[31hefe])"), Some(Error::Unreadable { action: 1, word: "set-up".into() }));
        assert!(is_sgf(SGF.as_bytes()) && !is_sgf(b"(;GM[1]SZ[19];B[dd])") && !is_sgf(b"; [Site]"));
    }

    #[test]
    fn whatever_the_text() {
        for t in [
            "",
            "(",
            ")",
            "((;",
            "(;GM[6]AE[a:z])",
            "(;GM[6]AW[y:a])",
            "(;GM[6]CV[3])",
            "(;GM[6]CV[x])",
            "(;GM[6]CO[q])",
            "(;GM[6]MI[length:x])",
            "(;GM[6];W[])",
            "(;GM[6];W[3])",
            "(;GM[6];W[31yzyzyzyz])",
            "(;GM[6];W[31\u{e9}])",
            "(;GM[6]RE[+])",
            "(;GM[6]RE[W+99999999R])",
            " Game 1",
            " Game 1\n:",
            " Game 1\n A : 1 B : 99999",
            " 1 point match\n Game 1\n A : 0 B : 0\n\t\t\t52: 8/2\n",
            " Game 0\n a : 0 b : 0\n 1) 1) 1)\n",
            " Game 1\n A : 0 B : 0\n  1) 31: 8/5 6/5 Wins Wins Wins\n",
            " Game 1\n A : 0 B : 0\n  1) 31: 8/5 6/5 Wins 0\n",
            " Game 1\n A : 0 B : 0\n  1) Doubles =>\n",
        ] {
            let _ = parse(t);
        }
        // Both sides on the bar against a closed board: every throw a pass, without end.
        let shut = "(;GM[6]PL[W]AE[a:y]AW[y][a][a][a][b][b][b][c][c][d][d][e][e][f][f]AB[y][x][x][x][w][w][w][v][v][u][u][t][t][s][s]";
        let g = parse(&format!("{shut}{})", ";W[21];B[21]".repeat(MAX_ACTIONS))).games.remove(0);
        assert_eq!((g.error, g.actions.len()), (Some(Error::TooLong), MAX_ACTIONS));
        assert_eq!(g.actions[1].kind, Kind::Move { roll: roll(2, 1), turn: Some(Turn::pass()) });
        let many = " Game 1\n".repeat(MAX_GAMES + 5);
        assert_eq!(parse(&many).games.len(), MAX_GAMES);
    }

    #[test]
    fn the_games_pass_lists_a_match() {
        use crate::chess::{Format, scan};
        use std::sync::atomic::AtomicBool;
        for (text, players) in [(MAT, 3), (SGF, 2)] {
            let mut heads = vec![];
            scan::scan(text.as_bytes(), &AtomicBool::new(false), Format::Backgammon, true, true, |h| {
                heads.push((h.tag(scan::WHITE).to_string(), h.tag(scan::RESULT).to_string(), h.opening().1, h.plies, scan::text(&h.text).into_owned()));
                true
            })
            .unwrap();
            assert_eq!(heads.len(), players);
            assert_eq!((heads[0].0.as_str(), heads[1].1.as_str()), ("Anna", if players == 3 { "0-1" } else { "1-0" }));
            assert_eq!(heads[0].2, if players == 3 { "3" } else { "5" });
            assert!(heads[0].4.trim_start().starts_with(if players == 3 { "Game 1" } else { "(;FF[4]" }));
        }
        // A Windows-1252 name: offsets are still the file's bytes.
        let latin = MAT.replace("Bram", "Bj\u{f6}rn");
        let bytes: Vec<u8> = latin.chars().map(|c| c as u32 as u8).collect();
        let mut offsets = vec![];
        scan::scan(&bytes[..], &AtomicBool::new(false), Format::Backgammon, false, true, |h| {
            offsets.push((h.offset, h.len, h.tag(scan::BLACK).to_string()));
            true
        })
        .unwrap();
        assert_eq!(offsets[2].0 + offsets[2].1, bytes.len() as u64);
        assert_eq!(offsets[1].2, "Bj\u{f6}rn");
    }

    /// A game keeps its players' names and its error's word cut short, however long the line.
    #[test]
    fn a_game_keeps_its_names_and_error_short() {
        let long = "n".repeat(1_000_000);
        let bad = "x".repeat(1 << 20);
        for text in [format!(" 0 point match\n\n Game 1\n {long} : 0   B : 0\n  1) 31: 8/5 6/5 {bad}\n"), format!("(;FF[4]GM[6]PW[{long}]PB[B];W[{bad}])")] {
            let g = &parse(&text).games[0];
            assert_eq!(g.players[0].len(), pgn::MAX_TAG, "{}", &text[..20]);
            let word = match &g.error {
                Some(Error::Unreadable { word, .. } | Error::Refused { word, .. }) => word.len(),
                e => panic!("{e:?}"),
            };
            assert!(word <= MAX_WORD, "{word}");
        }
    }

    /// A match's own error keeps its word cut at `MAX_WORD`, as a game's does (#790).
    #[test]
    fn a_match_keeps_its_error_short() {
        let m = parse(&format!("; [Variation \"{}\"]\n 1 point match\n Game 1\n", "v".repeat(1 << 20)));
        match &m.error {
            Some(Error::Unsupported(word)) => assert_eq!(word.len(), MAX_WORD),
            e => panic!("{e:?}"),
        }
    }

    /// An SGF game keeps its `CA` charset at most `MAX_WORD` characters long, so a huge `CA`
    /// costs nothing in the properties read after it (#789).
    #[test]
    fn an_sgf_game_keeps_its_charset_short() {
        let mut g = SgfGame { r: Reading::new(1, 0, Default::default(), [0, 0], false, Array::Backgammon), result: None, setup: None, dice: None, charset: Default::default() };
        let mut m = Match { tags: vec![], length: 0, games: vec![], error: None };
        g.prop(&mut m, "CA", &[vec![b'u'; 64 << 10]]).unwrap();
        assert_eq!(g.charset.len(), MAX_WORD);
        g.prop(&mut m, "PW", &[b"Anna".to_vec()]).unwrap();
        assert_eq!(g.r.game.players[0], "Anna");
    }

    /// A header of endless tags keeps `MAX_TAGS` of them, and its games are still read.
    #[test]
    fn a_match_keeps_at_most_max_tags() {
        let header = "; [Xx \"y\"]\n".repeat(2_000_000);
        let m = parse(&format!("{header} 0 point match\n\n Game 1\n A : 0   B : 0\n  1) 31: 8/5 6/5                    42: 8/4 6/4\n"));
        assert_eq!((m.tags.len(), m.games.len(), m.games[0].actions.len()), (MAX_TAGS, 1, 2));
        let sgf = format!("(;FF[4]GM[6]{}PW[A]PB[B])", "EV[x]".repeat(2_000_000));
        assert_eq!(parse(&sgf).tags.len(), MAX_TAGS);
    }

    /// A match is listed to its end, past `MAX_GAME` bytes and past `MAX_GAMES` games, each game
    /// from its own bytes (#775).
    #[test]
    fn the_games_pass_lists_a_long_match_to_its_end() {
        use crate::chess::{Format, scan};
        use std::sync::atomic::AtomicBool;
        let turn = "  1) 31: 8/5 6/5                    42: 8/4 6/4\n";
        let game = |n: usize, turns: usize| format!(" Game {n}\n Anna : 0                       Bram : 0\n{}      Wins 1 point\n\n", turn.repeat(turns));
        // Game 4 is longer than the most kept of a game's bytes and what follows it.
        let text = format!(" 0 point match\n\n{}{}{}{}{}", game(1, 1), game(2, 360_000), game(3, 1), game(4, 740_000), game(5, 1));
        let mut heads = vec![];
        scan::scan(text.as_bytes(), &AtomicBool::new(false), Format::Backgammon, true, true, |h| {
            heads.push((h.offset, h.len, h.plies, h.tag(scan::RESULT).to_string(), h.text.len()));
            true
        })
        .unwrap();
        assert_eq!(heads.len(), 5);
        let (offset, len, plies, result, kept) = heads[2].clone();
        assert!(offset > scan::MAX_GAME as u64 && text[offset as usize..].starts_with(" Game 3\n"), "{offset}");
        assert_eq!((len, plies, result, kept), (game(3, 1).len() as u64, heads[0].2, heads[0].3.clone(), game(3, 1).len()));
        assert!(heads[1].1 > scan::MAX_GAME as u64 && heads[1].4 == scan::MAX_GAME as usize, "{:?}", heads[1]);
        assert!(heads[3].1 > 2 * scan::MAX_GAME as u64 && heads[3].4 == scan::MAX_GAME as usize, "{:?}", heads[3]);
        assert_eq!((heads[4].1, heads[4].4), (game(5, 1).len() as u64, game(5, 1).len()));
        // Every game, past the most `parse` keeps.
        let many: String = (1..=MAX_GAMES + 1).map(|n| game(n, 1)).collect();
        let mut n = 0;
        scan::scan(many.as_bytes(), &AtomicBool::new(false), Format::Backgammon, true, false, |_| {
            n += 1;
            true
        })
        .unwrap();
        assert_eq!(n, MAX_GAMES + 1);
    }
}
