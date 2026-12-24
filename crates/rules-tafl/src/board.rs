//! The board: its size, its squares, and sets of them.
//!
//! Tafl boards are odd-sided squares, from brandubh's 7×7 to Alea Evangelii's
//! 19×19, because the king starts in the exact centre and the game is about
//! getting him out. This crate plays every odd size between.
//!
//! **The index space is fixed at nineteen wide whatever the board is**, and
//! that is the whole trick that makes many sizes affordable. A square is still
//! `rank * 19 + file`, so `file()` and `rank()` are one division and a set of
//! squares is a fixed array of six machine words: 361 bits in 384. A 7×7 board
//! simply leaves files and ranks 7–18 empty and unreachable.
//!
//! The alternative was a stride that varied with the board, which would have
//! made every square's arithmetic depend on a value carried at run time and
//! every stored index ambiguous about which board it belonged to. This way the
//! only things that need to know the size are the ones that genuinely depend on
//! where the *edge* is: whether a square is on it, whether a step falls off it,
//! and which squares are the corners.
//!
//! **Why six words and not a set sized to the board.** A set is `Copy`, has no
//! heap, and every operation on it is six word operations whatever the board,
//! so a position stays a small value that is copied rather than shared, and
//! nothing allocates while moves are generated. Eleven squares wide fitted one
//! `u128`; nineteen needs three of them, and six `u64`s count and find bits with
//! the word size every target has.
//!
//! Nothing here knows a rule. What lives in this module is geometry.

use core::fmt;
use core::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign, BitXor, BitXorAssign};

/// How far apart two squares on the same file are: the width of the index
/// space, **not** the width of the board.
///
/// Fixed at nineteen for every size. See the module note for why.
pub const STRIDE: u8 = 19;

/// The largest board this crate plays, and the one the index space is sized
/// for: Alea Evangelii's.
pub const MAX_SIZE: u8 = 19;

/// How many indices there are. Not how many squares are in play on a small
/// board — that is `size * size`.
pub const SQUARES: usize = (STRIDE as usize) * (STRIDE as usize);

/// How many machine words a set of squares takes.
const WORDS: usize = SQUARES.div_ceil(64);

/// The board sizes: every odd side from seven to nineteen.
///
/// Brandubh is the Irish 7×7 game, tablut the Sámi 9×9 one that Linnaeus wrote
/// down in 1732, hnefatafl the 11×11 game every modern ruleset is built on, and
/// Alea Evangelii the 19×19 one of an Anglo-Saxon manuscript. Odd, because the
/// throne is the middle square and an even board has none.
pub const SIZES: [u8; 7] = [7, 9, 11, 13, 15, 17, 19];

/// A square, indexed from the bottom left: 0 is a1, 360 is s19.
///
/// Files are lettered a–s **including i**. Chess skips it to avoid confusion
/// with the numeral one; tafl notation does not ("no letters or numbers are
/// skipped", OpenTafl Notation §2), and matching what tafl players already
/// write is worth more here than matching chess.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Square(u16);

impl Square {
    /// # Panics
    /// If `index` is not on the board. Callers taking an index from outside
    /// must use [`Square::new`].
    pub const fn at(index: u16) -> Square {
        assert!((index as usize) < SQUARES, "not a square on this board");
        Square(index)
    }

    pub const fn new(index: u16) -> Option<Square> {
        if (index as usize) < SQUARES {
            Some(Square(index))
        } else {
            None
        }
    }

    /// A square from its coordinates, in the **index space** — so this admits
    /// any file and rank below [`STRIDE`], whatever board is being played.
    /// Whether the square is on a particular board is
    /// [`Square::is_on`].
    pub const fn from_file_rank(file: u8, rank: u8) -> Option<Square> {
        if file < STRIDE && rank < STRIDE {
            Some(Square(rank as u16 * STRIDE as u16 + file as u16))
        } else {
            None
        }
    }

    pub const fn index(self) -> u16 {
        self.0
    }

    pub const fn file(self) -> u8 {
        (self.0 % STRIDE as u16) as u8
    }

    pub const fn rank(self) -> u8 {
        (self.0 / STRIDE as u16) as u8
    }

