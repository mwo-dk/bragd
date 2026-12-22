//! Tafl games in OpenTafl's game records (`.otg`): tag pairs, the rules tag (OpenTafl Notation's
//! rules string: board size, which rules apply, the starting position), then the turns. Each move
//! is played by `rules_tafl`, under the ruleset the rules tag describes: one of its own, or the one
//! of the board's size with the tag's escape, king, shieldwall, exit fort and encirclement in
//! place of its own. A rules tag that asks for more is reported, not guessed. The format is in
//! this crate's README.
//!
//! ```text
//! [attackers:Anna]
//! [defenders:Bram]
//! [result:-1]
//! [rules:dim:7 start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/]
//!
//! 1. b4-b6 e4-e6
//! 2. f4-f6xe6 c4-c6
//! ```

use rules_tafl::{Escape, KingCapture, Move, MoveError, Outcome, Position, Ruleset, Shieldwall, Side, Square};

/// A game read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    /// The game's tags in the file's order, the rules tag too: `[attackers:Anna]` is
    /// `("attackers", "Anna")`.
    pub tags: Vec<(String, String)>,
    /// The ruleset the rules tag describes; `None` when it describes none (`error` says what). Its
    /// `key` is that of `rules_tafl`'s ruleset of the board's size, from which it may differ in
    /// the choices the tag makes.
    pub rules: Option<Ruleset>,
    /// The rules tag's starting position, or the `position` tag's, with the side that moves first.
    pub start: Option<Position>,
    /// The moves of the main line read, up to `error`'s.
    pub plies: Vec<Ply>,
    /// The side that resigned (`---`).
    pub resigned: Option<Side>,
    /// How the game ended on the board, when it did.
    pub outcome: Option<Outcome>,
    /// Why the game was not read to its end.
    pub error: Option<Error>,
}

impl Game {
    pub fn tag(&self, name: &str) -> Option<&str> {
        self.tags.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    /// `1-0` (the attackers won), `0-1` (the defenders), `1/2-1/2` or `*`, as `winner` and the
    /// `result` tag have it.
    pub fn result(&self) -> &'static str {
        match self.winner() {
            Some(Side::Attackers) => "1-0",
            Some(Side::Defenders) => "0-1",
            None if self.outcome.is_some_and(|o| o.winner().is_none()) || self.tag("result").map(str::trim) == Some("0") => "1/2-1/2",
            None => "*",
        }
    }

    /// The winner: on the board, else the side that did not resign, else the `result` tag's
    /// (`1` the attackers, `-1` the defenders).
    pub fn winner(&self) -> Option<Side> {
        match (self.outcome, self.resigned) {
            (Some(o), _) => o.winner(),
            (None, Some(side)) => Some(side.other()),
            (None, None) => match self.tag("result").map(str::trim) {
                Some("1") => Some(Side::Attackers),
                Some("-1") => Some(Side::Defenders),
                _ => None,
            },
        }
    }
}

/// One move, and the board after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ply {
    /// Who moved.
    pub side: Side,
    pub mv: Move,
    /// The pieces it captured, as the rules take them.
    pub captured: Vec<Square>,
    /// The position after it: what stands on each square (`Position::piece_at`) and the side to
    /// move.
    pub after: Position,
}

/// Why a game was not read to its end. `ply` counts the main line's moves from 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// No rules tag, or one that is not an OpenTafl rules string.
    NoRules,
    /// The rules tag asks for what `rules_tafl` cannot play: the entry named (`ks:c`, `ber:c`, a
    /// piece other than a soldier or the king, a board other than 7, 9 or 11 squares).
    Unsupported(String),
    /// The word is not what the record has there.
    Unreadable { ply: u32, word: String },
    /// The rules refuse the move.
    Refused { ply: u32, word: String, why: MoveError },
    /// The captures written are not the ones the rules take.
    Captures { ply: u32, word: String },
    /// The `result` tag differs from the board's winner, or from a resignation.
    Result,
}

