//! The rules a [`Ruleset`] cannot say, and the code that plays every rule.
//!
//! [`Ruleset`] is a published struct whose fields are all public, so a rule it
//! lacks cannot become a field of it without breaking every crate that builds
//! one. [`Rules`] is its sibling: the ruleset, plus each rule added since, as
//! plain data. It is `#[non_exhaustive]`, so the next rule is a field added
//! here and nothing outside breaks: build one with [`Rules::from`] a ruleset,
//! then set the fields that differ.
//!
//! The rules themselves are played here. `Ruleset`'s own methods are this
//! module's, asked of `Rules::from(ruleset)`, so there is one copy of each.
//!
//! A ruleset's spelling in OpenTafl Notation, the rules entries a game record's
//! rules string holds, is read and written here too ([`Rules::set_otn`],
//! [`Rules::otn_words`]), so every reader of a record means the same rule by
//! the same word. The notation is OpenTafl's:
//! <https://github.com/jslater89/OpenTafl/blob/master/opentafl-notation-spec.txt>.

use core::ops::Deref;

use crate::board::{Bitboard, Direction, Square};
use crate::position::{Move, Position, Role, Side};
use crate::ruleset::{Escape, KingCapture, Ruleset, Shieldwall};

/// One reconstruction of the game, in full.
///
/// Reads as its [`Ruleset`] too (`rules.escape`), through `Deref`.
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rules {
    /// Every rule a `Ruleset` says. `armed_king` says whether the king is the
    /// *hammer* of a capture, the piece that moves to make it.
    pub ruleset: Ruleset,

    /// Whether the king is strong (taken as `ruleset.king_capture` says) only
    /// on the throne and beside it, and taken by two like a soldier anywhere
    /// else. OpenTafl's `ks:c`.
    pub king_strong_only_by_the_throne: bool,

    /// Whether the king is the *anvil* of a capture: the piece on the far side
    /// that a soldier is taken against. OpenTafl's `ka:a` (the anvil only) and
    /// `ka:h` (the hammer only) split it from `ruleset.armed_king`.
    pub king_is_anvil: bool,

    /// Whether the throne is hostile to the defenders with the king on it, so
    /// a defender beside his own king's throne may be taken against it.
    /// OpenTafl's `cenh` naming the defenders.
    pub occupied_throne_is_hostile_to_defenders: bool,
}

impl From<Ruleset> for Rules {
    /// The ruleset with no rule added: what it played before `Rules` existed.
    fn from(ruleset: Ruleset) -> Rules {
        Rules {
            ruleset,
            king_strong_only_by_the_throne: false,
            king_is_anvil: ruleset.armed_king,
            occupied_throne_is_hostile_to_defenders: false,
        }
    }
}

impl Deref for Rules {
    type Target = Ruleset;

    fn deref(&self) -> &Ruleset {
        &self.ruleset
    }
}

impl Rules {
    /// The rules of the ruleset a stored key names, or nothing.
    pub fn from_key(key: &str) -> Option<Rules> {
        Ruleset::from_key(key).map(Rules::from)
    }

    /// Whether a square counts as an enemy of `side` for capture, with no
    /// enemy piece standing on it: an empty corner, or the throne, empty or
    /// with the king on it, as the rules say.
    pub fn is_hostile_square(&self, position: &Position, square: Square, side: Side) -> bool {
        if position.corners().contains(&square) {
            return true;
        }
        if square != position.throne() {
            return false;
        }
        match position.king_square() {
            Some(king) if king == position.throne() => match side {
                Side::Attackers => self.occupied_throne_is_hostile_to_attackers,
                Side::Defenders => self.occupied_throne_is_hostile_to_defenders,
            },
            _ => self.empty_throne_is_hostile_to[side.index()],
        }
    }

    /// Whether `square` closes a capture of a piece of `side`: an enemy on it,
    /// or a square hostile to `side`.
    ///
    /// An enemy king closes one only if he is an anvil; when he is not, his
    /// square is only as hostile as it would be without him. That is
    /// OpenTafl's reading, and it is what makes `ka:n` a king who takes no
    /// part in captures at all, rather than one who merely makes none.
    fn closes(&self, position: &Position, square: Square, side: Side) -> bool {
        match position.piece_at(square) {
            Some(piece) if piece.side != side && (piece.role != Role::King || self.king_is_anvil) => true,
            _ => self.is_hostile_square(position, square, side),
        }
    }

