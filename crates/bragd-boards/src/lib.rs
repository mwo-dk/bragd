//! Interactive board views of game files, for a host program that draws them: a board's cells
//! with pieces and marks, the moves, stepping through them, picking a piece and then its target
//! (with a question where there is a choice), and a file's games and opening-tree rows by range.
//!
//! Plain types and functions only, over `bragd-gamefiles` (the readers, the games table and the
//! position index) and the `rules-*` crates (the rules). There are no trait objects, no
//! callbacks and no threads: the host calls a function and reads a plain value back, and writes
//! whatever adapter its own screens need.
//!
//! | Part | Type | How it is used |
//! |---|---|---|
//! | One game | [`Game`] | [`Game::apply`] an [`Event`], then [`Game::view`] borrows the [`View`], whose buffers are reused |
//! | A file's games | [`Games`] | [`Games::more`] reads on through the file; [`Games::count`] is "at least" until it is done; [`Games::rows`] by range; [`Games::game`] by number; [`Games::keep`] keeps the rows in the host's files; [`Games::stream`] reads a source that only streams |
//! | Opening tree and position search | [`Games::tree`], [`Games::reaching`] | From a position index the host built with `bragd_gamefiles::chess::positions`, handed over by [`Games::set_index`]; none before |
//! | Playing on from a FEN, saving a line or a review | [`play`] | [`play::moves`], [`play::play`] (an engine's UCI move as SAN and the position after), [`play::line_pgn`], [`play::annotated_pgn`] |
//! | Counting the work | [`Work`] | Plain `u64` counters, read through [`Game::work`] and [`Games::work`] |
//!
//! Every byte comes through the host's own source (`Read + Seek`, or `Read` for a stream) and
//! files; nothing here opens a path,
//! reads a clock or goes on the network. Every byte is untrusted: no input makes a function
//! here panic.

mod game;
mod games;
mod pieces;
pub mod play;

pub use game::Game;
// The trees `Game::tree` and `Game::go_tree` lend, as their readers make them.
pub use bragd_gamefiles::{chess::pgn, go};
pub use games::{Games, Limits};

/// The Game family a board belongs to, which names its pieces (`"chess:wN"`) and its look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Family {
    #[default]
    Chess,
    Shogi,
    Xiangqi,
    Draughts,
    Go,
}

impl Family {
    /// The family's name as a piece name starts with it: `"chess"` in `"chess:wN"`.
    pub fn name(self) -> &'static str {
        match self {
            Family::Chess => "chess",
            Family::Shogi => "shogi",
            Family::Xiangqi => "xiangqi",
            Family::Draughts => "draughts",
            Family::Go => "go",
        }
    }

    /// Where its pieces stand: in cells (chess, shogi, draughts) or on the points where lines
    /// cross (Go, xiangqi).
    pub fn on(self) -> On {
        match self {
            Family::Go | Family::Xiangqi => On::Points,
            _ => On::Cells,
        }
    }
}

/// Where a board's pieces stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum On {
    #[default]
    Cells,
    Points,
}

/// Marks on a cell, as bit flags: [`Marks::SELECTED`] and the rest. Each host draws them its
/// own way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Marks(pub u8);

impl Marks {
    /// The piece picked.
    pub const SELECTED: u8 = 1;
    /// Where the piece picked can go.
    pub const TARGET: u8 = 2;
    /// The last move's cells: where it came from and where it went.
    pub const LAST: u8 = 4;
    /// A king in check.
    pub const CHECK: u8 = 8;
    /// A piece the side to move can move, or a point it can play on: what a pick may start with.
    pub const PICKABLE: u8 = 16;

    pub fn has(self, flag: u8) -> bool {
        self.0 & flag != 0
    }
}

/// One cell or point of the board, as drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    /// The piece on it, named `family:code` (`"chess:wN"`, `"shogi:+R"`, `"xiangqi:rC"`,
    /// `"go:b"`, `"draughts:wK"`); `None` when it is empty.
    pub piece: Option<&'static str>,
    pub marks: Marks,
}