/// A game record's text (`.otg`), read and played out. Any text is read without a panic; what
/// cannot be read stops the game with `error`.
pub fn parse(text: &str) -> Game {
    let mut g = Game { tags: vec![], rules: None, start: None, plies: vec![], resigned: None, outcome: None, error: None };
    let (tags, words) = split(text);
    g.tags = tags;
    g.error = read(&mut g, &words).err();
    g
}

/// The tags (`[name:value]` blocks before the first turn) and the words after them, comments
/// (`[...]` blocks after the first turn) left out.
fn split(text: &str) -> (Vec<(String, String)>, Vec<&str>) {
    let (mut tags, mut words) = (vec![], vec![]);
    let mut rest = text.trim_start_matches('\u{feff}');
    loop {
        rest = rest.trim_start();
        if let Some(block) = rest.strip_prefix('[') {
            // A block runs to its `]`, over lines if it must: OpenTafl writes long comments so.
            let end = block.find(']').unwrap_or(block.len());
            if words.is_empty()
                && let Some((k, v)) = block[..end].split_once(':')
            {
                tags.push((k.trim().to_string(), v.trim().to_string()));
            }
            rest = block.get(end + 1..).unwrap_or("");
            continue;
        }
        let end = rest.find(|c: char| c.is_whitespace() || c == '[').unwrap_or(rest.len());
        if end == 0 {
            return (tags, words);
        }
        words.push(&rest[..end]);
        rest = &rest[end..];
    }
}

fn read(g: &mut Game, words: &[&str]) -> Result<(), Error> {
    let rules_text = g.tag("rules").ok_or(Error::NoRules)?.to_string();
    let (rules, mut start) = rules(&rules_text)?;
    if let Some(p) = g.tag("position") {
        start = position(p.trim(), rules.size, start.to_move()).ok_or_else(|| Error::Unsupported(format!("position:{p}")))?;
    }
    (g.rules, g.start) = (Some(rules), Some(start));
    let mut game = rules_tafl::Game::from_position(rules, start);
    // The main line: words after a turn number of digits only (`12.`); a variation's
    // (`2a.1.1a.`) are skipped to the next main-line turn.
    let mut main = false;
    for &w in words {
        if let Some(n) = w.strip_suffix('.').filter(|n| n.starts_with(|c: char| c.is_ascii_digit())) {
            main = n.bytes().all(|b| b.is_ascii_digit());
            continue;
        }
        if !main || w.chars().all(|c| c == '.') {
            continue;
        }
        let ply = g.plies.len() as u32 + 1;
        if g.resigned.is_some() {
            return Err(Error::Unreadable { ply, word: w.into() });
        }
        if w == "---" {
            g.resigned = Some(game.position().to_move());
            continue;
        }
        let (mv, captures) = otn_move(w).ok_or_else(|| Error::Unreadable { ply, word: w.into() })?;
        let before = *game.position();
        game.play(mv).map_err(|why| Error::Refused { ply, word: w.into(), why })?;
        let after = *game.position();
        let captured: Vec<Square> = before.occupied().filter(|&s| s != mv.from && !after.occupied().contains(s)).collect();
        if !captures.is_empty() && !same(&captured, &captures) {
            return Err(Error::Captures { ply, word: w.into() });
        }
        g.plies.push(Ply { side: before.to_move(), mv, captured, after });
    }
    g.outcome = game.outcome();
    let said = match g.tag("result").map(str::trim) {
        Some("1") => Some(Some(Side::Attackers)),
        Some("-1") => Some(Some(Side::Defenders)),
        Some("0") => Some(None),
        _ => return Ok(()),
    };
    let board = match (g.outcome, g.resigned) {
        (Some(o), _) => Some(o.winner()),
        (None, Some(side)) => Some(Some(side.other())),
        // Not over on the board: by time, by agreement or by a resignation not written.
        (None, None) => None,
    };
    if board.is_some_and(|b| Some(b) != said) {
        return Err(Error::Result);
    }
    Ok(())
}

fn same(a: &[Square], b: &[Square]) -> bool {
    let (mut a, mut b) = (a.to_vec(), b.to_vec());
    a.sort_by_key(|s| s.index());
    b.sort_by_key(|s| s.index());
    a == b
}