    /// Whether the king on `king` is taken only by surrounding him, rather
    /// than by two like a soldier.
    fn king_is_strong(&self, position: &Position, king: Square) -> bool {
        if self.king_capture == KingCapture::LikeASoldier {
            return false;
        }
        if !self.king_strong_only_by_the_throne {
            return true;
        }
        let throne = position.throne();
        king == throne || Direction::ALL.into_iter().any(|d| king.step(d, 1, position.size()) == Some(throne))
    }

    /// Every square the piece on `from` may move to.
    ///
    /// The king is the only piece that may enter a restricted square, which is
    /// the entire reason those squares are restricted: a corner blocked by a
    /// defender would be a corner the king could never reach.
    pub fn destinations(&self, position: &Position, from: Square) -> Bitboard {
        let is_king = position.king_square() == Some(from);
        let blocked = if is_king { Bitboard::EMPTY } else { self.restricted(position) };

        let mut reachable = position.destinations(from, blocked);

        // Whether a soldier may pass *over* the empty throne is a separate
        // question from whether it may land there, and the two are settled
        // differently by different rulesets. Passing is forbidden by treating
        // the throne as though it were occupied.
        if !is_king && !self.soldiers_pass_the_empty_throne {
            let mut allowed = reachable;
            for direction in Direction::ALL {
                let mut steps = 1;
                let mut past_the_throne = false;
                while let Some(square) = from.step(direction, steps, position.size()) {
                    if past_the_throne {
                        allowed = allowed.without(square);
                    } else if square == position.throne() {
                        past_the_throne = true;
                    }
                    steps += 1;
                }
            }
            reachable = allowed;
        }
        reachable
    }

    /// Every legal move for the side to move.
    pub fn legal_moves(&self, position: &Position) -> Vec<Move> {
        let mut moves = Vec::new();
        for from in position.side(position.to_move()) {
            for to in self.destinations(position, from) {
                moves.push(Move::new(from, to));
            }
        }
        moves
    }

    /// Which pieces a move takes by custody. See [`Ruleset::captures`].
    pub fn captures(&self, position: &Position, to: Square) -> Bitboard {
        let mover = position
            .piece_at(to)
            .expect("captures are resolved after the move lands");

        // A king who is not the hammer completes no sandwich, so moving him
        // next to an enemy takes nothing.
        if mover.role == Role::King && !self.armed_king {
            return Bitboard::EMPTY;
        }

        let mut taken = Bitboard::EMPTY;
        for direction in Direction::ALL {
            let Some(victim_square) = to.step(direction, 1, position.size()) else {
                continue;
            };
            let Some(victim) = position.piece_at(victim_square) else {
                continue;
            };
            if victim.side == mover.side {
                continue;
            }

            // A strong king is not taken by an ordinary sandwich;
            // `king_is_captured` asks about all four sides of him at once.
            if victim.role == Role::King && self.king_is_strong(position, victim_square) {
                continue;
            }

            // The far side off the board: an edge does not capture.
            let Some(anchor) = to.step(direction, 2, position.size()) else {
                continue;
            };
            if self.closes(position, anchor, victim.side) {
                taken |= Bitboard::from_square(victim_square);
            }
        }
        taken
    }