    /// Whether this square exists on a board of `size`.
    ///
    /// The index space is nineteen wide whatever the board is, so on a 7×7
    /// board most indices name nothing. Anything taking a square from outside
    /// — a move off the wire, a position out of storage — has to ask.
    pub const fn is_on(self, size: u8) -> bool {
        self.file() < size && self.rank() < size
    }

    /// Whether this square is on an edge of the board.
    ///
    /// Worth a method because it is a *rule* in some rulesets — an edge escape
    /// — and because the encirclement test asks it constantly.
    pub const fn is_edge(self, size: u8) -> bool {
        let (file, rank) = (self.file(), self.rank());
        file == 0 || rank == 0 || file == size - 1 || rank == size - 1
    }

    /// The square `steps` away in a direction, or `None` if that leaves the
    /// board.
    ///
    /// Checked against the file as well as the index, because a rank wraps: one
    /// step east from k5 on an 11×11 board is l5 if you only add one.
    pub fn step(self, direction: Direction, steps: u8, size: u8) -> Option<Square> {
        let (df, dr) = direction.delta();
        let file = self.file() as i16 + df as i16 * steps as i16;
        let rank = self.rank() as i16 + dr as i16 * steps as i16;
        if !(0..size as i16).contains(&file) || !(0..size as i16).contains(&rank) {
            return None;
        }
        Square::from_file_rank(file as u8, rank as u8)
    }

    /// Reads `a1`-style notation. Files a–s, ranks 1–19.
    pub fn parse(text: &str) -> Option<Square> {
        let mut chars = text.chars();
        let file = chars.next()?.to_ascii_lowercase();
        if !file.is_ascii_lowercase() {
            return None;
        }
        let file = file as u8 - b'a';
        let rank: u8 = chars.as_str().parse().ok()?;
        if rank == 0 {
            return None;
        }
        Square::from_file_rank(file, rank - 1)
    }
}

impl fmt::Display for Square {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", (b'a' + self.file()) as char, self.rank() + 1)
    }
}

impl fmt::Debug for Square {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self}")
    }
}

/// The four directions a piece moves in.
///
/// Four rather than eight: **every piece in every tafl variant moves like a
/// rook.** There are no diagonals anywhere in the game — not in movement, not
/// in capture, not in the escape conditions. That is worth stating because it
/// is the single biggest structural difference from chess, and it makes a lot
/// of what follows simpler than its chess equivalent.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Direction {
    North,
    South,
    East,
    West,
}

impl Direction {
    pub const ALL: [Direction; 4] = [
        Direction::North,
        Direction::South,
        Direction::East,
        Direction::West,
    ];

    /// The two axes, as pairs of opposed directions.
    ///
    /// Capture is by custody — a piece caught between two enemies — so the
    /// question is always asked of an axis rather than of a direction.
    pub const AXES: [(Direction, Direction); 2] = [
        (Direction::North, Direction::South),
        (Direction::East, Direction::West),
    ];

    pub const fn delta(self) -> (i8, i8) {
        match self {
            Direction::North => (0, 1),
            Direction::South => (0, -1),
            Direction::East => (1, 0),
            Direction::West => (-1, 0),
        }
    }

    pub const fn opposite(self) -> Direction {
        match self {
            Direction::North => Direction::South,
            Direction::South => Direction::North,
            Direction::East => Direction::West,
            Direction::West => Direction::East,
        }
    }
}

/// A set of squares, held as six machine words.
///
/// 361 squares in 384 bits, with the top 23 unused. Nothing makes a bit outside
/// the board: [`Bitboard::complement`] takes the board's size, and there is no
/// `Not`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Bitboard([u64; WORDS]);

impl Bitboard {
    pub const EMPTY: Bitboard = Bitboard([0; WORDS]);

    /// Every square on a board of `size`, and nothing else.
    ///
    /// **Not a contiguous run of bits**: on a 7×7 board the live squares are
    /// seven runs of seven, nineteen bits apart. A table built at compile time.
    pub const fn board(size: u8) -> Bitboard {
        if size as usize >= BOARDS.len() {
            return Bitboard::EMPTY;
        }
        BOARDS[size as usize]
    }