/// An OTN move: `e5-e8`, `Ke5-e1-`, `e5-e8xe9/f8`, `e3-e4++`. The piece letter, the info
/// symbols (`+`, `-`, `++`, `--`) and captured pieces' letters are read and left: the rules know
/// them. Berserk moves (`^`, `=`) are none of `rules_tafl`'s, so are not read.
fn otn_move(w: &str) -> Option<(Move, Vec<Square>)> {
    if !w.is_ascii() {
        return None;
    }
    let (from, rest) = square(unpiece(w))?;
    let (to, rest) = square(rest.strip_prefix('-')?)?;
    let rest = rest.trim_end_matches(['+', '-']);
    let mut captures = vec![];
    if let Some(list) = rest.strip_prefix('x') {
        for c in list.split('/') {
            captures.push(Square::parse(unpiece(c))?);
        }
    } else if !rest.is_empty() {
        return None;
    }
    Some((Move::new(from, to), captures))
}

/// `w` without the piece letter before its square (`Ke5` is `e5`): two letters in a row.
fn unpiece(w: &str) -> &str {
    match w.as_bytes() {
        [a, b, ..] if a.is_ascii_alphabetic() && b.is_ascii_alphabetic() => &w[1..],
        _ => w,
    }
}

/// A square at the start of `w` (`e5`, `k11`), and the rest.
fn square(w: &str) -> Option<(Square, &str)> {
    let digits = w.get(1..)?.find(|c: char| !c.is_ascii_digit()).map_or(w.len(), |i| i + 1);
    Some((Square::parse(&w[..digits])?, &w[digits..]))
}