    /// The pieces a shieldwall takes. See [`Ruleset::shieldwall_captures`].
    pub fn shieldwall_captures(&self, position: &Position, to: Square) -> Bitboard {
        if self.shieldwall == Shieldwall::None {
            return Bitboard::EMPTY;
        }
        let Some(mover) = position.piece_at(to) else {
            return Bitboard::EMPTY;
        };
        // The mover has to be *on* the edge line the wall runs along, because it
        // has to be one of the brackets.
        if !to.is_edge(position.size()) {
            return Bitboard::EMPTY;
        }

        let mut taken = Bitboard::EMPTY;
        for along in Direction::ALL {
            // Inward is the perpendicular direction that goes into the board.
            // Finding it this way — a step that exists whose opposite does not
            // — is also what establishes that the row runs *along* an edge.
            let Some(inward) = Direction::ALL.into_iter().find(|&d| {
                d != along
                    && d != along.opposite()
                    && to.step(d, 1, position.size()).is_some()
                    && to.step(d.opposite(), 1, position.size()).is_none()
            }) else {
                continue;
            };

            let mut row = Bitboard::EMPTY;
            let mut steps = 1;
            let closed = loop {
                let Some(square) = to.step(along, steps, position.size()) else {
                    // Ran off the board with nothing closing the far end.
                    break false;
                };
                match position.piece_at(square) {
                    // A victim: an enemy with one of ours directly inward.
                    Some(piece) if piece.side != mover.side => {
                        let pressed = square
                            .step(inward, 1, position.size())
                            .and_then(|s| position.piece_at(s));
                        if pressed.map(|p| p.side) != Some(mover.side) {
                            break false;
                        }
                        row |= Bitboard::from_square(square);
                    }
                    // One of ours closes the far end.
                    Some(_) => break !row.is_empty(),
                    // An empty square closes nothing — unless it is a corner,
                    // which stands in for a bracket under the strong reading.
                    None => {
                        break self.shieldwall == Shieldwall::WithCorners
                            && position.corners().contains(&square)
                            && !row.is_empty();
                    }
                }
                steps += 1;
            };

            // Two or more. A single piece against an edge is ordinary custody's
            // business, and custody says it is safe.
            if closed && row.count() >= 2 {
                taken |= row;
            }
        }

        // The king counts towards the row's length and is then spared.
        if let Some(king) = position.king_square() {
            taken = taken.without(king);
        }
        taken
    }

    /// Everything a move takes: custody, then the shieldwall.
    pub fn all_captures(&self, position: &Position, to: Square) -> Bitboard {
        self.captures(position, to) | self.shieldwall_captures(position, to)
    }

    /// Whether the king is captured in this position. See
    /// [`Ruleset::king_is_captured`].
    pub fn king_is_captured(&self, position: &Position) -> bool {
        let Some(king) = position.king_square() else {
            // Already gone, taken as an ordinary piece.
            return true;
        };
        if !self.king_is_strong(position, king) {
            return false; // Handled by the ordinary capture rule.
        }

        // Always four sides. What varies is whether the board's edge can be one
        // of them. The three-attacker case beside the throne needs no rule of
        // its own: the empty throne is a hostile square when the rules say so.
        let mut sides = 0;
        for direction in Direction::ALL {
            let counts = match king.step(direction, 1, position.size()) {
                Some(square) => self.closes(position, square, Side::Defenders),
                None => self.king_capture == KingCapture::SurroundedOrAgainstAnEdge,
            };
            if counts {
                sides += 1;
            }
        }
        sides == 4
    }

    /// Whether the king has escaped.
    pub fn king_has_escaped(&self, position: &Position) -> bool {
        let Some(king) = position.king_square() else {
            return false;
        };
        match self.escape {
            Escape::Corners => position.corners().contains(&king),
            Escape::Edges => king.is_edge(position.size()),
        }
    }
}

/// OpenTafl's defaults for the rules entries [`Rules::set_otn`] reads: what a
/// rules string means where it says nothing.
pub const OTN_DEFAULTS: [(&str, &str); 9] = [
    ("esc", "c"),
    ("ks", "s"),
    ("ka", "y"),
    ("sw", "n"),
    ("efe", "n"),
    ("surf", "y"),
    ("cenp", "tcnkmTCNKM"),
    ("cenhe", "tcnkmTCNKM"),
    ("cenh", "tcnkm"),
];

/// A piece-type list as it bears on Bragd's pieces: the attackers' soldiers
/// (`t`), the defenders' soldiers (`T`) and the king (`K`).
fn listed(v: &str) -> [bool; 3] {
    ['t', 'T', 'K'].map(|p| v.contains(p))
}

fn yes(v: &str) -> Option<bool> {
    match v {
        "y" => Some(true),
        "n" => Some(false),
        _ => None,
    }
}