/// What the host shows of a game: the board as drawn (flipped or not), the line of moves and
/// the place in it, the moves that go on from here, the comment, and a question when a pick
/// needs an answer. [`Game::view`] lends it; its vectors are emptied and filled again on each
/// event, never made anew.
#[derive(Clone, Debug, Default)]
pub struct View {
    pub family: Family,
    pub on: On,
    pub columns: u8,
    pub rows: u8,
    /// `columns` × `rows` cells, row by row from the top as drawn.
    pub cells: Vec<Cell>,
    /// Edge labels: along the bottom, left to right as drawn (a to h; shogi 9 to 1).
    pub files: Vec<&'static str>,
    /// Along the side, top to bottom as drawn (8 to 1; shogi 一 to 九).
    pub ranks: Vec<&'static str>,
    /// Pieces in hand (shogi): the first player's, then the second's, each a piece name and a
    /// count. Empty for the other families.
    pub hands: [Vec<(&'static str, u8)>; 2],
    /// Drawn from the second player's side.
    pub flipped: bool,
    /// The line shown: its moves' node numbers, first move first ([`Game::label`] names each).
    /// The main line, or the variation the shown position is in, each followed to its end.
    pub line: Vec<u32>,
    /// The place in `line`: 0 is the position before its first move, n after `line[n - 1]`.
    pub step: u32,
    /// The moves that go on from the position shown, when there is more than one: node numbers,
    /// the line's own first. [`Event::Branch`] takes one.
    pub branches: Vec<u32>,
    /// The comment at the position shown (before the game's first move: the game's own).
    pub comment: String,
    /// A question the last pick asked: the options, each a piece name. Which piece a pawn
    /// promotes to (`"chess:wQ"`, the queen first), whether a shogi piece promotes
    /// (`"shogi:+B"`, then `"shogi:B"`), or which capture path a draughts piece takes (the
    /// piece as it lands, once per path; [`Game::option_text`] writes each path). Empty when
    /// there is none. [`Event::Answer`] answers it.
    pub options: Vec<&'static str>,
    /// The game's tags, as the file writes them (`White`, `Black`, `Event`, …).
    pub tags: Vec<(String, String)>,
    /// `1-0`, `0-1`, `1/2-1/2`, or `*`.
    pub result: String,
    /// The squares (`from == to`) and arrows that the comment at the position shown draws
    /// (`[%csl Gd4]`, `[%cal Re2e4]`), as drawn cells. Chess only; empty for the other families.
    pub marks_drawn: Vec<Arrow>,
}

/// A coloured square or an arrow drawn by a comment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Arrow {
    /// Cells, as indices into [`View::cells`] (flipping already applied).
    pub from: u32,
    pub to: u32,
    /// `G`, `R`, `Y` or `B`.
    pub colour: char,
}

/// A user's input to a game. [`Game::apply`] takes it and says whether the view changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// So many moves forward (negative: back) in the line shown, stopping at its ends.
    Step(i32),
    /// The start of the line, and its end.
    First,
    Last,
    /// The position at a step of the line shown (as [`View::step`] counts).
    Go(u32),
    /// The move `View::branches[i]`.
    Branch(u32),
    /// A cell picked, by its index in [`View::cells`]: a piece to move, or where the piece
    /// picked goes. In Go, the point to play. Past the cells, a shogi piece in hand:
    /// `cells.len() + i`, `i` counting the first player's hand and then the second's
    /// ([`Game::hand_marks`]).
    Pick(u32),
    /// The answer to the view's question, by its index in [`View::options`]; `None` (Esc) goes
    /// back to the view before the pick.
    Answer(Option<u32>),
    /// Turn the board round.
    Flip,
}

/// Work done, counted: what a host's speed test compares, with no clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Work {
    /// Games listed by the pass over a file (their tags and first moves read).
    pub games_listed: u64,
    /// Games read in full and played out.
    pub games_parsed: u64,
    /// Moves played: by reading a game (its moves and variations) and by the user.
    pub moves_played: u64,
    /// Blocks of postings and records of the opening tree read from the position index.
    pub index_reads: u64,
    /// Rows of the opening tree made.
    pub tree_rows: u64,
}

/// How many there are: exact, or at least so many while a file is still being read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    pub n: u64,
    pub exact: bool,
}