    const fn board_of(size: u8) -> Bitboard {
        let mut set = Bitboard::EMPTY;
        let mut rank = 0u8;
        while rank < size {
            let mut file = 0u8;
            while file < size {
                if let Some(square) = Square::from_file_rank(file, rank) {
                    set = set.with(square);
                }
                file += 1;
            }
            rank += 1;
        }
        set
    }

    /// This set's complement **within a board of `size`**, so no bit outside
    /// the board can become a square that does not exist.
    ///
    /// A method rather than `Not`, because the answer depends on the board
    /// and an operator cannot take a second argument. That is a feature: `!set`
    /// on a 7×7 board would silently set hundreds of bits that are not squares,
    /// and anything iterating afterwards would walk them.
    pub const fn complement(self, size: u8) -> Bitboard {
        let board = Bitboard::board(size);
        let mut words = [0; WORDS];
        let mut i = 0;
        while i < WORDS {
            words[i] = !self.0[i] & board.0[i];
            i += 1;
        }
        Bitboard(words)
    }

    /// The squares of this set that are not in `other`.
    pub const fn minus(self, other: Bitboard) -> Bitboard {
        let mut words = self.0;
        let mut i = 0;
        while i < WORDS {
            words[i] &= !other.0[i];
            i += 1;
        }
        Bitboard(words)
    }

    pub const fn from_square(square: Square) -> Bitboard {
        Bitboard::EMPTY.with(square)
    }

    pub const fn contains(self, square: Square) -> bool {
        let i = square.index() as usize;
        self.0[i / 64] & (1 << (i % 64)) != 0
    }

    pub const fn is_empty(self) -> bool {
        let mut i = 0;
        while i < WORDS {
            if self.0[i] != 0 {
                return false;
            }
            i += 1;
        }
        true
    }

    pub const fn count(self) -> u32 {
        let (mut n, mut i) = (0, 0);
        while i < WORDS {
            n += self.0[i].count_ones();
            i += 1;
        }
        n
    }

    pub const fn with(self, square: Square) -> Bitboard {
        let i = square.index() as usize;
        let mut words = self.0;
        words[i / 64] |= 1 << (i % 64);
        Bitboard(words)
    }

    pub const fn without(self, square: Square) -> Bitboard {
        let i = square.index() as usize;
        let mut words = self.0;
        words[i / 64] &= !(1 << (i % 64));
        Bitboard(words)
    }

    pub const fn first(self) -> Option<Square> {
        let mut i = 0;
        while i < WORDS {
            if self.0[i] != 0 {
                return Square::new((i * 64) as u16 + self.0[i].trailing_zeros() as u16);
            }
            i += 1;
        }
        None
    }
}

/// The six word operations of a set operator, written out: they are the inner
/// loop of move generation.
macro_rules! words {
    ($trait:ident, $method:ident, $assign:ident, $assign_method:ident, $op:tt) => {
        impl $trait for Bitboard {
            type Output = Bitboard;
            fn $method(mut self, other: Bitboard) -> Bitboard {
                self.$assign_method(other);
                self
            }
        }

        impl $assign for Bitboard {
            fn $assign_method(&mut self, other: Bitboard) {
                let (a, b) = (&mut self.0, other.0);
                a[0] $op b[0];
                a[1] $op b[1];
                a[2] $op b[2];
                a[3] $op b[3];
                a[4] $op b[4];
                a[5] $op b[5];
            }
        }
    };
}

const _: () = assert!(WORDS == 6, "the operators below are written out for six words");

words!(BitOr, bitor, BitOrAssign, bitor_assign, |=);
words!(BitAnd, bitand, BitAndAssign, bitand_assign, &=);
words!(BitXor, bitxor, BitXorAssign, bitxor_assign, ^=);

/// Every board's squares, by its size, worked out once when the crate is built.
const BOARDS: [Bitboard; MAX_SIZE as usize + 1] = {
    let mut boards = [Bitboard::EMPTY; MAX_SIZE as usize + 1];
    let mut size = 0;
    while size <= MAX_SIZE {
        boards[size as usize] = Bitboard::board_of(size);
        size += 1;
    }
    boards
};

impl Iterator for Bitboard {
    type Item = Square;

    fn next(&mut self) -> Option<Square> {
        let square = self.first()?;
        *self = self.without(square);
        Some(square)
    }
}