impl Rules {
    /// Sets the rule one OpenTafl rules entry names (`key:value`, `ks:c`), and
    /// says whether these rules can play it.
    ///
    /// `false` leaves the rules as they were: for a value Bragd does not play,
    /// and for a key that is not a rule of the game (`dim`, `start`, `name`,
    /// `atkf`), which a reader of the whole rules string handles itself.
    pub fn set_otn(&mut self, key: &str, value: &str) -> bool {
        let mut next = *self;
        let played = next.apply_otn(key, value).is_some();
        if played {
            *self = next;
        }
        played
    }

    fn apply_otn(&mut self, key: &str, v: &str) -> Option<()> {
        let size = self.ruleset.size;
        let [t, tt, k] = listed(v);
        match key {
            "esc" => {
                self.ruleset.escape = match v {
                    "c" => Escape::Corners,
                    "e" => Escape::Edges,
                    _ => return None,
                }
            }
            "ks" => {
                (self.ruleset.king_capture, self.king_strong_only_by_the_throne) = match v {
                    "s" | "y" => (KingCapture::Surrounded, false),
                    "c" => (KingCapture::Surrounded, true),
                    "m" => (KingCapture::SurroundedOrAgainstAnEdge, false),
                    "w" | "n" => (KingCapture::LikeASoldier, false),
                    _ => return None,
                }
            }
            // The hammer, then the anvil.
            "ka" => {
                (self.ruleset.armed_king, self.king_is_anvil) = match v {
                    "y" => (true, true),
                    "n" => (false, false),
                    "h" => (true, false),
                    "a" => (false, true),
                    _ => return None,
                }
            }
            "sw" => {
                self.ruleset.shieldwall = match v {
                    "n" => Shieldwall::None,
                    "w" => Shieldwall::Weak,
                    "s" => Shieldwall::WithCorners,
                    _ => return None,
                }
            }
            "efe" => self.ruleset.exit_fort = yes(v)?,
            "surf" => self.ruleset.encirclement = yes(v)?,
            // One rule for both sides' soldiers; the king passes the throne
            // whatever it says.
            "cenp" if t == tt => self.ruleset.soldiers_pass_the_empty_throne = t,
            // The king counts with his own side's soldiers.
            "cenhe" if tt == k => self.ruleset.empty_throne_is_hostile_to = [t, tt],
            "cenh" if tt == k => {
                self.ruleset.occupied_throne_is_hostile_to_attackers = t;
                self.occupied_throne_is_hostile_to_defenders = tt;
            }
            // OpenTafl's defaults, or lists that differ from them only in
            // pieces Bragd has none of.
            "corh" | "corre" | "cenre" if [t, tt, k] == [true; 3] => {}
            "corp" | "cors" | "cens" if [t, tt, k] == [false, false, true] => {}
            "cor" | "cen" if own_squares(key, v, size) => {}
            "swf" if v == "y" => {}
            "linc" if v == "n" => {}
            "spd" if v == "-1" => {}
            "afor" | "dfor" if v.is_empty() => {}
            // The lists of fortresses there are none of.
            "aforh" | "dforh" | "aforp" | "dforp" | "afors" | "dfors" | "aforre" | "dforre" => {}
            _ => return None,
        }
        Some(())
    }

