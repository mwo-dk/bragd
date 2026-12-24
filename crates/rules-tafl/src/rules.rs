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
use crate::position::{Move, Piece, Position, Role, Side, corners, throne};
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

    /// The squares the king escapes to under [`Escape::Corners`], where only
    /// he may stand: the board's four corners, or others (OpenTafl's `cor`).
    /// None at all is a board with no corner squares.
    pub corners: Bitboard,
    /// Which sides the corners are hostile to, by [`Side::index`] (`corh`).
    pub corners_hostile_to: [bool; 2],
    /// The throne: the board's centre square, or others, or none (`cen`). The
    /// ruleset's throne rules are its rules.
    pub centre: Bitboard,
    /// Whether the king, once he has left the throne, may stand on it again
    /// (`cenre` and `cens` naming the king).
    pub king_returns_to_the_throne: bool,
    /// The attackers' fortresses (`afor` and its lists).
    pub attacker_fortresses: Fortress,
    /// The defenders' fortresses (`dfor` and its lists).
    pub defender_fortresses: Fortress,
    /// How many squares a piece may move at most, or no limit: the attackers'
    /// soldiers, the defenders' soldiers and the king (`spd`).
    pub speed_limits: [Option<u8>; 3],
    /// Whether a defender beside the king on the throne, the king's other
    /// three sides held by attackers, is taken against the throne by an
    /// attacker arriving on its far side (`linc`).
    pub linnaean_capture: bool,
    /// How each piece may jump: the king, knights, commanders, mercenaries and
    /// guards (`kj`, `nj`, `cj`, `mj`, `gj`). Soldiers never jump.
    pub jumps: Jumps,
    /// Whether a piece that captures moves again (`ber`).
    pub berserk: Berserk,
    /// What a position seen for the third time does (`tfr`).
    pub threefold: Threefold,
}

/// How a piece may jump: one square over an enemy next to it, onto the empty
/// square beyond, where it may stop. Never over the king, a knight or a
/// commander. OpenTafl Notation's jump types.
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Jump {
    /// No jumps (`n`).
    None,
    /// Only from or to the throne, a corner or a fortress, capturing nothing
    /// (`r`).
    Restricted,
    /// Over an enemy, capturing nothing (`j`).
    Over,
    /// Over an enemy, taking him (`c`).
    Capturing,
}

impl Jump {
    fn of_otn(v: &str) -> Option<Jump> {
        Some(match v {
            "n" => Jump::None,
            "r" => Jump::Restricted,
            "j" => Jump::Over,
            "c" => Jump::Capturing,
            _ => return None,
        })
    }

    fn otn(self) -> &'static str {
        match self {
            Jump::None => "n",
            Jump::Restricted => "r",
            Jump::Over => "j",
            Jump::Capturing => "c",
        }
    }
}

/// How each kind of piece may jump. Soldiers never do.
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Jumps {
    pub king: Jump,
    pub knight: Jump,
    pub commander: Jump,
    pub mercenary: Jump,
    pub guard: Jump,
}

impl Jumps {
    /// OpenTafl's defaults: knights jump and capture, commanders jump, nobody
    /// else does.
    pub const OTN: Jumps = Jumps { king: Jump::None, knight: Jump::Capturing, commander: Jump::Over, mercenary: Jump::None, guard: Jump::None };

    pub const fn of(&self, role: Role) -> Jump {
        match role {
            Role::King => self.king,
            Role::Knight => self.knight,
            Role::Commander => self.commander,
            Role::Mercenary => self.mercenary,
            Role::Guard => self.guard,
            _ => Jump::None,
        }
    }
}

/// Whether a piece that captures moves again in the same turn: a berserk turn.
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Berserk {
    /// No berserk moves (`ber:n`).
    None,
    /// The piece moves again while it has a capture to make, and must make
    /// one; the king may instead end the turn by escaping (`ber:c`, and
    /// Berserk Hnefatafl's rule 6).
    Capture,
    /// The piece that captured must move again, capturing or not (`ber:m`).
    Move,
}

/// What a position seen for the third time does: OpenTafl's threefold rule
/// (`tfr`). The position counts whole: the pieces and the side to move.
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Threefold {
    /// Nothing (`tfr:i`), and the ruleset's own repetition ban, if any.
    Ignored,
    /// The game is drawn (`tfr:d`, OpenTafl's default).
    Draw,
    /// The side that made the move bringing it about loses (`tfr:w`: "the
    /// player who moves into the threefold-repeated board state wins", the one
    /// to move then).
    RepeaterLoses,
    /// The side that made the move bringing it about wins (`tfr:l`).
    RepeaterWins,
}

