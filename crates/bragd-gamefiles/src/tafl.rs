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

use rules_tafl::rules::OTN_DEFAULTS;
use rules_tafl::{Move, MoveError, Outcome, Position, Rules, Ruleset, Side, Square};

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
    /// The rules the rules tag describes in full, the ones a `Ruleset` cannot say too (`ks:c`,
    /// `ka:a`): `rules` is their `ruleset`.
    pub fn full_rules(&self) -> Option<Rules> {
        rules(self.tag("rules")?).ok().map(|(rules, _)| rules)
    }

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
    /// The rules tag asks for what `rules_tafl` cannot play: the entry named (a piece list such
    /// as `cenh:c` that names commanders and not soldiers, an attacking king, a board of an even
    /// size or more than 19 squares).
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
    (g.rules, g.start) = (Some(rules.ruleset), Some(start));
    let mut game = rules_tafl::Game::from_rules(rules, start);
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
        let (mv, kind, captures) = otn_move(w).ok_or_else(|| Error::Unreadable { ply, word: w.into() })?;
        let before = *game.position();
        // A jump (`^`) passes over a piece; a berserk move (`=`) is a berserker's.
        let between = Square::from_file_rank((mv.from.file() + mv.to.file()) / 2, (mv.from.rank() + mv.to.rank()) / 2);
        let jump = mv.from.file().abs_diff(mv.to.file()) + mv.from.rank().abs_diff(mv.to.rank()) == 2
            && (mv.from.file() == mv.to.file() || mv.from.rank() == mv.to.rank())
            && between.is_some_and(|s| before.occupied().contains(s));
        if (kind.contains('^') && !jump) || (kind.contains('=') && before.berserker() != Some(mv.from)) {
            return Err(Error::Unreadable { ply, word: w.into() });
        }
        game.play(mv).map_err(|why| Error::Refused { ply, word: w.into(), why })?;
        let after = *game.position();
        // Taken, or a mercenary turned: a square whose side the move changed.
        let side = |p: &Position, s| p.piece_at(s).map(|p| p.side);
        let captured: Vec<Square> = before.occupied().filter(|&s| s != mv.from && side(&before, s) != side(&after, s)).collect();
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