    /// The rules entries that turn `base` into these rules, in OpenTafl
    /// Notation: what [`Rules::set_otn`] reads back. Empty when they are the
    /// same rules.
    pub fn otn_words(&self, base: &Rules) -> Vec<String> {
        let yn = |b: bool| if b { "y" } else { "n" };
        let list = |a: bool, d: bool| format!("{}{}", if a { "t" } else { "" }, if d { "TK" } else { "" });
        let mut words = Vec::new();
        let mut word = |differs: bool, key: &str, value: String| {
            if differs {
                words.push(format!("{key}:{value}"));
            }
        };
        let (r, b) = (&self.ruleset, &base.ruleset);
        word(r.escape != b.escape, "esc", (if r.escape == Escape::Edges { "e" } else { "c" }).into());
        let ks = |x: &Rules| (x.king_capture, x.king_strong_only_by_the_throne);
        word(
            ks(self) != ks(base),
            "ks",
            match ks(self) {
                (KingCapture::Surrounded, true) => "c",
                (KingCapture::Surrounded, false) => "s",
                (KingCapture::SurroundedOrAgainstAnEdge, _) => "m",
                (KingCapture::LikeASoldier, _) => "w",
            }
            .into(),
        );
        let ka = |x: &Rules| (x.armed_king, x.king_is_anvil);
        word(
            ka(self) != ka(base),
            "ka",
            match ka(self) {
                (true, true) => "y",
                (false, false) => "n",
                (true, false) => "h",
                (false, true) => "a",
            }
            .into(),
        );
        word(
            r.shieldwall != b.shieldwall,
            "sw",
            match r.shieldwall {
                Shieldwall::None => "n",
                Shieldwall::Weak => "w",
                Shieldwall::WithCorners => "s",
            }
            .into(),
        );
        word(r.exit_fort != b.exit_fort, "efe", yn(r.exit_fort).into());
        word(r.encirclement != b.encirclement, "surf", yn(r.encirclement).into());
        let pass = r.soldiers_pass_the_empty_throne;
        word(pass != b.soldiers_pass_the_empty_throne, "cenp", format!("{}{}", if pass { "tT" } else { "" }, "K"));
        let [a, d] = r.empty_throne_is_hostile_to;
        word(r.empty_throne_is_hostile_to != b.empty_throne_is_hostile_to, "cenhe", list(a, d));
        let cenh = |x: &Rules| (x.occupied_throne_is_hostile_to_attackers, x.occupied_throne_is_hostile_to_defenders);
        word(cenh(self) != cenh(base), "cenh", list(cenh(self).0, cenh(self).1));
        words
    }
}