/// Which of the pieces a rule names: the attackers' soldiers, the defenders'
/// soldiers, the king.
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Pieces {
    pub attackers: bool,
    pub defenders: bool,
    pub king: bool,
}

impl Pieces {
    pub const ALL: Pieces = Pieces::new(true, true, true);
    pub const NONE: Pieces = Pieces::new(false, false, false);
    /// The defenders' soldiers and the king.
    pub const DEFENDERS: Pieces = Pieces::new(false, true, true);

    pub const fn new(attackers: bool, defenders: bool, king: bool) -> Pieces {
        Pieces { attackers, defenders, king }
    }

    /// Whether the list holds `piece`. A knight, commander, mercenary or guard
    /// is in it with its side's soldiers.
    pub const fn contains(self, piece: Piece) -> bool {
        match (piece.side, piece.role) {
            (_, Role::King) => self.king,
            (Side::Attackers, _) => self.attackers,
            (Side::Defenders, _) => self.defenders,
        }
    }

    /// OpenTafl's piece-type list (`tcnkmgTCNKMG`), as it bears on these
    /// pieces: `t`, `T` and `K`.
    fn of_otn(v: &str) -> Pieces {
        Pieces::new(v.contains('t'), v.contains('T'), v.contains('K'))
    }

    /// Whether a piece-type list can be read as [`Pieces`]: one that names a
    /// side's knights, commanders, mercenaries or guards names its soldiers
    /// too. One that does not is a rule of its own, not played.
    fn agree(v: &str) -> bool {
        let names = |letters: &str, soldier: char| !letters.chars().any(|c| v.contains(c)) || v.contains(soldier);
        names("cnmg", 't') && names("CNMG", 'T')
    }

    fn otn(self) -> String {
        [(self.attackers, 't'), (self.defenders, 'T'), (self.king, 'K')].into_iter().filter(|p| p.0).map(|p| p.1).collect()
    }
}

/// A side's fortresses: squares with their own rules for who may stand on
/// them and pass them, and whom they are hostile to. OpenTafl's `afor` and
/// `dfor`, with their `h`, `p`, `s` and `re` lists.
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Fortress {
    pub squares: Bitboard,
    /// By [`Side::index`].
    pub hostile_to: [bool; 2],
    pub passable: Pieces,
    pub stoppable: Pieces,
    /// Who may enter one from a square that is not one of them.
    pub reenterable: Pieces,
}

impl Fortress {
    /// OpenTafl's attacker fortress, on no squares: hostile to the defenders,
    /// open to everybody.
    pub const ATTACKERS: Fortress = Fortress {
        squares: Bitboard::EMPTY,
        hostile_to: [false, true],
        passable: Pieces::ALL,
        stoppable: Pieces::ALL,
        reenterable: Pieces::ALL,
    };
    /// OpenTafl's defender fortress, on no squares: hostile to the attackers,
    /// open to the defenders only.
    pub const DEFENDERS: Fortress = Fortress {
        squares: Bitboard::EMPTY,
        hostile_to: [true, false],
        passable: Pieces::DEFENDERS,
        stoppable: Pieces::DEFENDERS,
        reenterable: Pieces::ALL,
    };

    /// Whether `piece`, moving from `from`, may stand on (`list` the
    /// stoppable) or pass (the passable) one of these squares.
    fn lets(&self, list: Pieces, piece: Piece, from: Square) -> bool {
        list.contains(piece) && (self.reenterable.contains(piece) || self.squares.contains(from))
    }
}