/// The ruleset and starting position an OTN rules string describes: `dim:11 sw:s efe:y start:/…/`.
fn rules(text: &str) -> Result<(Ruleset, Position), Error> {
    let unsupported = |e: &str| Error::Unsupported(e.to_string());
    let mut dim = None;
    let (mut esc, mut ks, mut ka, mut sw, mut efe, mut surf, mut atkf) = ("c", "s", "y", "n", "n", "y", "y");
    // Which pieces the throne is hostile to empty, and always; which may pass it.
    let (mut cenhe, mut cenh, mut cenp) = ("tcnkmTCNKM", "tcnkm", "tcnkmTCNKM");
    let mut start = None;
    for entry in text.split_whitespace() {
        let (k, v) = entry.split_once(':').ok_or(Error::NoRules)?;
        // A piece list as it bears on Bragd's pieces: soldiers of each side and the king.
        let pieces = |v: &str| ['t', 'T', 'K'].map(|p| v.contains(p));
        let default_list = |default: &str| if pieces(v) == pieces(default) { Ok(()) } else { Err(unsupported(entry)) };
        match k {
            "dim" => dim = Some(v.parse::<u8>().map_err(|_| unsupported(entry))?),
            "esc" => esc = v,
            "ks" => ks = v,
            "ka" => ka = v,
            "sw" => sw = v,
            "efe" => efe = v,
            "surf" => surf = v,
            "atkf" => atkf = v,
            "start" | "starti" => start = Some((v, k == "starti")),
            // Names and the threefold rule: Bragd's ruleset decides repetition.
            "name" | "tfr" => {}
            // Rules of pieces Bragd has none of: knights, commanders, mercenaries, guards.
            "nj" | "cj" | "mj" | "gj" => {}
            "kj" | "ber" | "linc" if v == "n" => {}
            "swf" if v == "y" => {}
            "spd" if v == "-1" => {}
            "afor" | "dfor" if v.is_empty() => {}
            "aforh" | "dforh" | "aforp" | "dforp" | "afors" | "dfors" | "aforre" | "dforre" => {}
            "cenhe" => cenhe = v,
            "cenh" => cenh = v,
            "cenp" => cenp = v,
            "corh" | "corre" | "cenre" => default_list("tcnkmTCNKM")?,
            "corp" | "cors" | "cens" => default_list("K")?,
            "cor" | "cen" => special(k, v, dim).ok_or_else(|| unsupported(entry))?,
            _ => return Err(unsupported(entry)),
        }
    }
    let dim = dim.ok_or(Error::NoRules)?;
    let side = match atkf {
        "y" => Side::Attackers,
        "n" => Side::Defenders,
        _ => return Err(unsupported(&format!("atkf:{atkf}"))),
    };
    let wanted = (
        dim,
        match esc {
            "c" => Escape::Corners,
            "e" => Escape::Edges,
            _ => return Err(unsupported(&format!("esc:{esc}"))),
        },
        match ks {
            "s" | "y" => KingCapture::Surrounded,
            "m" => KingCapture::SurroundedOrAgainstAnEdge,
            "w" | "n" => KingCapture::LikeASoldier,
            _ => return Err(unsupported(&format!("ks:{ks}"))),
        },
        yes(ka).ok_or_else(|| unsupported(&format!("ka:{ka}")))?,
        match sw {
            "n" => Shieldwall::None,
            "w" => Shieldwall::Weak,
            "s" => Shieldwall::WithCorners,
            _ => return Err(unsupported(&format!("sw:{sw}"))),
        },
        yes(efe).ok_or_else(|| unsupported(&format!("efe:{efe}")))?,
        yes(surf).ok_or_else(|| unsupported(&format!("surf:{surf}")))?,
    );
    // A list's soldiers: of the attackers (`t`), of the defenders (`T`).
    let soldiers = |v: &str| [v.contains('t'), v.contains('T')];
    let throne = (
        match soldiers(cenp) {
            [a, d] if a == d => a,
            _ => return Err(unsupported(&format!("cenp:{cenp}"))),
        },
        // The king counts with his own side's soldiers.
        match soldiers(cenhe) {
            [a, d] if d == cenhe.contains('K') => [a, d],
            _ => return Err(unsupported(&format!("cenhe:{cenhe}"))),
        },
        match soldiers(cenh) {
            [a, false] if !cenh.contains('K') => a,
            _ => return Err(unsupported(&format!("cenh:{cenh}"))),
        },
    );
    let all = rules_tafl::ruleset::ALL;
    let key = |r: &Ruleset| {
        let throne = (r.soldiers_pass_the_empty_throne, r.empty_throne_is_hostile_to, r.occupied_throne_is_hostile_to_attackers);
        (r.size, r.escape, r.king_capture, r.armed_king, r.shieldwall, r.exit_fort, r.encirclement, throne)
    };
    let (dim, escape, king_capture, armed_king, shieldwall, exit_fort, encirclement) = wanted;
    let wanted = (dim, escape, king_capture, armed_king, shieldwall, exit_fort, encirclement, throne);
    // One of the rulesets, else the nearest of the board's size with the tag's choices in place of
    // its own.
    let rules = match all.into_iter().find(|r| key(r) == wanted) {
        Some(rules) => rules,
        None => {
            let differences = |r: &Ruleset| {
                let (k, w) = (key(r), wanted);
                [k.1 != w.1, k.2 != w.2, k.3 != w.3, k.4 != w.4, k.5 != w.5, k.6 != w.6, k.7 != w.7].into_iter().filter(|d| *d).count()
            };
            let base = all.into_iter().filter(|r| r.size == dim).min_by_key(differences).ok_or_else(|| unsupported(&format!("dim:{dim}")))?;
            let (soldiers_pass_the_empty_throne, empty_throne_is_hostile_to, occupied_throne_is_hostile_to_attackers) = throne;
            Ruleset {
                escape,
                king_capture,
                armed_king,
                shieldwall,
                exit_fort,
                encirclement,
                soldiers_pass_the_empty_throne,
                empty_throne_is_hostile_to,
                occupied_throne_is_hostile_to_attackers,
                ..base
            }
        }
    };
    let (picture, inverted) = start.ok_or(Error::NoRules)?;
    let p = if inverted { position(&reverse(picture), dim, side) } else { position(picture, dim, side) };
    Ok((rules, p.ok_or_else(|| unsupported(&format!("start:{picture}")))?))
}

fn yes(v: &str) -> Option<bool> {
    match v {
        "y" => Some(true),
        "n" => Some(false),
        _ => None,
    }
}