/// An OTN move: `e5-e8`, `Ke5-e1-`, `e5-e8xe9/f8`, `e3-e4++`, a jump `ce6^e8`, a berserk move
/// `Ne8=e4xe3`, a berserk jump `Ne6^=e8xce7/ne9`. The piece letter, the move type, the info
/// symbols (`+`, `-`, `++`, `--`) and captured pieces' letters are read and left: the rules know
/// them, and whose turn it is. The move type comes back as written.
fn otn_move(w: &str) -> Option<(Move, &str, Vec<Square>)> {
    if !w.is_ascii() {
        return None;
    }
    let (from, rest) = square(unpiece(w))?;
    let kind = ["^=", "-", "^", "="].into_iter().find(|t| rest.starts_with(t))?;
    let (to, rest) = square(&rest[kind.len()..])?;
    let rest = rest.trim_end_matches(['+', '-']);
    let mut captures = vec![];
    if let Some(list) = rest.strip_prefix('x') {
        for c in list.split('/') {
            captures.push(Square::parse(unpiece(c))?);
        }
    } else if !rest.is_empty() {
        return None;
    }
    Some((Move::new(from, to), kind, captures))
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

/// The rules and starting position an OTN rules string describes: `dim:11 sw:s efe:y start:/…/`.
/// The rules entries are read by `rules_tafl` (`Rules::set_otn`), over OpenTafl's defaults; the
/// rest are the record's.
fn rules(text: &str) -> Result<(Rules, Position), Error> {
    let unsupported = |e: &str| Error::Unsupported(e.to_string());
    let (mut dim, mut atkf, mut start) = (None, "y", None);
    let mut entries = vec![];
    for entry in text.split_whitespace() {
        let (k, v) = entry.split_once(':').ok_or(Error::NoRules)?;
        match k {
            "dim" => dim = Some(v.parse::<u8>().map_err(|_| unsupported(entry))?),
            "atkf" => atkf = v,
            "start" | "starti" => start = Some((v, k == "starti")),
            "name" => {}
            _ => entries.push((entry, k, v)),
        }
    }
    let dim = dim.ok_or(Error::NoRules)?;
    let side = match atkf {
        "y" => Side::Attackers,
        "n" => Side::Defenders,
        _ => return Err(unsupported(&format!("atkf:{atkf}"))),
    };
    // The rules string's rules on `base`'s board, under `base`'s name.
    let on = |base: Ruleset| -> Result<Rules, Error> {
        let mut rules = Rules::from(base);
        for (k, v) in OTN_DEFAULTS {
            rules.set_otn(k, v);
        }
        for &(entry, k, v) in &entries {
            if !rules.set_otn(k, v) {
                return Err(unsupported(entry));
            }
        }
        Ok(rules)
    };
    if !rules_tafl::board::SIZES.contains(&dim) {
        return Err(unsupported(&format!("dim:{dim}")));
    }
    // The rulesets of the board's size; on a board none has, each of them on it.
    let mut sized: Vec<Ruleset> = rules_tafl::ruleset::ALL.into_iter().filter(|r| r.size == dim).collect();
    if sized.is_empty() {
        sized = rules_tafl::ruleset::ALL.into_iter().map(|r| Ruleset { size: dim, ..r }).collect();
    }
    let first = sized[0];
    let wanted = on(first)?;
    // One of the rulesets, else the nearest of the board's size with the tag's choices in place of
    // its own.
    let rules = match sized.iter().find(|&&r| on(r).ok() == Some(Rules::from(r))) {
        Some(&rules) => Rules::from(rules),
        None => {
            let differences = |r: &Ruleset| {
                let (k, w) = (r, &wanted.ruleset);
                let throne = |r: &Ruleset| (r.soldiers_pass_the_empty_throne, r.empty_throne_is_hostile_to, r.occupied_throne_is_hostile_to_attackers);
                [k.escape != w.escape, k.king_capture != w.king_capture, k.armed_king != w.armed_king, k.shieldwall != w.shieldwall, k.exit_fort != w.exit_fort, k.encirclement != w.encirclement, throne(k) != throne(w)]
                    .into_iter()
                    .filter(|d| *d)
                    .count()
            };
            on(*sized.iter().min_by_key(|r| differences(r)).expect("one of the board's size"))?
        }
    };
    let (picture, inverted) = start.ok_or(Error::NoRules)?;
    let p = if inverted { position(&reverse(picture), dim, side) } else { position(picture, dim, side) };
    Ok((rules, p.ok_or_else(|| unsupported(&format!("start:{picture}")))?))
}

/// An inverted position record (rank N first) as a plain one (rank 1 first).
fn reverse(record: &str) -> String {
    let rows: Vec<&str> = record.trim_matches('/').split('/').collect();
    format!("/{}/", rows.into_iter().rev().collect::<Vec<_>>().join("/"))
}

/// An OTN position record (`/3t3/…/`, rank 1 first) on a `dim` board, `to_move` to move: soldiers
/// (`t`, `T`), the king (`K`), knights, commanders, mercenaries and guards (`n`, `c`, `m`, `g`,
/// upper case for the defenders).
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
                'K' | 'n' | 'c' | 'm' | 'g' | 'N' | 'C' | 'M' | 'G' => c,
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
    use rules_tafl::rules::{Berserk, Jump, Threefold};
    use rules_tafl::{BRANDUBH, COPENHAGEN, DefenderWin, DrawReason, Escape, FETLAR, KingCapture, Role};

    const BRANDUBH_GAME: &str = include_str!("tafl-test/brandubh.otg");
    const ESCAPE: &str = include_str!("tafl-test/copenhagen-escape.otg");
    const OPENING: &str = "start:/3ttttt3/5t5/11/t4T4t/t3TTT3t/tt1TTKTT1tt/t3TTT3t/t4T4t/11/5t5/3ttttt3/";

    fn sq(s: &str) -> Square {
        Square::parse(s).unwrap()
    }

    /// A ruleset as a record played in OpenTafl has it: OpenTafl's threefold rule (`tfr`, a draw
    /// unless it says otherwise) in place of any ban on repeating.
    fn opentafl(rules: Ruleset) -> Ruleset {
        Ruleset { repetition_ban: false, ..rules }
    }

    fn record(rules: &str, moves: &str) -> Game {
        parse(&format!("[rules:{rules}]\n\n{moves}\n"))
    }

    #[test]
    fn a_brandubh_game_read() {
        let g = parse(BRANDUBH_GAME);
        assert_eq!(g.error, None);
        assert_eq!((g.rules, g.start), (Some(opentafl(BRANDUBH)), Some(Position::brandubh())));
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
        assert_eq!(g.rules, Some(opentafl(COPENHAGEN)));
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
        assert_eq!(open, Ruleset { king_capture: KingCapture::LikeASoldier, empty_throne_is_hostile_to: [false, false], occupied_throne_is_hostile_to_attackers: false, ..opentafl(BRANDUBH) });
        let edges = record("dim:11 esc:e ka:n atkf:n {OPENING}".replace("{OPENING}", OPENING).as_str(), "");
        assert_eq!((edges.rules.map(|r| (r.key, r.escape, r.armed_king)), edges.start.map(|p| p.to_move())), (Some((FETLAR.key, Escape::Edges, false)), Some(Side::Defenders)));
        assert_eq!(unsupported("dim:7 cenh:tT start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/"), says("cenh:tT"));
        assert_eq!(unsupported("dim:7 cenhe:tT start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/"), says("cenhe:tT"));
        assert_eq!(unsupported("dim:7 cenp:t start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/"), says("cenp:t"));
        assert_eq!(unsupported("dim:12 start:/12/"), says("dim:12"));
        assert_eq!(unsupported("dim:21 start:/21/"), says("dim:21"));
        assert_eq!(unsupported("dim:7 ber:x start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/"), says("ber:x"));
        assert_eq!(unsupported("dim:7 cenh:c start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/"), says("cenh:c"));
        // An attackers' king.
        assert_eq!(unsupported("dim:7 start:/3t3/3k3/3T3/ttTKTtt/3T3/3t3/3t3/"), says("start:/3t3/3k3/3T3/ttTKTtt/3T3/3t3/3t3/"));
        assert_eq!(unsupported("dim:7 cor:h8, start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/"), says("cor:h8,"));
        assert_eq!(unsupported("dim:7 spd:3,4,5 start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/"), says("spd:3,4,5"));
        assert_eq!(unsupported("dim:7 zz:y start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/"), says("zz:y"));
        assert_eq!(parse("1. a1-a2").error, Some(Error::NoRules));
        assert_eq!(unsupported("dim:7"), Some(Error::NoRules));
    }

    /// `ks:c`, `ka:a`/`ka:h` and `cenh` naming the defenders (OpenTafl Notation's `ks`, `ka` and
    /// `cenh`) are played: two attackers take a king on c3, away from the throne, under `ks:c`,
    /// and the record that says so stops with no error; under Bragd's strong king it does.
    #[test]
    fn a_king_strong_by_the_throne_half_armed_and_a_throne_hostile_to_defenders() {
        let away = "start:/4T2/7/1tK3t/7/7/7/7/";
        let g = record(&format!("dim:7 ks:c {away}"), "1. g3-d3xc3++");
        assert_eq!((g.error.clone(), g.outcome, g.result()), (None, Some(Outcome::Attackers(rules_tafl::AttackerWin::KingCaptured)), "1-0"));
        assert_eq!(g.full_rules().map(|r| r.king_strong_only_by_the_throne), Some(true));
        assert_eq!(record(&format!("dim:7 {away}"), "1. g3-d3xc3++").error, Some(Error::Captures { ply: 1, word: "g3-d3xc3++".into() }));
        let full = |rules: &str| record(rules, "").full_rules().map(|r| (r.armed_king, r.king_is_anvil, r.occupied_throne_is_hostile_to_defenders));
        let brandubh = "start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/";
        assert_eq!(full(&format!("dim:7 ka:a {brandubh}")), Some((false, true, false)));
        assert_eq!(full(&format!("dim:7 ka:h {brandubh}")), Some((true, false, false)));
        assert_eq!(full(&format!("dim:7 cenh:tTK {brandubh}")), Some((true, true, true)));
    }

    /// Other corners and centres, fortresses, speed limits and Linnaean capture (OpenTafl
    /// Notation's `cor`, `cen`, `afor`, `spd`, `linc`) are played. OpenTafl's LinnaeanCaptureTest
    /// as a record: c6-d6 takes d5 against the king's throne, which without `linc` it does not.
    #[test]
    fn other_squares_fortresses_speed_limits_and_linnaean_capture() {
        let linnaeus = "dim:7 ks:w cenh: cenhe: linc:y start:/3t3/3t3/3t3/tttKttt/3T3/2t4/3t3/";
        assert_eq!(record(linnaeus, "1. c6-d6xd5").error, None);
        assert_eq!(record(&linnaeus.replace(" linc:y", ""), "1. c6-d6xd5").error, Some(Error::Captures { ply: 1, word: "c6-d6xd5".into() }));
        // Foteviken tablut's fortresses, with no re-entry: the defender on b4 may not step into b5.
        let foteviken = "dim:9 cor: afor:a4,a5,a6,b5,d1,e1,f1,e2,i4,i5,i6,h5,d9,e9,f9,e8, aforre: start:/3ttt3/4t4/4T4/t3T3t/ttTTKTTtt/t3T3t/4T4/4t4/3ttt3/";
        let g = record(foteviken, "1. b5-b3 e4-b4 2. d9-c9 b4-b5");
        assert!(matches!(g.error, Some(Error::Refused { ply: 4, .. })), "{:?}", g.error);
        assert_eq!(record(&foteviken.replace(" aforre:", ""), "1. b5-b3 e4-b4 2. d9-c9 b4-b5").error, None);
        let file = parse(include_str!("tafl-test/foteviken.otg"));
        assert_eq!((file.error, file.plies.len()), (None, 5));
        let rules = g.full_rules().unwrap();
        assert_eq!((rules.corners.count(), rules.attacker_fortresses.squares.count(), rules.key), (0, 16, "tablut"));
        // Magpie's king of speed one (OpenTafl's SpeedLimitTest) may not run from c4 to c7.
        let magpie = "dim:7 ks:m spd:-1,-1,-1,-1,-1,-1,-1,1, starti:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/";
        assert_eq!(record(magpie, "").full_rules().map(|r| r.speed_limits), Some([None, None, Some(1)]));
        assert!(matches!(record(magpie, "1. d1-c1 c4-c3 2. c1-c2 d4-c4 3. c2-c1 c4-c7").error, Some(Error::Refused { ply: 6, .. })));
        assert_eq!(record(&magpie.replace(" spd:-1,-1,-1,-1,-1,-1,-1,1,", ""), "1. d1-c1 c4-c3 2. c1-c2 d4-c4 3. c2-c1 c4-c7").error, None);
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
        // A jump that jumps nothing, a berserk move with no berserker, and words that are no moves.
        let unreadable = |ply, word: &str| Some(Error::Unreadable { ply, word: word.into() });
        assert_eq!(record(brandubh, "1. b4^b6").error, unreadable(1, "b4^b6"));
        assert_eq!(record(brandubh, "1. b4=b6").error, unreadable(1, "b4=b6"));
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
        // A long record of shuffling stops where the rules do: the start comes back a third time
        // on the eighth move, a draw under OpenTafl's threefold rule, so the ninth is refused.
        let shuffle = "1. a4-a3 c4-c2 2. a3-a4 c2-c4 ".repeat(rules_tafl::PLY_CAP);
        let g = record("dim:7 start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/", &shuffle);
        assert!(matches!(g.error, Some(Error::Refused { ply: 9, .. })), "{:?}", g.error);
    }

    /// OpenTafl's JumpCaptureBerserkerTest as a record, under its Berserk rules string (OpenTafl
    /// Notation §3, with `tfr:l` as `Berserk.java` has it): the knight takes by jumping, a
    /// commander jumps and then moves again because it captured (`=`), and the king jumps out
    /// of the throne. Notation from §2: `Ne6^=e8xce7/ne9/f8/d8`, `Ne8=e4xe3`.
    #[test]
    fn a_berserk_record() {
        let berserk = "dim:11 surf:n atkf:n kj:r ber:c tfr:l start:/11/4c6/11/4t6/4N6/5Kc4/c4t5/T10/5t4c/T1T7T/2t8/";
        let g = record(berserk, "1. Ne5^e3xe4 ca7^a9xTa10 ca9=c9xc10 2. Kf6^f8xf7");
        assert_eq!(g.error, None);
        let sides: Vec<Side> = g.plies.iter().map(|p| p.side).collect();
        assert_eq!(sides, [Side::Defenders, Side::Attackers, Side::Attackers, Side::Defenders]);
        let captured: Vec<Vec<Square>> = g.plies.iter().map(|p| p.captured.clone()).collect();
        assert_eq!(captured, [vec![sq("e4")], vec![sq("a10")], vec![sq("c10")], vec![sq("f7")]]);
        let knight = g.plies[0].after.piece_at(sq("e3")).unwrap();
        assert_eq!((knight.side, knight.role), (Side::Defenders, Role::Knight));
        let rules = g.full_rules().unwrap();
        assert_eq!((rules.berserk, rules.jumps.king, rules.threefold), (Berserk::Capture, Jump::Restricted, Threefold::RepeaterWins));
        // Without `ber:c` the attackers' turn ends after their first move, and c9 is the defenders'
        // to answer.
        let plain = record(&berserk.replace(" ber:c", ""), "1. Ne5^e3xe4 ca7^a9xa10 ca9=c9xc10");
        assert!(matches!(plain.error, Some(Error::Unreadable { ply: 3, .. })), "{:?}", plain.error);
    }

    /// A mercenary taken changes sides: OpenTafl's MercenarySideSwitchTest as a record. The
    /// capture is the mercenary's square, though he stays on it.
    #[test]
    fn a_mercenary_record() {
        let g = record("dim:7 surf:n atkf:n ks:w nj:n cj:n mj:r cenh: cenhe: start:/3t3/3m3/3T3/ttTKTtt/3T3/2Tm3/3t3/", "1. e4-e6xmd6");
        assert_eq!((g.error, g.plies[0].captured.clone()), (None, vec![sq("d6")]));
        let merc = g.plies[0].after.piece_at(sq("d6")).unwrap();
        assert_eq!((merc.side, merc.role), (Side::Defenders, Role::Mercenary));
    }

    /// OpenTafl's ThreefoldDrawTest as a record (Fetlar, the defenders first): f4-e4, f2-e2 and
    /// back, twice, bring the start back a third time. A draw (`tfr:d`, the default); a win for
    /// the defenders, the attackers having made the last move, under `tfr:w`; nothing under
    /// `tfr:i`.
    #[test]
    fn a_threefold_repetition() {
        let moves = "1. f4-e4 f2-e2 2. e4-f4 e2-f2 3. f4-e4 f2-e2 4. e4-f4 e2-f2";
        let g = record(&format!("dim:11 atkf:n {OPENING}"), moves);
        assert_eq!((g.error.clone(), g.outcome, g.result()), (None, Some(Outcome::Draw(DrawReason::Repetition)), "1/2-1/2"));
        let g = record(&format!("dim:11 atkf:n tfr:w {OPENING}"), moves);
        assert_eq!((g.outcome, g.result()), (Some(Outcome::Defenders(DefenderWin::Repetition)), "0-1"));
        let g = record(&format!("dim:11 atkf:n tfr:i {OPENING}"), moves);
        assert_eq!((g.error, g.outcome), (None, None));
        // The tag's result must agree.
        assert_eq!(parse(&format!("[result:1]\n[rules:dim:11 atkf:n {OPENING}]\n{moves}")).error, Some(Error::Result));
    }

    /// Boards of 13, 15 and 19 squares, from the rules strings OpenTafl ships
    /// (`unbuilt/external-rules.conf`): Parlett's Sea Battle, a 15×15 tablut and Alea Evangelii.
    #[test]
    fn boards_of_thirteen_fifteen_and_nineteen() {
        for (rules, size, attackers, defenders, mv) in [
            ("dim:13 name:Sea_Battle_(Parlett) esc:e atkf:y ka:n nj:n cj:n cor: cen: start:/4ttttt4/5t1t5/6t6/6T6/t3T3T3t/tt3TTT3tt/t1tT1TKT1Tt1t/tt3TTT3tt/t3T3T3t/6T6/6t6/5t1t5/4ttttt4/", 13, 32, 17, "e1-e2"),
            ("dim:15 name:Tablut esc:e atkf:y ks:c nj:n cor: cens: cenh: start:/5ttttt5/6ttt6/7t7/7t7/7T7/t5TTT5t/tt3T1T1T3tt/ttttTTTKTTTtttt/tt3T1T1T3tt/t5TTT5t/7T7/7t7/7t7/6ttt6/5ttttt5/", 15, 40, 21, "f1-f2"),
            ("dim:19 name:Alea_Evangelii esc:c atkf:y cor:a1,a2,b1,b2,a18,b18,a19,b19,r1,r2,s1,s2,r18,r19,s18,s19, cens: cenp:tcnkTCNK cenh: cenhe:tcnkTCNK tfr:w start:/2t2t7t2t2/19/t4t7t4t/7t1t1t7/6t1T1T1t6/t1t2t7t2t1t/4t4T4t4/3t4T1T4t3/4T2T1T1T2T4/3t2T1TKT1T2t3/4T2T1T1T2T4/3t4T1T4t3/4t4T4t4/t1t2t7t2t1t/6t1T1T1t6/7t1t1t7/t4t7t4t/19/2t2t7t2t2/", 19, 48, 25, "c1-c2"),
        ] {
            let g = record(rules, &format!("1. {mv}"));
            assert_eq!(g.error, None, "{rules}");
            let start = g.start.unwrap();
            assert_eq!((start.size(), start.side(Side::Attackers).count(), start.side(Side::Defenders).count()), (size, attackers, defenders));
            assert_eq!(start.king_square(), Some(rules_tafl::throne(size)));
            assert_eq!(g.rules.map(|r| r.size), Some(size));
        }
        // The test files of these boards and of a berserk turn play to their end.
        for (file, text, plies) in [
            ("sea-battle-13", include_str!("tafl-test/sea-battle-13.otg"), 3),
            ("tablut-15", include_str!("tafl-test/tablut-15.otg"), 3),
            ("alea-evangelii", include_str!("tafl-test/alea-evangelii.otg"), 3),
            ("berserk", include_str!("tafl-test/berserk.otg"), 4),
        ] {
            let g = parse(text);
            assert_eq!((g.error, g.plies.len()), (None, plies), "{file}");
        }
        let alea = record("dim:19 cor:a1,a2,b1,b2,a18,b18,a19,b19,r1,r2,s1,s2,r18,r19,s18,s19, start:/19/19/19/19/19/19/19/19/19/9K9/19/19/19/19/19/19/19/19/10t8/", "");
        assert_eq!(alea.full_rules().map(|r| r.corners.count()), Some(16));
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