impl From<Ruleset> for Rules {
    /// The ruleset with no rule added: what it played before `Rules` existed.
    fn from(ruleset: Ruleset) -> Rules {
        Rules {
            ruleset,
            king_strong_only_by_the_throne: false,
            king_is_anvil: ruleset.armed_king,
            occupied_throne_is_hostile_to_defenders: false,
            corners: corners(ruleset.size).into_iter().fold(Bitboard::EMPTY, Bitboard::with),
            corners_hostile_to: [true, true],
            centre: Bitboard::from_square(throne(ruleset.size)),
            king_returns_to_the_throne: true,
            attacker_fortresses: Fortress::ATTACKERS,
            defender_fortresses: Fortress::DEFENDERS,
            speed_limits: [None; 3],
            linnaean_capture: false,
            jumps: Jumps::OTN,
            berserk: Berserk::None,
            threefold: Threefold::Ignored,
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
    /// enemy piece standing on it: a corner, the throne, empty or with the
    /// king on it, or a fortress, as the rules say.
    pub fn is_hostile_square(&self, position: &Position, square: Square, side: Side) -> bool {
        if self.corners.contains(square) {
            return self.corners_hostile_to[side.index()];
        }
        if self.centre.contains(square) {
            return match position.king_square() {
                Some(king) if king == square => match side {
                    Side::Attackers => self.occupied_throne_is_hostile_to_attackers,
                    Side::Defenders => self.occupied_throne_is_hostile_to_defenders,
                },
                _ => self.empty_throne_is_hostile_to[side.index()],
            };
        }
        [self.attacker_fortresses, self.defender_fortresses]
            .iter()
            .any(|fort| fort.squares.contains(square) && fort.hostile_to[side.index()])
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
            // A guard takes part in no capture (OpenTafl's GuardTest).
            Some(piece) if piece.side != side && piece.role == Role::Guard => false,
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
        self.centre.contains(king)
            || Direction::ALL.into_iter().any(|d| king.step(d, 1, position.size()).is_some_and(|s| self.centre.contains(s)))
    }

    /// Whether `piece`, moving from `from`, may stand on `square` (`stop`) or
    /// pass it.
    fn lets(&self, piece: Piece, from: Square, square: Square, stop: bool) -> bool {
        let king = piece.role == Role::King;
        if self.corners.contains(square) {
            return king;
        }
        if self.centre.contains(square) {
            let back = self.king_returns_to_the_throne || self.centre.contains(from);
            return if king { back } else { !stop && self.soldiers_pass_the_empty_throne };
        }
        for fort in [self.attacker_fortresses, self.defender_fortresses] {
            if fort.squares.contains(square) {
                return fort.lets(if stop { fort.stoppable } else { fort.passable }, piece, from);
            }
        }
        true
    }

    /// Every square the piece on `from` may move to.
    ///
    /// Like a rook, up to its speed limit, stopping before the first piece in
    /// the way. Only the king may enter a corner or stand on the throne; a
    /// soldier passes the empty throne if the ruleset says so; a fortress has
    /// its own lists.
    pub fn destinations(&self, position: &Position, from: Square) -> Bitboard {
        let Some(piece) = position.piece_at(from) else {
            return Bitboard::EMPTY;
        };
        let limit = self.speed_limits[match (piece.side, piece.role) {
            (_, Role::King) => 2,
            (side, _) => side.index(),
        }];
        let occupied = position.occupied();
        let mut reachable = Bitboard::EMPTY;
        for direction in Direction::ALL {
            let mut steps = 1;
            while let Some(square) = from.step(direction, steps, position.size()) {
                // Nothing jumps, ever. Not even the king.
                if occupied.contains(square) || limit.is_some_and(|limit| steps > limit) {
                    break;
                }
                if self.lets(piece, from, square, true) {
                    reachable = reachable.with(square);
                }
                if !self.lets(piece, from, square, false) {
                    break;
                }
                steps += 1;
            }
        }
        reachable | self.jumps_from(position, from, piece)
    }

    /// The squares a piece on `from` may jump to.
    fn jumps_from(&self, position: &Position, from: Square, piece: Piece) -> Bitboard {
        let mode = self.jumps.of(piece.role);
        if mode == Jump::None {
            return Bitboard::EMPTY;
        }
        let size = position.size();
        let special = self.corners | self.centre | self.attacker_fortresses.squares | self.defender_fortresses.squares;
        let mut landing = Bitboard::EMPTY;
        for direction in Direction::ALL {
            let (Some(over), Some(to)) = (from.step(direction, 1, size), from.step(direction, 2, size)) else {
                continue;
            };
            let jumpable = position
                .piece_at(over)
                .is_some_and(|p| p.side != piece.side && !matches!(p.role, Role::King | Role::Knight | Role::Commander));
            let restricted = mode == Jump::Restricted && !special.contains(from) && !special.contains(to);
            if jumpable && !restricted && !position.occupied().contains(to) && self.lets(piece, from, to, true) {
                landing = landing.with(to);
            }
        }
        landing
    }

    /// The square a move jumps over, if it is a jump: two squares in a line
    /// with a piece between, which no slide passes.
    fn jumped(position: &Position, mv: Move) -> Option<Square> {
        let (df, dr) = (mv.to.file() as i16 - mv.from.file() as i16, mv.to.rank() as i16 - mv.from.rank() as i16);
        if (df.abs(), dr.abs()) != (2, 0) && (df.abs(), dr.abs()) != (0, 2) {
            return None;
        }
        let over = Square::from_file_rank((mv.from.file() as i16 + df / 2) as u8, (mv.from.rank() as i16 + dr / 2) as u8)?;
        position.occupied().contains(over).then_some(over)
    }

    /// Everything `mv` takes, played from `position`: a capturing jump's
    /// jumped piece, then custody and the shieldwall where it lands.
    pub fn move_captures(&self, position: &Position, mv: Move) -> Bitboard {
        self.captures_after(position, &position.slide(mv), mv)
    }

    /// [`Rules::move_captures`], given the position the move slid to.
    fn captures_after(&self, position: &Position, after: &Position, mv: Move) -> Bitboard {
        let mut taken = self.all_captures(after, mv.to);
        if let (Some(over), Some(piece)) = (Self::jumped(position, mv), position.piece_at(mv.from))
            && self.jumps.of(piece.role) == Jump::Capturing
        {
            taken = taken.with(over);
        }
        taken
    }

    /// The position `mv` leads to: the piece moved, what it takes taken, and,
    /// in a berserk turn, the same piece to move again.
    pub fn play(&self, position: &Position, mv: Move) -> Position {
        let mut next = position.slide(mv);
        let taken = self.captures_after(position, &next, mv);
        for square in taken {
            next = next.capture(square);
        }
        if self.berserk != Berserk::None && !taken.is_empty() {
            let again = next.with_berserker(Some(mv.to));
            if !self.berserk_moves(&again, mv.to).is_empty() {
                return again;
            }
        }
        next
    }

    /// The moves a berserker on `from` may make: under [`Berserk::Capture`]
    /// those that capture, and the king's escapes.
    fn berserk_moves(&self, position: &Position, from: Square) -> Vec<Move> {
        let moves = self.destinations(position, from).map(|to| Move::new(from, to));
        match self.berserk {
            Berserk::Capture => moves
                .filter(|&mv| {
                    !self.move_captures(position, mv).is_empty()
                        || (position.piece_at(from).is_some_and(|p| p.role == Role::King) && self.king_has_escaped(&position.slide(mv)))
                })
                .collect(),
            _ => moves.collect(),
        }
    }

    /// Every legal move for the side to move. In a berserk turn, only the
    /// berserker's.
    pub fn legal_moves(&self, position: &Position) -> Vec<Move> {
        if let Some(berserker) = position.berserker() {
            return self.berserk_moves(position, berserker);
        }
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
        // next to an enemy takes nothing. Nor does a guard.
        if (mover.role == Role::King && !self.armed_king) || mover.role == Role::Guard {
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
            if victim.side == mover.side || victim.role == Role::Guard {
                continue;
            }

            // The far side off the board: an edge does not capture.
            let Some(anchor) = to.step(direction, 2, position.size()) else {
                continue;
            };

            // A strong king is not taken by an ordinary sandwich;
            // `king_is_captured` asks about all four sides of him at once. A
            // commander's may take him.
            if victim.role == Role::King && self.king_is_strong(position, victim_square) {
                if self.commander_takes_the_king(position, mover, victim_square, anchor) {
                    taken |= Bitboard::from_square(victim_square);
                }
                continue;
            }

            if self.closes(position, anchor, victim.side) {
                taken |= Bitboard::from_square(victim_square);
            }
        }
        if self.linnaean_capture && mover.side == Side::Attackers {
            taken |= self.linnaean(position, to);
        }
        taken
    }

    /// Whether a commander (or knight) arriving beside the king takes him with
    /// a commander or knight on his far side, or a corner hostile to him: "When
    /// the king is not on or next to the throne, two Viking commanders can
    /// sandwich and capture the king, and one commander can capture the king
    /// against one of the four restricted corner squares" (Berserk Hnefatafl,
    /// rule 5b, aagenielsen.dk). OpenTafl counts knights with commanders.
    fn commander_takes_the_king(&self, position: &Position, mover: Piece, king: Square, anchor: Square) -> bool {
        let commander = |p: Piece| p.side != Side::Defenders && matches!(p.role, Role::Commander | Role::Knight);
        let by_the_throne = self.centre.contains(king)
            || Direction::ALL.into_iter().any(|d| king.step(d, 1, position.size()).is_some_and(|s| self.centre.contains(s)));
        let far = position.piece_at(anchor).map_or(self.corners.contains(anchor) && self.corners_hostile_to[Side::Defenders.index()], commander);
        commander(mover) && !by_the_throne && far
    }

    /// The defender a Linnaean capture takes, if the attacker that landed on
    /// `to` made one: two squares from the throne, the king on it, a defender
    /// between, and the king's three other sides held by attackers.
    fn linnaean(&self, position: &Position, to: Square) -> Bitboard {
        let Some(king) = position.king_square().filter(|&k| self.centre.contains(k)) else {
            return Bitboard::EMPTY;
        };
        let size = position.size();
        for direction in Direction::ALL {
            if king.step(direction, 2, size) != Some(to) {
                continue;
            }
            let Some(between) = king.step(direction, 1, size) else { continue };
            let defender = position.piece_at(between).is_some_and(|p| p.side == Side::Defenders && !matches!(p.role, Role::King | Role::Guard));
            let held = Direction::ALL
                .into_iter()
                .filter_map(|d| king.step(d, 1, size))
                .filter(|&s| position.piece_at(s).is_some_and(|p| p.side == Side::Attackers))
                .count();
            if defender && held == 3 {
                return Bitboard::from_square(between);
            }
        }
        Bitboard::EMPTY
    }

    /// The pieces a shieldwall takes. See [`Ruleset::shieldwall_captures`].
    pub fn shieldwall_captures(&self, position: &Position, to: Square) -> Bitboard {
        if self.shieldwall == Shieldwall::None {
            return Bitboard::EMPTY;
        }
        let Some(mover) = position.piece_at(to).filter(|p| p.role != Role::Guard) else {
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
                            && self.corners.contains(square)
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

        // The king counts towards the row's length and is then spared, and so
        // are guards.
        taken.minus(position.role(Role::King) | position.role(Role::Guard))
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
            Escape::Corners => self.corners.contains(king),
            Escape::Edges => king.is_edge(position.size()),
        }
    }
}

/// OpenTafl's defaults for the rules entries [`Rules::set_otn`] reads: what a
/// rules string means where it says nothing.
pub const OTN_DEFAULTS: &[(&str, &str)] = &[
    ("esc", "c"),
    ("ks", "s"),
    ("ka", "y"),
    ("sw", "n"),
    ("efe", "n"),
    ("surf", "y"),
    ("cenp", "tcnkmTCNKM"),
    ("cenhe", "tcnkmTCNKM"),
    ("cenh", "tcnkm"),
    ("tfr", "d"),
];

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
        let Pieces { attackers: t, defenders: tt, king: k } = Pieces::of_otn(v);
        const LISTS: [&str; 17] = [
            "corh", "cenh", "cenhe", "aforh", "dforh", "corp", "cenp", "aforp", "dforp", "cors", "cens", "afors", "dfors", "corre", "cenre", "aforre", "dforre",
        ];
        if LISTS.contains(&key) && !Pieces::agree(v) {
            return None;
        }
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
            "cor" => self.corners = squares(v, size)?,
            "cen" => self.centre = squares(v, size)?,
            "corh" => self.corners_hostile_to = [t, tt],
            // Only the king may stand on a corner or the throne, and the
            // corners are where he escapes to.
            "corre" if k => {}
            "cenre" if t && tt => self.king_returns_to_the_throne = k,
            "cens" if !t && !tt => self.king_returns_to_the_throne = k,
            "corp" | "cors" if [t, tt, k] == [false, false, true] => {}
            "swf" if v == "y" => {}
            "linc" => self.linnaean_capture = yes(v)?,
            "kj" => self.jumps.king = Jump::of_otn(v)?,
            "nj" => self.jumps.knight = Jump::of_otn(v)?,
            "cj" => self.jumps.commander = Jump::of_otn(v)?,
            "mj" => self.jumps.mercenary = Jump::of_otn(v)?,
            "gj" => self.jumps.guard = Jump::of_otn(v)?,
            "ber" => {
                self.berserk = match v {
                    "n" => Berserk::None,
                    "c" => Berserk::Capture,
                    "m" => Berserk::Move,
                    _ => return None,
                }
            }
            // OpenTafl's threefold rule in place of the ruleset's own: a
            // record played there had no other.
            "tfr" => {
                self.threefold = match v {
                    "i" => Threefold::Ignored,
                    "d" => Threefold::Draw,
                    "w" => Threefold::RepeaterLoses,
                    "l" => Threefold::RepeaterWins,
                    _ => return None,
                };
                self.ruleset.repetition_ban = false;
            }
            "spd" => self.speed_limits = speeds(v)?,
            "afor" => self.attacker_fortresses.squares = squares(v, size)?,
            "dfor" => self.defender_fortresses.squares = squares(v, size)?,
            "aforh" => self.attacker_fortresses.hostile_to = [t, tt],
            "dforh" => self.defender_fortresses.hostile_to = [t, tt],
            "aforp" => self.attacker_fortresses.passable = Pieces::of_otn(v),
            "dforp" => self.defender_fortresses.passable = Pieces::of_otn(v),
            "afors" => self.attacker_fortresses.stoppable = Pieces::of_otn(v),
            "dfors" => self.defender_fortresses.stoppable = Pieces::of_otn(v),
            "aforre" => self.attacker_fortresses.reenterable = Pieces::of_otn(v),
            "dforre" => self.defender_fortresses.reenterable = Pieces::of_otn(v),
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
        word(self.corners != base.corners, "cor", square_list(self.corners));
        word(self.centre != base.centre, "cen", square_list(self.centre));
        let [a, d] = self.corners_hostile_to;
        word(self.corners_hostile_to != base.corners_hostile_to, "corh", list(a, d));
        let back = self.king_returns_to_the_throne;
        word(back != base.king_returns_to_the_throne, "cenre", format!("tT{}", if back { "K" } else { "" }));
        for (key, fort, other) in [("afor", self.attacker_fortresses, base.attacker_fortresses), ("dfor", self.defender_fortresses, base.defender_fortresses)] {
            if fort != other {
                let [a, d] = fort.hostile_to;
                words.push(format!("{key}:{}", square_list(fort.squares)));
                words.push(format!("{key}h:{}", list(a, d)));
                words.push(format!("{key}p:{}", fort.passable.otn()));
                words.push(format!("{key}s:{}", fort.stoppable.otn()));
                words.push(format!("{key}re:{}", fort.reenterable.otn()));
            }
        }
        if self.speed_limits != base.speed_limits {
            // In OpenTafl's order of ten, `tcnkmTCNKM`: each side's pieces alike, and the king
            // ninth; the attackers have none.
            let n = |s: Option<u8>| s.map_or("-1".to_string(), |s| s.to_string());
            let [a, d, k] = self.speed_limits;
            let ten = [n(a), n(a), n(a), "-1".into(), n(a), n(d), n(d), n(d), n(k), n(d)];
            words.push(format!("spd:{}", ten.join(",")));
        }
        if self.linnaean_capture != base.linnaean_capture {
            words.push(format!("linc:{}", yn(self.linnaean_capture)));
        }
        let (j, bj) = (self.jumps, base.jumps);
        for (key, a, b) in [("kj", j.king, bj.king), ("nj", j.knight, bj.knight), ("cj", j.commander, bj.commander), ("mj", j.mercenary, bj.mercenary), ("gj", j.guard, bj.guard)] {
            if a != b {
                words.push(format!("{key}:{}", a.otn()));
            }
        }
        if self.berserk != base.berserk {
            words.push(format!("ber:{}", match self.berserk { Berserk::None => "n", Berserk::Capture => "c", Berserk::Move => "m" }));
        }
        let tfr = |x: &Rules| (x.threefold, x.repetition_ban);
        if tfr(self) != tfr(base) {
            let v = match self.threefold {
                Threefold::Ignored => "i",
                Threefold::Draw => "d",
                Threefold::RepeaterLoses => "w",
                Threefold::RepeaterWins => "l",
            };
            words.push(format!("tfr:{v}"));
        }
        words
    }
}