impl fmt::Debug for Bitboard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Printed the way the board looks, because a bitboard bug is almost
        // always a geometry bug and reading it as a number will not show you.
        // The whole index space, not one board: a bitboard does not know which
        // size it belongs to, and a debug print that hid bits outside the
        // current board would hide exactly the bug it exists to show.
        for rank in (0..STRIDE).rev() {
            for file in 0..STRIDE {
                let square = Square::from_file_rank(file, rank).expect("on the board");
                f.write_str(if self.contains(square) { "x" } else { "." })?;
            }
            writeln!(f)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squares_index_from_the_bottom_left() {
        assert_eq!(Square::at(0).to_string(), "a1");
        assert_eq!(Square::at(200).to_string(), "k11");
        assert_eq!(Square::at(360).to_string(), "s19");
        // The centre of an 11×11 board, where the king starts in hnefatafl.
        assert_eq!(Square::from_file_rank(5, 5).unwrap().to_string(), "f6");
    }

    #[test]
    fn the_file_letters_include_i() {
        // Chess skips it; tafl does not, and matching what players write is
        // worth more than matching chess.
        assert_eq!(Square::from_file_rank(8, 0).unwrap().to_string(), "i1");
        assert_eq!(Square::parse("i1"), Square::from_file_rank(8, 0));
    }

    #[test]
    fn notation_round_trips_for_every_square() {
        for index in 0..SQUARES as u16 {
            let square = Square::at(index);
            assert_eq!(Square::parse(&square.to_string()), Some(square));
        }
    }

    #[test]
    fn nonsense_notation_is_none_rather_than_a_square() {
        for text in ["", "a", "a0", "a20", "t1", "z9", "1a", "aa", "a-1", "🙂"] {
            assert_eq!(Square::parse(text), None, "parsed {text:?}");
        }
    }

    #[test]
    fn stepping_off_the_board_is_none_rather_than_a_wrap() {
        // The bug this forbids: adding one to k5's index gives a6, which is a
        // real square and the wrong answer.
        let east_edge = Square::parse("k5").unwrap();
        assert_eq!(east_edge.step(Direction::East, 1, 11), None);
        assert_eq!(
            east_edge.step(Direction::West, 1, 11),
            Square::parse("j5"),
            "and one step back is on the same rank"
        );

        let corner = Square::parse("a1").unwrap();
        assert_eq!(corner.step(Direction::South, 1, 11), None);
        assert_eq!(corner.step(Direction::West, 1, 11), None);
    }

    #[test]
    fn edges_are_the_outer_ring() {
        assert_eq!(
            (0..SQUARES as u16)
                .map(Square::at)
                .filter(|&s| s.is_on(11) && s.is_edge(11))
                .count(),
            // Four sides of eleven, less the four corners counted twice.
            4 * 11 - 4
        );
        assert!(Square::parse("a1").unwrap().is_edge(11));
        assert!(Square::parse("f1").unwrap().is_edge(11));
        assert!(!Square::parse("b2").unwrap().is_edge(11));
        assert!(!Square::parse("f6").unwrap().is_edge(11));
    }

    #[test]
    fn a_bitboard_holds_exactly_the_board_it_is_asked_about() {
        for size in SIZES {
            assert_eq!(Bitboard::board(size).count(), (size as u32) * (size as u32));
            // The bits outside the board must never appear. Complementing is
            // where they would, which is why `complement` takes a size and
            // there is no `Not`.
            assert_eq!(
                Bitboard::EMPTY.complement(size).count(),
                (size as u32) * (size as u32)
            );
            assert_eq!(Bitboard::board(size).complement(size), Bitboard::EMPTY);
        }
    }

    /// The property that makes one index space serve three boards: a small
    /// board's squares are a **subset** of a large one's, at the same indices.
    /// Without it a stored square would mean different things on different
    /// boards, and a stored brandubh game would replay as nonsense.
    #[test]
    fn a_smaller_board_is_a_subset_of_a_larger_one() {
        for pair in SIZES.windows(2) {
            let (small, large) = (pair[0], pair[1]);
            let inside = Bitboard::board(small) & Bitboard::board(large);
            assert_eq!(inside, Bitboard::board(small), "{small} inside {large}");
        }
        // And a1 is index 0 on every one of them.
        for size in SIZES {
            assert!(Bitboard::board(size).contains(Square::at(0)));
            assert!(Square::at(0).is_on(size));
        }
    }

    #[test]
    fn the_edge_moves_with_the_board() {
        // g7 is the far corner of a brandubh board and an interior square on
        // every larger one. This is the single fact the whole refactor turns
        // on, and getting it backwards would make a 7x7 king unable to escape.
        let corner_of_seven = Square::parse("g7").unwrap();
        assert!(corner_of_seven.is_edge(7));
        assert!(!corner_of_seven.is_edge(9));
        assert!(!corner_of_seven.is_edge(11));
        assert_eq!(corner_of_seven.step(Direction::East, 1, 7), None);
        assert!(corner_of_seven.step(Direction::East, 1, 9).is_some());
    }

    #[test]
    fn the_throne_is_the_middle_of_whatever_board_it_is_on() {
        use crate::position::{corners, throne};
        assert_eq!(throne(7).to_string(), "d4");
        assert_eq!(throne(9).to_string(), "e5");
        assert_eq!(throne(11).to_string(), "f6");
        assert_eq!(
            corners(7).map(|square| square.to_string()),
            ["a1", "g1", "a7", "g7"]
        );
        assert_eq!(
            corners(11).map(|square| square.to_string()),
            ["a1", "k1", "a11", "k11"]
        );
    }

    #[test]
    fn a_bitboard_iterates_its_squares_in_order() {
        let set = Bitboard::EMPTY
            .with(Square::at(360))
            .with(Square::at(0))
            .with(Square::at(63))
            .with(Square::at(64))
            .with(Square::at(200));
        assert_eq!(
            set.collect::<Vec<_>>(),
            [Square::at(0), Square::at(63), Square::at(64), Square::at(200), Square::at(360)]
        );
    }


    /// The largest boards. OpenTafl Notation letters files "starting at 'a' and
    /// '1' and using as many letters and numbers as required" (§2), so the far
    /// corner of Alea Evangelii's 19×19 board is s19 and its throne j10.
    #[test]
    fn the_large_boards_have_their_own_edges_thrones_and_corners() {
        use crate::position::{corners, throne};
        assert_eq!(throne(13).to_string(), "g7");
        assert_eq!(throne(15).to_string(), "h8");
        assert_eq!(throne(19).to_string(), "j10");
        assert_eq!(corners(13).map(|s| s.to_string()), ["a1", "m1", "a13", "m13"]);
        assert_eq!(corners(19).map(|s| s.to_string()), ["a1", "s1", "a19", "s19"]);
        let s19 = Square::parse("s19").unwrap();
        assert!(s19.is_edge(19) && !s19.is_on(17));
        assert_eq!(s19.step(Direction::East, 1, 19), None);
        assert_eq!(s19.step(Direction::North, 1, 19), None);
        // m13 is the corner of a 13×13 board and an interior square of a 15×15.
        let m13 = Square::parse("m13").unwrap();
        assert!(m13.is_edge(13) && !m13.is_edge(15));
    }

    /// Why the set is fast: a fixed six words, `Copy`, no heap, whatever the
    /// board. A position copied for every move tried stays a small value.
    #[test]
    fn a_set_of_squares_is_six_words_whatever_the_board() {
        assert_eq!(core::mem::size_of::<Bitboard>(), 6 * 8);
        assert!(core::mem::size_of::<crate::Position>() <= 7 * 48 + 8);
        for size in SIZES {
            assert_eq!(Bitboard::board(size).count(), u32::from(size) * u32::from(size));
        }
        // The last index sits in the last word, and nothing past it is a square.
        assert_eq!(Bitboard::board(19).first(), Some(Square::at(0)));
        assert!(Bitboard::board(19).contains(Square::at(360)));
        assert_eq!(Square::new(361), None);
    }

    #[test]
    fn axes_are_pairs_of_opposites() {
        // Capture is by custody, so every capture question is asked of an axis.
        for (one, other) in Direction::AXES {
            assert_eq!(one.opposite(), other);
            assert_eq!(other.opposite(), one);
        }
    }
}