/// Whether a `cor` or `cen` entry names the board's own corners or centre, in
/// any order.
fn own_squares(key: &str, v: &str, size: u8) -> bool {
    let listed: Option<Vec<u8>> = v
        .split(',')
        .filter(|s| !s.trim().is_empty())
        .map(|s| Square::parse(s.trim()).map(Square::index))
        .collect();
    let Some(mut listed) = listed else {
        return false;
    };
    let mut own: Vec<u8> = if key == "cor" {
        crate::position::corners(size).map(Square::index).to_vec()
    } else {
        vec![crate::position::throne(size).index()]
    };
    listed.sort_unstable();
    own.sort_unstable();
    listed == own
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ruleset::{ALL, BRANDUBH, COPENHAGEN};

    fn sq(s: &str) -> Square {
        Square::parse(s).unwrap()
    }

    fn otn(base: Ruleset, entries: &str) -> Rules {
        let mut rules = Rules::from(base);
        for entry in entries.split_whitespace() {
            let (k, v) = entry.split_once(':').unwrap();
            assert!(rules.set_otn(k, v), "{entry}");
        }
        rules
    }

    /// Plays `from`-`to` and returns what it took.
    fn taken(rules: &Rules, before: &Position, from: &str, to: &str) -> Vec<Square> {
        let after = before.slide(Move::new(sq(from), sq(to)));
        rules.all_captures(&after, sq(to)).collect()
    }

    #[test]
    fn a_ruleset_plays_as_its_rules_do() {
        for ruleset in ALL {
            let rules = Rules::from(ruleset);
            let start = ruleset.starting_position();
            assert_eq!(ruleset.legal_moves(&start), rules.legal_moves(&start));
            assert!(rules.otn_words(&rules).is_empty());
        }
    }

    #[test]
    fn the_words_written_are_the_rules_read() {
        let base = Rules::from(COPENHAGEN);
        for entries in ["ks:c", "ka:a", "ka:h", "ka:n", "cenh:tTK", "cenh:", "ks:w sw:n efe:n esc:e", "cenhe:t cenp:K surf:n"] {
            let rules = otn(COPENHAGEN, entries);
            assert_ne!(rules, base, "{entries}");
            let mut again = base;
            for word in rules.otn_words(&base) {
                let (k, v) = word.split_once(':').unwrap();
                assert!(again.set_otn(k, v), "{word}");
            }
            assert_eq!(again, rules, "{entries}");
        }
        // A value Bragd does not play leaves the rules as they were.
        let mut rules = base;
        for (k, v) in [("ks", "x"), ("cenh", "T"), ("cenhe", "K"), ("cenp", "t"), ("dim", "11"), ("ber", "c")] {
            assert!(!rules.set_otn(k, v), "{k}:{v}");
        }
        assert_eq!(rules, base);
    }

    /// OpenTafl's `ks:c`: "the king is strong on or adjacent to the throne, but
    /// weak elsewhere on the board" (OpenTafl Notation, `ks`). Two attackers
    /// take him on c3; on e6, beside the throne, they do not.
    #[test]
    fn a_king_strong_only_by_the_throne() {
        let strong = Rules::from(BRANDUBH);
        let by_the_throne = otn(BRANDUBH, "ks:c");
        let before = Position::from_picture(
            &[".......", ".......", ".......", ".......", ".XK...X", ".......", "....O.."],
            Side::Attackers,
        );
        assert_eq!(taken(&by_the_throne, &before, "g3", "d3"), [sq("c3")]);
        assert!(taken(&strong, &before, "g3", "d3").is_empty());

        // On e4, beside the throne on d4, one attacker and the empty throne
        // take a weak king, and not a king strong there.
        let beside = Position::from_picture(
            &[".......", ".......", ".......", "....K.X", ".......", ".......", "....O.."],
            Side::Attackers,
        );
        assert_eq!(taken(&otn(BRANDUBH, "ks:w"), &beside, "g4", "f4"), [sq("e4")]);
        assert!(taken(&by_the_throne, &beside, "g4", "f4").is_empty());
        let after = beside.slide(Move::new(sq("g4"), sq("f4")));
        assert!(!by_the_throne.king_is_captured(&after));
    }

    /// OpenTafl's `ka:a` and `ka:h`: "If 'a' (anvil-only), the king can be
    /// captured against, but cannot move to make a capture. If 'h'
    /// (hammer-only), the king cannot be captured against, but can move to
    /// make a capture" (OpenTafl Notation, `ka`). An attacker on c6 between
    /// the king and a defender.
    #[test]
    fn a_king_who_is_only_the_anvil_or_only_the_hammer() {
        // The king arrives on d6 beside the attacker on c6, a defender on b6.
        let hammer = Position::from_picture(
            &[".......", ".OX..K.", ".......", ".......", ".......", ".......", "......."],
            Side::Defenders,
        );
        // A defender arrives on b6 beside the attacker on c6, the king on d6.
        let anvil = Position::from_picture(
            &[".......", "..XK...", ".......", ".......", ".......", ".......", ".O....."],
            Side::Defenders,
        );
        let (y, a, h, n) = (otn(FETLAR_7, "ka:y"), otn(FETLAR_7, "ka:a"), otn(FETLAR_7, "ka:h"), otn(FETLAR_7, "ka:n"));
        assert_eq!(taken(&y, &hammer, "f6", "d6"), [sq("c6")]);
        assert_eq!(taken(&h, &hammer, "f6", "d6"), [sq("c6")]);
        assert!(taken(&a, &hammer, "f6", "d6").is_empty());
        assert!(taken(&n, &hammer, "f6", "d6").is_empty());

        assert_eq!(taken(&y, &anvil, "b1", "b6"), [sq("c6")]);
        assert_eq!(taken(&a, &anvil, "b1", "b6"), [sq("c6")]);
        assert!(taken(&h, &anvil, "b1", "b6").is_empty());
        assert!(taken(&n, &anvil, "b1", "b6").is_empty(), "an unarmed king is no anvil either");
    }

    /// Brandubh's board with no throne rules in the way.
    const FETLAR_7: Ruleset = Ruleset {
        empty_throne_is_hostile_to: [false, false],
        occupied_throne_is_hostile_to_attackers: false,
        ..BRANDUBH
    };

    /// OpenTafl's `cenh` naming the defenders: the throne "hostile to" them
    /// even with the king on it (OpenTafl Notation, `cenh`, and its reading of
    /// a hostile square: a friendly piece on it does not make it safe). A
    /// defender on d5, the king on the throne d4, an attacker arriving on d6.
    #[test]
    fn a_throne_hostile_to_the_defenders() {
        let before = Position::from_picture(
            &[".......", "......X", "...O...", "...K...", ".......", ".......", "......."],
            Side::Attackers,
        );
        assert!(taken(&Rules::from(BRANDUBH), &before, "g6", "d6").is_empty());
        let hostile = otn(BRANDUBH, "cenh:tTK");
        assert_eq!(taken(&hostile, &before, "g6", "d6"), [sq("d5")]);
    }
}