/// `cor:` or `cen:` naming the board's own corners or centre, in any order.
fn special(k: &str, v: &str, dim: Option<u8>) -> Option<()> {
    let dim = dim?;
    let mut listed: Vec<u8> = v.split(',').filter(|s| !s.trim().is_empty()).map(|s| Square::parse(s.trim()).map(Square::index)).collect::<Option<_>>()?;
    let mut own: Vec<u8> = if k == "cor" { rules_tafl::corners(dim).map(Square::index).to_vec() } else { vec![rules_tafl::throne(dim).index()] };
    listed.sort_unstable();
    own.sort_unstable();
    (listed == own).then_some(())
}

/// An inverted position record (rank N first) as a plain one (rank 1 first).
fn reverse(record: &str) -> String {
    let rows: Vec<&str> = record.trim_matches('/').split('/').collect();
    format!("/{}/", rows.into_iter().rev().collect::<Vec<_>>().join("/"))
}

/// An OTN position record (`/3t3/…/`, rank 1 first) on a `dim` board, `to_move` to move. Only
/// soldiers (`t`, `T`) and the king (`K`): `rules_tafl` has no other pieces.
fn position(record: &str, dim: u8, to_move: Side) -> Option<Position> {
    let mut rows = vec![];
    for row in record.trim().trim_matches('/').split('/') {
        let mut line = String::new();
        let mut count = 0usize;
        for c in row.chars() {
            if let Some(d) = c.to_digit(10) {
                count = count.saturating_mul(10).saturating_add(d as usize);
                continue;
            }
            line.push_str(&".".repeat(count.min(dim as usize)));
            count = 0;
            line.push(match c {
                't' => 'X',
                'T' => 'O',
                'K' => 'K',
                _ => return None,
            });
        }
        line.push_str(&".".repeat(count.min(dim as usize)));
        rows.push(line);
        if rows.len() > dim as usize {
            return None;
        }
    }
    // The record runs from rank 1; a picture from the top rank.
    rows.reverse();
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    Position::try_from_picture(&rows, to_move).filter(|p| p.size() == dim)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rules_tafl::{BRANDUBH, COPENHAGEN, DefenderWin, FETLAR, Role};

    const BRANDUBH_GAME: &str = include_str!("tafl-test/brandubh.otg");
    const ESCAPE: &str = include_str!("tafl-test/copenhagen-escape.otg");
    const OPENING: &str = "start:/3ttttt3/5t5/11/t4T4t/t3TTT3t/tt1TTKTT1tt/t3TTT3t/t4T4t/11/5t5/3ttttt3/";

    fn sq(s: &str) -> Square {
        Square::parse(s).unwrap()
    }

    fn record(rules: &str, moves: &str) -> Game {
        parse(&format!("[rules:{rules}]\n\n{moves}\n"))
    }

    #[test]
    fn a_brandubh_game_read() {
        let g = parse(BRANDUBH_GAME);
        assert_eq!(g.error, None);
        assert_eq!((g.rules, g.start), (Some(BRANDUBH), Some(Position::brandubh())));
        assert_eq!((g.tag("attackers"), g.tag("defenders"), g.tag("site")), (Some("Anna"), Some("Bram"), Some("Aarhus, Denmark")));
        // The main line only: the variation's d5-e5 is not played.
        let moves: Vec<String> = g.plies.iter().map(|p| p.mv.to_wire()).collect();
        assert_eq!(moves, ["b4b6", "e4e6", "f4f6", "c4c6", "a4a5", "d4e4"]);
        let sides: Vec<Side> = g.plies.iter().map(|p| p.side).collect();
        assert_eq!(sides, [Side::Attackers, Side::Defenders].repeat(3));
        // f4-f6 takes e6 between f6 and d6.
        assert_eq!(g.plies[2].captured, [sq("e6")]);
        assert_eq!(g.plies[2].after.piece_at(sq("e6")), None);
        assert!(g.plies.iter().enumerate().all(|(i, p)| i == 2 || p.captured.is_empty()));
        let king = g.plies[5].after.piece_at(sq("e4")).unwrap();
        assert_eq!((king.side, king.role, g.plies[5].after.to_move()), (Side::Defenders, Role::King, Side::Attackers));
        // The attackers resigned on their fourth turn.
        assert_eq!((g.resigned, g.outcome, g.winner(), g.result()), (Some(Side::Attackers), None, Some(Side::Defenders), "0-1"));
    }

    #[test]
    fn an_escape_from_a_position_set_up() {
        let g = parse(ESCAPE);
        assert_eq!(g.error, None);
        assert_eq!(g.rules, Some(COPENHAGEN));
        let start = g.start.unwrap();
        // atkf:n: the defenders move first.
        assert_eq!((start.to_move(), start.king_square(), start.occupied().count()), (Side::Defenders, Some(sq("c1")), 3));
        assert_eq!(g.outcome, Some(Outcome::Defenders(DefenderWin::Escape)));
        assert_eq!(g.result(), "0-1");
    }

    #[test]
    fn rules_tags_and_the_rulesets_they_name() {
        let named = |rules: &str| record(rules, "").rules.map(|r| r.key);
        assert_eq!(named(&format!("dim:11 atkf:y sw:s efe:y {OPENING}")), Some("hnefatafl"));
        assert_eq!(named(&format!("dim:11 {OPENING}")), Some(FETLAR.key));
        assert_eq!(named("dim:9 name:Tablut tfr:d start:/3ttt3/4t4/4T4/t3T3t/ttTTKTTtt/t3T3t/4T4/4t4/3ttt3/"), Some("tablut"));
        // The inverted record is the same position.
        let inverted = record("dim:7 starti:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/", "");
        assert_eq!(inverted.start, Some(Position::brandubh()));
        // Defaults written out are no different.
        assert_eq!(named("dim:7 cor:a1,g1,a7,g7 cen:d4 corh:tcnkmTCNKM cenh:tcnkm ka:y ks:s start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/"), Some("brandubh"));

        let unsupported = |rules: &str| record(rules, "").error;
        let says = |s: &str| Some(Error::Unsupported(s.into()));
        // OpenTafl's own brandubh: Bragd's, with a weak king and a throne hostile to nobody.
        let open = record("dim:7 ks:n cenhe: cenh: start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/", "").rules.unwrap();
        assert_eq!(open, Ruleset { king_capture: KingCapture::LikeASoldier, empty_throne_is_hostile_to: [false, false], occupied_throne_is_hostile_to_attackers: false, ..BRANDUBH });
        let edges = record("dim:11 esc:e ka:n atkf:n {OPENING}".replace("{OPENING}", OPENING).as_str(), "");
        assert_eq!((edges.rules.map(|r| (r.key, r.escape, r.armed_king)), edges.start.map(|p| p.to_move())), (Some((FETLAR.key, Escape::Edges, false)), Some(Side::Defenders)));
        assert_eq!(unsupported("dim:7 cenh:tT start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/"), says("cenh:tT"));
        assert_eq!(unsupported("dim:7 cenhe:tT start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/"), says("cenhe:tT"));
        assert_eq!(unsupported("dim:7 cenp:t start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/"), says("cenp:t"));
        assert_eq!(unsupported("dim:7 ks:c start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/"), says("ks:c"));
        assert_eq!(unsupported("dim:13 start:/13/"), says("dim:13"));
        assert_eq!(unsupported("dim:11 ber:c start:/3ttttt3/5c5/11/t4T4t/t3NTT3t/tc1TTKTT1ct/t3TTT3t/t4T4t/11/5c5/3ttttt3/"), says("ber:c"));
        assert_eq!(unsupported("dim:7 start:/3t3/3c3/3T3/ttTKTtt/3T3/3t3/3t3/"), says("start:/3t3/3c3/3T3/ttTKTtt/3T3/3t3/3t3/"));
        assert_eq!(unsupported("dim:7 cor:g7, start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/"), says("cor:g7,"));
        assert_eq!(unsupported("dim:7 spd:3 start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/"), says("spd:3"));
        assert_eq!(unsupported("dim:7 zz:y start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/"), says("zz:y"));
        assert_eq!(parse("1. a1-a2").error, Some(Error::NoRules));
        assert_eq!(unsupported("dim:7"), Some(Error::NoRules));
    }

    #[test]
    fn what_the_rules_refuse_stops_the_game() {
        let brandubh = "dim:7 start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/";
        // A defender moving first; a rook's move through a piece.
        let g = record(brandubh, "1. e4-e6");
        assert_eq!(
            (g.error, g.plies.len()),
            (Some(Error::Refused { ply: 1, word: "e4-e6".into(), why: MoveError::NotLegal(Move::new(sq("e4"), sq("e6"))) }), 0)
        );
        assert!(matches!(record(brandubh, "1. a4-g4").error, Some(Error::Refused { ply: 1, .. })));
        // Captures written that the rules do not take, and none written where they do.
        assert_eq!(record(brandubh, "1. b4-b6 e4-e6 2. f4-f6xe5").error, Some(Error::Captures { ply: 3, word: "f4-f6xe5".into() }));
        assert_eq!(record(brandubh, "1. b4-b6 e4-e6 2. f4-f6").error, None);
        assert_eq!(record(brandubh, "1. b4-b6 e4-e6 2. f4-f6xTe6").error, None, "a piece letter before a capture");
        // Berserk moves and words that are no moves.
        let unreadable = |ply, word: &str| Some(Error::Unreadable { ply, word: word.into() });
        assert_eq!(record(brandubh, "1. b4^b6").error, unreadable(1, "b4^b6"));
        assert_eq!(record(brandubh, "1. b4-z9").error, unreadable(1, "b4-z9"));
        assert_eq!(record(brandubh, "1. b4-b6?").error, unreadable(1, "b4-b6?"));
        assert_eq!(record(brandubh, "1. --- b4-b6").error, unreadable(1, "b4-b6"));
        // A result the board does not have.
        assert_eq!(parse(&format!("[result:1]\n{}", ESCAPE.replace("[result:-1]\n", ""))).error, Some(Error::Result));
        assert_eq!(parse(&BRANDUBH_GAME.replace("[result:-1]", "[result:1]")).error, Some(Error::Result));
        assert_eq!(parse(&BRANDUBH_GAME.replace("[result:-1]", "[result:?]")).error, None);
    }

    #[test]
    fn whatever_the_text() {
        for t in [
            "",
            "[",
            "]",
            "[rules:",
            "[rules:dim:x]",
            "[rules:dim:7 start:/99999999999999999999t/]",
            "[rules:dim:7 start://////////]",
            "[rules:dim:7 starti:]",
            "[rules:dim:7 start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/]\n1. é-a1",
            "[rules:dim:7 start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/]\n1. a",
            "[rules:dim:7 start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/]\n1. Kx-",
            "\u{feff}[rules:dim:11]",
            "1.1.1. 1. .....",
            "[a:b][c][rules:dim:7 cor:zz9]",
        ] {
            let g = parse(t);
            let _ = (g.result(), g.winner());
        }
        // A long record of shuffling stops where the rules do: brandubh's defenders may not
        // bring back a position, so the fourth move is refused.
        let shuffle = "1. a4-a3 c4-c2 2. a3-a4 c2-c4 ".repeat(rules_tafl::PLY_CAP);
        let g = record("dim:7 start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/", &shuffle);
        assert!(matches!(g.error, Some(Error::Refused { ply: 4, .. })), "{:?}", g.error);
    }

    #[test]
    fn the_games_pass_lists_a_record() {
        use crate::chess::{Format, scan};
        use std::sync::atomic::AtomicBool;
        let mut heads = vec![];
        scan::scan(BRANDUBH_GAME.as_bytes(), &AtomicBool::new(false), Format::Tafl, true, true, |h| {
            heads.push((h.tag(scan::WHITE).to_string(), h.tag(scan::BLACK).to_string(), h.tag(scan::RESULT).to_string(), h.opening().1, h.plies, h.text.len()));
            true
        })
        .unwrap();
        assert_eq!(heads, [("Anna".into(), "Bram".into(), "0-1".into(), "brandubh".into(), 6, BRANDUBH_GAME.len())]);
        assert_eq!(crate::chess::parse(Format::Tafl, BRANDUBH_GAME).result, "0-1");
    }
}