/// An OpenTafl space list (`a1,k1,`) on a board of `size`, or nothing if a
/// space is not on it.
fn squares(v: &str, size: u8) -> Option<Bitboard> {
    v.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .try_fold(Bitboard::EMPTY, |set, s| Square::parse(s).filter(|s| s.is_on(size)).map(|s| set.with(s)))
}

fn square_list(set: Bitboard) -> String {
    set.map(|s| format!("{s},")).collect()
}

/// OpenTafl's speed limits (`spd`): one for every piece, one for each side,
/// or one for each piece type in its order of eight, ten or twelve (`tcnk`,
/// `tcnkm`, `tcnkmg`, then the defenders'). `-1` is none. Bragd keeps one for
/// each side's pieces and one for the king, so a list that gives a side's
/// knights, commanders, mercenaries or guards another limit than its soldiers
/// is not played.
fn speeds(v: &str) -> Option<[Option<u8>; 3]> {
    let n: Vec<i16> = v.split(',').map(str::trim).filter(|s| !s.is_empty()).map(|s| s.parse().ok()).collect::<Option<_>>()?;
    let limit = |i: usize| -> Option<Option<u8>> {
        let n = n[i];
        if n < 0 { Some(None) } else { u8::try_from(n).ok().map(Some) }
    };
    // Each side's soldier, the side's other pieces but the king, and the king.
    let (a, d, k, same): (usize, usize, usize, &[(usize, usize)]) = match n.len() {
        1 => (0, 0, 0, &[]),
        2 => (0, 1, 1, &[]),
        8 => (0, 4, 7, &[(0, 1), (0, 2), (4, 5), (4, 6)]),
        10 => (0, 5, 8, &[(0, 1), (0, 2), (0, 4), (5, 6), (5, 7), (5, 9)]),
        12 => (0, 6, 9, &[(0, 1), (0, 2), (0, 4), (0, 5), (6, 7), (6, 8), (6, 10), (6, 11)]),
        _ => return None,
    };
    if same.iter().any(|&(x, y)| n[x].max(-1) != n[y].max(-1)) {
        return None;
    }
    Some([limit(a)?, limit(d)?, limit(k)?])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ruleset::{ALL, BRANDUBH, COPENHAGEN, TABLUT};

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
        for entries in [
            "ks:c",
            "ka:a",
            "ka:h",
            "ka:n",
            "cenh:tTK",
            "cenh:",
            "ks:w sw:n efe:n esc:e",
            "cenhe:t cenp:K surf:n",
            "cor:a1,b1,a2, cen: corh:t cenre:tT",
            "afor:c1,d1 aforh:tT dfor:e5, dforre:T dforp:",
            "spd:3",
            "spd:2,4",
            "spd:-1,-1,-1,-1,-1,-1,-1,1,",
            "linc:y",
            "kj:r ber:c tfr:w",
            "nj:n cj:c mj:j gj:r",
            "tfr:i",
            "tfr:d",
            "tfr:l ber:m",
        ] {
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
        for (k, v) in [("ks", "x"), ("cenh", "T"), ("cenhe", "K"), ("cenp", "t"), ("dim", "11"), ("ber", "x"), ("tfr", "n"), ("kj", "y"), ("cenh", "c"), ("corh", "tCK"), ("spd", "1,2,1,1,1,1,1,1"), ("cor", "z9"), ("cor", "l1"), ("spd", "1,2,3"), ("cens", "tTK"), ("corre", "tT")] {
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

    fn picture(rows: &[&str], to_move: Side) -> Position {
        Position::from_picture(rows, to_move)
    }

    /// OpenTafl Notation's Sea Battle, "center and corners not hostile, all
    /// pieces may move through and stop on the center and corners":
    /// `dim:9 esc:e ka:n cen: cenhe: cor:`. A soldier stops on e5, and a
    /// defender beside a1 is not taken against it.
    #[test]
    fn no_corners_and_no_throne() {
        let sea_battle = otn(TABLUT, "esc:e ka:n cen: cenhe: cor:");
        let tablut = Rules::from(TABLUT);
        let before = picture(
            &[".........", ".........", "....K....", ".........", "..X.....X", ".........", ".........", ".........", ".O......."],
            Side::Attackers,
        );
        assert!(sea_battle.destinations(&before, sq("i5")).contains(sq("e5")));
        assert!(!tablut.destinations(&before, sq("i5")).contains(sq("e5")));
        assert!(taken(&sea_battle, &before, "c5", "c1").is_empty());
        assert_eq!(taken(&tablut, &before, "c5", "c1"), [sq("b1")]);
    }

    /// OpenTafl's `cor`, "a list of spaces to treat as corner spaces, useful for
    /// e.g. alea evangelii with larger corner forts": the king escapes on b1,
    /// and no soldier stands on a2.
    #[test]
    fn corners_of_three_squares() {
        let forts = otn(BRANDUBH, "cor:a1,b1,a2,f1,g1,g2,a6,a7,b7,f7,g7,g6,");
        let before = picture(&[".......", ".......", ".......", "XK.....", ".......", ".......", "......."], Side::Defenders);
        let after = before.slide(Move::new(sq("b4"), sq("b1")));
        assert!(forts.king_has_escaped(&after));
        assert!(!Rules::from(BRANDUBH).king_has_escaped(&after));
        assert!(!forts.destinations(&before, sq("a4")).contains(sq("a2")));
        assert!(Rules::from(BRANDUBH).destinations(&before, sq("a4")).contains(sq("a2")));
    }

    /// `corh` naming the defenders only: an attacker on b1 is not taken against
    /// a1.
    #[test]
    fn corners_hostile_to_one_side() {
        let before = picture(&[".......", "..O....", ".......", "...K...", ".......", ".......", ".X....."], Side::Defenders);
        assert_eq!(taken(&Rules::from(BRANDUBH), &before, "c6", "c1"), [sq("b1")]);
        assert!(taken(&otn(BRANDUBH, "corh:TK"), &before, "c6", "c1").is_empty());
    }

    /// `cenre` without the king: once off the throne he may not stand on it
    /// again.
    #[test]
    fn a_king_who_may_not_return_to_the_throne() {
        let before = picture(&[".......", ".......", "...K...", ".......", ".......", ".X.....", "......."], Side::Defenders);
        assert!(Rules::from(BRANDUBH).destinations(&before, sq("d5")).contains(sq("d4")));
        assert!(!otn(BRANDUBH, "cenre:tT").destinations(&before, sq("d5")).contains(sq("d4")));
    }

    /// OpenTafl's RestrictedFortReentryTest, on Foteviken tablut's attacker
    /// fortresses with no re-entry (`aforre:`): the defender who reaches b4 may
    /// not step into the fortress on b5, and the attacker on a5, already in
    /// one, may.
    #[test]
    fn a_fortress_nobody_reenters() {
        let foteviken = otn(TABLUT, "cor: afor:a4,a5,a6,b5,d1,e1,f1,e2,i4,i5,i6,h5,d9,e9,f9,e8, aforre:");
        for (rules, enters) in [(foteviken, false), (Rules::from(TABLUT), true)] {
            let mut game = crate::Game::from_rules(rules, TABLUT.starting_position());
            game.play_wire("b5b3").unwrap();
            game.play_wire("e4b4").unwrap();
            assert_eq!(rules.destinations(game.position(), sq("b4")).contains(sq("b5")), enters);
            game.play_wire("a5b5").unwrap();
            assert!(rules.destinations(game.position(), sq("b5")).contains(sq("a5")));
        }
    }

    /// OpenTafl's defaults for fortresses: an attacker fortress "hostile to"
    /// the defenders (`aforh` `TCNKM`), a defender fortress open to the
    /// defenders only (`dforp`, `dfors` `TCNKM`).
    #[test]
    fn fortresses_hostile_and_closed() {
        let before = picture(&[".......", ".......", "..X....", "...K...", ".......", "..O....", "......."], Side::Attackers);
        assert!(taken(&Rules::from(BRANDUBH), &before, "c5", "c3").is_empty());
        assert_eq!(taken(&otn(BRANDUBH, "afor:c1,"), &before, "c5", "c3"), [sq("c2")]);
        let defenders = otn(BRANDUBH, "dfor:a3,b3,c3,");
        assert!(!defenders.destinations(&before, sq("c5")).contains(sq("c3")));
        assert!(defenders.destinations(&before, sq("c2")).contains(sq("c3")));
    }

    /// OpenTafl's SpeedLimitTest, Magpie's king of speed one
    /// (`spd:-1,-1,-1,-1,-1,-1,-1,1,`): on c4 he has three moves, where an
    /// unlimited king has six.
    #[test]
    fn a_king_of_speed_one() {
        let magpie = otn(BRANDUBH, "ks:m spd:-1,-1,-1,-1,-1,-1,-1,1,");
        assert_eq!(magpie.speed_limits, [None, None, Some(1)]);
        let start = BRANDUBH.starting_position();
        assert_eq!(magpie.destinations(&start, sq("a4")).count(), 4);
        let moved = start.slide(Move::new(sq("c4"), sq("c1"))).slide(Move::new(sq("d4"), sq("c4")));
        assert_eq!(magpie.destinations(&moved, sq("c4")).count(), 3);
        assert_eq!(Rules::from(BRANDUBH).destinations(&moved, sq("c4")).count(), 6);
    }

    /// OpenTafl's LinnaeanCaptureTest (its mercenaries as soldiers):
    /// `dim:7 ks:w cenh: cenhe: linc:y start:/3t3/3t3/3t3/tttKttt/3T3/2t4/3t3/`,
    /// and c6-d6 takes the defender on d5 against the king's throne.
    #[test]
    fn a_linnaean_capture() {
        let start = picture(&["...X...", "..X....", "...O...", "XXXKXXX", "...X...", "...X...", "...X..."], Side::Attackers);
        let linnaeus = otn(BRANDUBH, "ks:w cenh: cenhe: linc:y");
        assert_eq!(taken(&linnaeus, &start, "c6", "d6"), [sq("d5")]);
        assert!(taken(&otn(BRANDUBH, "ks:w cenh: cenhe:"), &start, "c6", "d6").is_empty());
    }
}
