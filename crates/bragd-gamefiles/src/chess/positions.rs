//! A games table's position index: every position the games reach in their first moves (15, 30,
//! or the whole game), each with the games that reach it and the move each played there. From it
//! the opening tree (`tree`): for a position, each next move with its games, White's wins, draws
//! and Black's wins, the average Elo and the best-rated player of the side making it, and the
//! first and last year it was played; and the games that reach the position (`Index::reaching`).
//!
//! A position is its key: chess's Polyglot key (`polyglot::key`: the pieces, the side to move,
//! castling and an en passant capture that can be made), so move orders that meet are one
//! position; a xiangqi position's is the first 8 bytes of the BLAKE3 hash of its FEN (the board
//! and the side to move).
//!
//! What this module makes and reads, all little-endian, no header (the caller keeps `FORM` with
//! them, and builds again when it differs):
//!
//! - `postings`: every (position, game, move) once, sorted, in blocks of `BLOCK` entries
//!   (`Writer`, `read_block`): a block is its byte length and count (u32 each), then its
//!   entries, each from the one before it (the first from zero): the position's distance as a
//!   varint; the game's distance when the position is the same, else the game, as a varint;
//!   the move's code (u16).
//! - `blocks`: each block's first position and its place in `postings` (u64 each, 16 bytes a
//!   block).
//! - `tree`: for each position that `HOT` entries or more reach, each move's sums (`Sums`,
//!   `SUMS` bytes), sorted by position and code, the position's own (`REACH`) last.
//!
//! A move's code is chess's `from | to << 6 | promotion << 12` (squares a1 = 0 to h8 = 63,
//! castling as the king going to its rook's square, promotion 1 knight, 2 bishop, 3 rook,
//! 4 queen), xiangqi's `from | to << 7` (cells `x + 9y`, rows from Black's side); `END` where a
//! game ends or the index stops; with `BLACK` set for Black's move.
//!
//! The caller reads the games and keeps the files: this module plays the games out (`walk`),
//! writes sorted runs (`Writer`), merges them (`merge`, `merge_to`) with the trees (`TreePart`),
//! and reads an index back from any sources (`Index`).

use std::collections::BinaryHeap;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use rules_chess::{CastlingNotation, Color, Move, Position, Role};
use serde::Serialize;

use super::lex::{Movetext, Tok};
use super::pgn::{self, Rules, Word};
use super::table::Rec;
use crate::Source;

/// The form of what this module writes: kept by the caller with the files, an index of another
/// form is not read, and is built again.
pub const FORM: u32 = 1;
/// Entries a block of `postings`.
pub const BLOCK: usize = 4096;
/// A position this many entries reach has its tree kept in `tree`.
pub const HOT: usize = 32;
/// The move code of a game that ends there (or where the index stops): it reaches the position.
pub const END: u16 = 0x7FFE;
/// The code of the sums of all games reaching a position, in `tree`.
pub const REACH: u16 = 0xFFFF;
/// The side bit of a move code: Black's move.
pub const BLACK: u16 = 0x8000;
/// A `tree` record's bytes.
pub const SUMS: usize = 48;

/// Half-moves the index takes of each game at `depth` moves; 0 is the whole game.
pub fn plies(depth: u32) -> usize {
    if depth == 0 { usize::MAX } else { depth as usize * 2 }
}

// ---------------------------------------------------------------- the games' positions

/// How a kind of game is played out for the index: chess (`Chess`) or xiangqi (`Xiangqi`).
pub trait Kind {
    type B: Clone;
    /// The position a game starts from: its FEN tag's, else the start position.
    fn start(&self, fen: Option<&str>) -> Option<Self::B>;
    /// The move a word of the movetext is, if it is one.
    fn move_word<'a>(&self, w: &'a str) -> Option<&'a str>;
    /// The move `san` played on `b`: the board after it and the move's code (no side bit).
    fn step(&self, b: &Self::B, san: &str) -> Option<(Self::B, u16)>;
    fn key(&self, b: &Self::B) -> u64;
    fn black(&self, b: &Self::B) -> bool;
    /// The move `code` on `b`, as it is shown and played: SAN, UCI, the position after it.
    fn shown(&self, b: &Self::B, code: u16) -> Option<(String, String, String)>;
}

/// Chess, by `rules_chess`.
pub struct Chess;

fn chess_code(m: Move) -> u16 {
    let promo = match m.promotion_role() {
        None => 0,
        Some(Role::Knight) => 1,
        Some(Role::Bishop) => 2,
        Some(Role::Rook) => 3,
        Some(_) => 4,
    };
    m.from().index() as u16 | (m.to().index() as u16) << 6 | promo << 12
}

impl Kind for Chess {
    type B = Position;

    fn start(&self, fen: Option<&str>) -> Option<Position> {
        match fen {
            Some(f) => pgn::board(f),
            None => Some(Position::starting()),
        }
    }

    fn move_word<'a>(&self, w: &'a str) -> Option<&'a str> {
        match pgn::word(w) {
            Word::Move(san, _) => Some(san),
            _ => None,
        }
    }

    fn step(&self, b: &Position, san: &str) -> Option<(Position, u16)> {
        let m = pgn::san_move(b, san)?;
        Some((b.make_move(m), chess_code(m)))
    }

    fn key(&self, b: &Position) -> u64 {
        super::polyglot::key(b)
    }

    fn black(&self, b: &Position) -> bool {
        b.side_to_move() == Color::Black
    }

    fn shown(&self, b: &Position, code: u16) -> Option<(String, String, String)> {
        // The legal move of that code, if there is one.
        let m = b.legal_moves().into_iter().find(|&m| chess_code(m) == code)?;
        let after = b.make_move(m);
        Some((pgn::san(b, m), m.to_uci(CastlingNotation::KingDestination), pgn::fen(&after)))
    }
}

/// Xiangqi, by `rules_xiangqi`.
pub struct Xiangqi;

/// A xiangqi position as the index plays it out: the board and its FEN.
#[derive(Clone)]
pub struct XiangqiBoard(<crate::xiangqi::Xiangqi as Rules>::Board, String);

/// A xiangqi cell (`x + y × 9`, rows from Black's side) in ICCS: `h2`.
fn iccs(cell: u16) -> String {
    format!("{}{}", (b'a' + (cell % 9) as u8) as char, 9 - cell / 9)
}

impl Kind for Xiangqi {
    type B = XiangqiBoard;

    fn start(&self, fen: Option<&str>) -> Option<Self::B> {
        let tags: Vec<(String, String)> = fen.map(|f| ("FEN".to_string(), f.to_string())).into_iter().collect();
        let (b, fen) = crate::xiangqi::Xiangqi.start(&tags, "");
        Some(XiangqiBoard(b, fen))
    }

    fn move_word<'a>(&self, w: &'a str) -> Option<&'a str> {
        match crate::xiangqi::Xiangqi.word(w) {
            Word::Move(san, _) => Some(san),
            _ => None,
        }
    }

    fn step(&self, b: &Self::B, san: &str) -> Option<(Self::B, u16)> {
        let (nb, fen, from, to) = crate::xiangqi::Xiangqi.play(&b.0, san)?;
        Some((XiangqiBoard(nb, fen), from? as u16 | (to? as u16) << 7))
    }

    fn key(&self, b: &Self::B) -> u64 {
        let h = blake3::hash(b.1.as_bytes());
        u64::from_le_bytes(h.as_bytes()[..8].try_into().expect("8 bytes"))
    }

    fn black(&self, b: &Self::B) -> bool {
        b.1.ends_with(" b")
    }

    fn shown(&self, b: &Self::B, code: u16) -> Option<(String, String, String)> {
        let (from, to) = (code & 127, (code >> 7) & 127);
        if from >= 90 || to >= 90 {
            return None;
        }
        let mv = format!("{}{}", iccs(from), iccs(to));
        let (_, fen, ..) = crate::xiangqi::Xiangqi.play(&b.0, &mv)?;
        Some((mv.clone(), mv, fen))
    }
}

/// The positions of the game `text`'s main line, up to `plies` half-moves: each with the move
/// played there (its side bit set for Black's), then the last one reached with `END`. A move
/// that cannot be played ends the line there; a start position that cannot be read gives none.
pub fn walk<K: Kind>(k: &K, text: &str, plies: usize, mut each: impl FnMut(u64, u16)) {
    let mut rest = text;
    let mut fen = None;
    loop {
        let t = rest.trim_start_matches('\u{feff}').trim_start();
        if !t.starts_with('[') {
            rest = t;
            break;
        }
        let end = t.find('\n').unwrap_or(t.len());
        if let Some((name, value)) = pgn::tag_pair(&t[..end])
            && name.eq_ignore_ascii_case("FEN")
        {
            fen = Some(value);
        }
        rest = &t[end..];
    }
    let Some(mut b) = k.start(fen.as_deref()) else { return };
    let mut depth = 0u32;
    let mut played = 0;
    for tok in Movetext::new(rest, false) {
        match tok {
            Tok::Open => depth += 1,
            Tok::Close => depth = depth.saturating_sub(1),
            Tok::Word(w) if depth == 0 => {
                let Some(san) = k.move_word(w) else { continue };
                if played >= plies {
                    break;
                }
                let Some((nb, code)) = k.step(&b, san) else { break };
                each(k.key(&b), code | if k.black(&b) { BLACK } else { 0 });
                b = nb;
                played += 1;
            }
            _ => {}
        }
    }
    each(k.key(&b), END | if k.black(&b) { BLACK } else { 0 });
}

/// The key of the position `fen`, as the index of a file of `format` keys it.
pub fn key_of(format: super::Format, fen: &str) -> Option<u64> {
    match format {
        super::Format::Xiangqi => Xiangqi.start(Some(fen)).map(|b| Xiangqi.key(&b)),
        _ => Chess.start(Some(fen)).map(|b| Chess.key(&b)),
    }
}

/// The Polyglot keys of the positions `g` reaches on its main line, each once, sorted.
pub fn main_line_keys(g: &pgn::Game) -> Vec<u64> {
    let mut keys: Vec<u64> = g.main_line().iter().map_while(|&i| g.nodes[i as usize].fen.as_deref().and_then(pgn::board)).map(|b| super::polyglot::key(&b)).collect();
    keys.sort_unstable();
    keys.dedup();
    keys
}

/// What the index needs of a game's row: the Elos, the year, the result.
#[derive(Clone, Copy, Debug, Default)]
pub struct Info {
    pub white_elo: u16,
    pub black_elo: u16,
    pub year: u16,
    /// 1 White won, 2 Black won, 3 a draw (`Rec::result`).
    pub result: u8,
}

impl Info {
    pub fn of(r: &Rec) -> Info {
        Info { white_elo: r.white_elo, black_elo: r.black_elo, year: (r.date / 10000).min(u16::MAX as u32) as u16, result: r.result }
    }
}

/// A move's sums at a position, or the position's own (`REACH`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sums {
    pub code: u16,
    pub games: u32,
    pub white: u32,
    pub draws: u32,
    pub black: u32,
    pub elo_sum: u64,
    pub elo_n: u32,
    pub first: u16,
    pub last: u16,
    pub best_elo: u16,
    /// The game of the best-rated player making the move, `u32::MAX` for none.
    pub best_game: u32,
}

impl Sums {
    pub fn new(code: u16) -> Sums {
        Sums { code, best_game: u32::MAX, ..Sums::default() }
    }

    /// Game `g` played the move: its result and year, and the Elo of the side making the move.
    pub fn add(&mut self, g: u32, i: &Info) {
        self.games += 1;
        match i.result {
            1 => self.white += 1,
            2 => self.black += 1,
            3 => self.draws += 1,
            _ => {}
        }
        if i.year > 0 {
            self.first = if self.first == 0 { i.year } else { self.first.min(i.year) };
            self.last = self.last.max(i.year);
        }
        let elo = if self.code & BLACK != 0 { i.black_elo } else { i.white_elo };
        if elo > 0 {
            self.elo_sum += elo as u64;
            self.elo_n += 1;
            if elo > self.best_elo {
                (self.best_elo, self.best_game) = (elo, g);
            }
        }
    }

    /// Its `tree` record for position `key`: key (8), code (2), games, white, draws, black (4
    /// each), Elo sum (8), Elos (4), first and last year, best Elo (2 each), best game (4).
    pub fn put(&self, key: u64, b: &mut [u8; SUMS]) {
        b[..8].copy_from_slice(&key.to_le_bytes());
        b[8..10].copy_from_slice(&self.code.to_le_bytes());
        for (i, v) in [self.games, self.white, self.draws, self.black].into_iter().enumerate() {
            b[10 + 4 * i..14 + 4 * i].copy_from_slice(&v.to_le_bytes());
        }
        b[26..34].copy_from_slice(&self.elo_sum.to_le_bytes());
        b[34..38].copy_from_slice(&self.elo_n.to_le_bytes());
        b[38..40].copy_from_slice(&self.first.to_le_bytes());
        b[40..42].copy_from_slice(&self.last.to_le_bytes());
        b[42..44].copy_from_slice(&self.best_elo.to_le_bytes());
        b[44..48].copy_from_slice(&self.best_game.to_le_bytes());
    }

    /// The position and sums of a record `put` wrote.
    pub fn get(b: &[u8; SUMS]) -> (u64, Sums) {
        let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
        let u64_at = |i: usize| u64::from_le_bytes(b[i..i + 8].try_into().expect("8 bytes"));
        let s = Sums {
            code: u16_at(8),
            games: u32_at(10),
            white: u32_at(14),
            draws: u32_at(18),
            black: u32_at(22),
            elo_sum: u64_at(26),
            elo_n: u32_at(34),
            first: u16_at(38),
            last: u16_at(40),
            best_elo: u16_at(42),
            best_game: u32_at(44),
        };
        (u64_at(0), s)
    }
}

// ---------------------------------------------------------------- entries

/// An entry: position, game, move code, sorted in that order.
pub type Entry = u128;

pub fn entry(key: u64, game: u32, code: u16) -> Entry {
    (key as u128) << 64 | (game as u128) << 16 | code as u128
}

/// An entry's position, game and move code.
pub fn parts(e: Entry) -> (u64, u32, u16) {
    ((e >> 64) as u64, (e >> 16) as u32, e as u16)
}

fn put_var(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn get_var(b: &[u8], at: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let c = *b.get(*at)?;
        *at += 1;
        v |= ((c & 0x7F) as u64) << shift;
        if c < 0x80 {
            return Some(v);
        }
    }
    None
}

fn damaged() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "a damaged position index")
}

/// Sorted entries written in blocks (the module's `postings`); the same entry twice is written
/// once. A writer can also go on with a block an earlier range began (`merge_to`): its fields
/// are open for that.
pub struct Writer<W: Write> {
    pub w: W,
    buf: Vec<u8>,
    /// Entries in the block open.
    pub n: usize,
    pub last: Option<Entry>,
    /// Its place in the file.
    pub at: u64,
    /// Each block's first position and place.
    pub blocks: Vec<(u64, u64)>,
    pub entries: u64,
    /// The block open is one an earlier range began: written without its head.
    pub headless: bool,
    /// What it wrote of that block: bytes and entries.
    pub head: Option<(u32, u32)>,
    /// Its last block's place, bytes and entries: another range may add to it.
    pub tail: Option<(u64, u32, u32)>,
}

impl<W: Write> Writer<W> {
    pub fn new(w: W) -> Writer<W> {
        Writer { w, buf: Vec::with_capacity(64 << 10), n: 0, last: None, at: 0, blocks: vec![], entries: 0, headless: false, head: None, tail: None }
    }

    /// The next entry, not before the last one.
    pub fn push(&mut self, e: Entry) -> io::Result<()> {
        if self.last == Some(e) {
            return Ok(());
        }
        if self.last.is_some_and(|l| l > e) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "position entries out of order"));
        }
        let (key, game, code) = parts(e);
        let (lk, lg) = match self.last {
            Some(l) if self.n > 0 => {
                let (k, g, _) = parts(l);
                (k, g)
            }
            _ => {
                self.blocks.push((key, self.at));
                (0, 0)
            }
        };
        put_var(&mut self.buf, key - lk);
        put_var(&mut self.buf, if key == lk && self.n > 0 { (game - lg) as u64 } else { game as u64 });
        self.buf.extend_from_slice(&code.to_le_bytes());
        self.last = Some(e);
        self.n += 1;
        self.entries += 1;
        if self.n == BLOCK {
            self.block()?;
        }
        Ok(())
    }

    /// The block open written out.
    pub fn block(&mut self) -> io::Result<()> {
        if self.buf.is_empty() {
            return Ok(());
        }
        if self.headless {
            self.head = Some((self.buf.len() as u32, self.entries as u32));
            self.headless = false;
        } else {
            self.tail = Some((self.at, self.buf.len() as u32, self.n as u32));
            self.w.write_all(&(self.buf.len() as u32).to_le_bytes())?;
            self.w.write_all(&(self.n as u32).to_le_bytes())?;
            self.at += 8;
        }
        self.w.write_all(&self.buf)?;
        self.at += self.buf.len() as u64;
        self.buf.clear();
        self.n = 0;
        Ok(())
    }

    /// The writer, the blocks' first positions and places, and the entries written.
    pub fn finish(mut self) -> io::Result<(W, Vec<(u64, u64)>, u64)> {
        self.block()?;
        self.w.flush()?;
        Ok((self.w, self.blocks, self.entries))
    }
}

/// A block's entries, in order, to `each` until it says stop: false then.
pub fn decode(b: &[u8], count: usize, mut each: impl FnMut(Entry) -> bool) -> io::Result<bool> {
    let (mut at, mut key, mut game) = (0usize, 0u64, 0u32);
    for i in 0..count {
        let dk = get_var(b, &mut at).ok_or_else(damaged)?;
        let g = get_var(b, &mut at).ok_or_else(damaged)?;
        key = key.checked_add(dk).ok_or_else(damaged)?;
        let g = u32::try_from(g).map_err(|_| damaged())?;
        game = if dk == 0 && i > 0 { game.checked_add(g).ok_or_else(damaged)? } else { g };
        let code = u16::from_le_bytes(b.get(at..at + 2).ok_or_else(damaged)?.try_into().expect("2 bytes"));
        at += 2;
        if !each(entry(key, game, code)) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Reads a block at the reader's place into `out`: false at the end.
pub fn read_block(r: &mut impl Read, buf: &mut Vec<u8>, out: &mut Vec<Entry>) -> io::Result<bool> {
    let mut head = [0u8; 8];
    match r.read_exact(&mut head) {
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(false),
        r => r?,
    }
    let len = u32::from_le_bytes(head[..4].try_into().expect("4 bytes")) as usize;
    let count = u32::from_le_bytes(head[4..].try_into().expect("4 bytes")) as usize;
    if count == 0 || count > BLOCK || len > BLOCK * 22 {
        return Err(damaged());
    }
    buf.resize(len, 0);
    r.read_exact(buf)?;
    out.clear();
    decode(buf, count, |e| {
        out.push(e);
        true
    })?;
    Ok(true)
}

/// Blocks read through in order: their entries of positions `from` up to `to`.
pub struct Stream<R> {
    r: R,
    buf: Vec<u8>,
    block: Vec<Entry>,
    at: usize,
    from: u64,
    to: Option<u64>,
    /// Entries read, those outside the positions too: the work, counted.
    pub read: u64,
}

impl<R: Read> Stream<R> {
    /// Every entry of `r`.
    pub fn new(r: R) -> Stream<R> {
        Stream::range(r, 0, None)
    }

    /// The entries of `r` of positions `from` up to `to` (`span` says where to start reading).
    pub fn range(r: R, from: u64, to: Option<u64>) -> Stream<R> {
        Stream { r, buf: vec![], block: vec![], at: 0, from, to, read: 0 }
    }

    pub fn next_entry(&mut self) -> io::Result<Option<Entry>> {
        loop {
            if self.at == self.block.len() {
                if !read_block(&mut self.r, &mut self.buf, &mut self.block)? {
                    return Ok(None);
                }
                self.at = 0;
            }
            let e = self.block[self.at];
            let key = parts(e).0;
            self.at += 1;
            self.read += 1;
            if self.to.is_some_and(|t| key >= t) {
                // Past its range: nothing more, without reading on.
                self.at -= 1;
                return Ok(None);
            }
            if key >= self.from {
                return Ok(Some(e));
            }
        }
    }
}

/// The bytes of a file of blocks (each block's first position and place: `blocks`) that can
/// hold positions `from` up to `to`: from, and up to (`u64::MAX` for its end).
pub fn span(blocks: &[(u64, u64)], from: u64, to: Option<u64>) -> (u64, u64) {
    // The first position may start in the block before the first one that starts with it.
    let first = blocks.partition_point(|b| b.0 < from).saturating_sub(1);
    let last = to.map_or(blocks.len(), |t| blocks.partition_point(|b| b.0 < t));
    (blocks.get(first).map_or(0, |b| b.1), blocks.get(last).map_or(u64::MAX, |b| b.1))
}

/// What a merge has done, for the caller's progress, and its stop.
#[derive(Debug, Default)]
pub struct Work {
    /// Set to stop: the merge ends with `ErrorKind::Interrupted`.
    pub stop: AtomicBool,
    /// Entries read by merges, those outside their ranges too.
    pub merged: AtomicU64,
    /// Entries written by `merge_to`.
    pub written: AtomicU64,
}

fn stopped() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "stopped")
}

/// The streams merged in order, to `each`; `work.stop` asked every block's worth, and the
/// entries read added to `work.merged`.
pub fn merge<R: Read>(mut streams: Vec<Stream<R>>, work: &Work, mut each: impl FnMut(Entry) -> io::Result<()>) -> io::Result<()> {
    let mut heap = BinaryHeap::new();
    for (i, s) in streams.iter_mut().enumerate() {
        if let Some(e) = s.next_entry()? {
            heap.push(std::cmp::Reverse((e, i)));
        }
    }
    let mut n = 0usize;
    while let Some(std::cmp::Reverse((e, i))) = heap.pop() {
        each(e)?;
        if let Some(next) = streams[i].next_entry()? {
            heap.push(std::cmp::Reverse((next, i)));
        }
        n += 1;
        if n.is_multiple_of(BLOCK) && work.stop.load(Ordering::Relaxed) {
            return Err(stopped());
        }
    }
    work.merged.fetch_add(streams.iter().map(|s| s.read).sum(), Ordering::Relaxed);
    Ok(())
}

/// The bytes `Writer` writes for `e` after `prev`, or as a block's first.
fn written(prev: Option<Entry>, e: Entry) -> u64 {
    let len = |v: u64| (64 - v.max(1).leading_zeros() as u64).div_ceil(7);
    let (k, g, _) = parts(e);
    match prev.map(parts) {
        Some((lk, lg, _)) => len(k - lk) + len(if k == lk { (g - lg) as u64 } else { g as u64 }) + 2,
        None => len(k) + len(g as u64) + 2,
    }
}

/// A range's merge counted, not written: its entries, its first and last, and what it takes in
/// the file for any place in a block its first entry lands (`bytes`).
struct Sizes {
    n: u64,
    first: Option<Entry>,
    last: Option<Entry>,
    /// Every entry but the first written after the one before it.
    after: u64,
    /// By the entry's place in the range modulo `BLOCK`: what being a block's first adds to
    /// it, and how many.
    first_more: Vec<i64>,
    firsts: Vec<u64>,
}

impl Sizes {
    fn new() -> Sizes {
        Sizes { n: 0, first: None, last: None, after: 0, first_more: vec![0; BLOCK], firsts: vec![0; BLOCK] }
    }

    fn push(&mut self, e: Entry) {
        match self.last {
            Some(l) => {
                let (d, r) = (written(Some(l), e), written(None, e));
                self.after += d;
                let j = self.n as usize % BLOCK;
                self.first_more[j] += r as i64 - d as i64;
                self.firsts[j] += 1;
            }
            None => self.first = Some(e),
        }
        self.last = Some(e);
        self.n += 1;
    }

    /// Its bytes when `phase` entries of a block are before it, the last `prev`.
    fn bytes(&self, phase: usize, prev: Option<Entry>) -> u64 {
        let Some(first) = self.first else { return 0 };
        let j = (BLOCK - phase) % BLOCK;
        let head = if phase == 0 { 8 + written(None, first) } else { written(prev, first) };
        (head as i64 + self.after as i64 + self.first_more[j] + 8 * self.firsts[j] as i64) as u64
    }
}

/// How `merge_to` reads and writes: the caller's files.
pub trait Files: Sync {
    type R: Read;
    type W: Write;
    /// Bytes `at` up to `end` (`u64::MAX`: to its end) of run `run`.
    fn run(&self, run: usize, at: u64, end: u64) -> io::Result<Self::R>;
    /// The output, `size` bytes long (written in ranges, at any place): made before any `at`.
    fn size(&self, size: u64) -> io::Result<()>;
    /// The output, written from byte `at` on.
    fn at(&self, at: u64) -> io::Result<Self::W>;
}

/// What `merge_to` made: each range's state, the blocks' first positions and places, the
/// entries written.
pub type Merged<S> = (Vec<S>, Vec<(u64, u64)>, u64);

/// The runs (each its blocks' first positions and places) merged into one output as one
/// `Writer` would write it, in up to `ranges` ranges of positions of about the same entries
/// each, on `threads` threads: counted first, so each range knows its place in the output and
/// in its first block, then written there; the blocks a range ends and the next goes on with
/// get their heads made whole. `side` makes a range's own state and `see` gets each entry
/// once, in order within its range, on the first pass.
pub fn merge_to<S: Send, F: Files>(runs: &[Vec<(u64, u64)>], ranges: usize, threads: usize, files: &F, work: &Work, side: impl Fn(usize) -> io::Result<S> + Sync, see: impl Fn(&mut S, Entry) -> io::Result<()> + Sync) -> io::Result<Merged<S>> {
    let mut keys: Vec<u64> = runs.iter().flat_map(|r| r.iter().map(|b| b.0)).collect();
    keys.sort_unstable();
    // Each range's first position: the first from 0.
    let mut from = vec![0u64];
    for i in 1..ranges.max(1) {
        if let Some(&k) = keys.get(i * keys.len() / ranges)
            && k > *from.last().expect("one")
        {
            from.push(k);
        }
    }
    let streams = |i: usize| -> io::Result<Vec<Stream<F::R>>> {
        let to = from.get(i + 1).copied();
        runs.iter()
            .enumerate()
            .map(|(r, blocks)| {
                let (at, end) = span(blocks, from[i], to);
                Ok(Stream::range(files.run(r, at, end)?, from[i], to))
            })
            .collect()
    };
    let counted = in_parts(from.len(), threads, work, |i| {
        let (mut s, mut z) = (side(i)?, Sizes::new());
        merge(streams(i)?, work, |e| {
            if z.last == Some(e) {
                return Ok(());
            }
            z.push(e);
            see(&mut s, e)
        })?;
        Ok((s, z))
    })?;
    // Each range's place in the output, entries of its first block before it, and the entry before.
    let (mut at, mut n, mut prev) = (0u64, 0u64, None);
    let mut starts = vec![];
    for (_, z) in &counted {
        let phase = (n % BLOCK as u64) as usize;
        let bytes = z.bytes(phase, prev);
        starts.push((at, bytes, phase, prev));
        (at, n, prev) = (at + bytes, n + z.n, z.last.or(prev));
    }
    files.size(at)?;
    let wrote = in_parts(from.len(), threads, work, |i| {
        let (at, bytes, phase, prev) = starts[i];
        let mut w = Writer::new(files.at(at)?);
        (w.at, w.n, w.last, w.headless) = (at, phase, prev, phase > 0);
        merge(streams(i)?, work, |e| w.push(e))?;
        work.written.fetch_add(w.entries, Ordering::Relaxed);
        w.block()?;
        w.w.flush()?;
        if w.at != at + bytes {
            return Err(io::Error::other(format!("a range of positions wrote {} bytes, counted {bytes}", w.at - at)));
        }
        Ok((w.blocks, w.entries, w.head, w.tail))
    })?;
    // A block's head as one range wrote it, with what the ranges after it added.
    let mend = |o: Option<(u64, u32, u32, bool)>| -> io::Result<()> {
        if let Some((at, len, count, true)) = o {
            let mut w = files.at(at)?;
            w.write_all(&len.to_le_bytes())?;
            w.write_all(&count.to_le_bytes())?;
            w.flush()?;
        }
        Ok(())
    };
    let mut open: Option<(u64, u32, u32, bool)> = None;
    let (mut blocks, mut entries) = (vec![], 0);
    for (b, e, head, tail) in wrote {
        if let (Some((len, count)), Some(o)) = (head, open.as_mut()) {
            (o.1, o.2, o.3) = (o.1 + len, o.2 + count, true);
        }
        if let Some((at, len, count)) = tail {
            mend(open.take())?;
            open = Some((at, len, count, false));
        }
        blocks.extend(b);
        entries += e;
    }
    mend(open)?;
    Ok((counted.into_iter().map(|(s, _)| s).collect(), blocks, entries))
}

/// `part` of each of `parts` parts, on up to `threads` threads: what each made, in order. The
/// first error stops the others (`work.stop`) and is returned.
fn in_parts<T: Send>(parts: usize, threads: usize, work: &Work, part: impl Fn(usize) -> io::Result<T> + Sync) -> io::Result<Vec<T>> {
    let next = AtomicUsize::new(0);
    let made: Mutex<Vec<Option<T>>> = Mutex::new((0..parts).map(|_| None).collect());
    let failed: Mutex<Option<io::Error>> = Mutex::new(None);
    std::thread::scope(|s| {
        for _ in 0..threads.clamp(1, parts.max(1)) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= parts || work.stop.load(Ordering::Relaxed) {
                        break;
                    }
                    match part(i) {
                        Ok(t) => made.lock().unwrap_or_else(|e| e.into_inner())[i] = Some(t),
                        Err(e) => {
                            failed.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(e);
                            work.stop.store(true, Ordering::Relaxed);
                            break;
                        }
                    }
                }
            });
        }
    });
    if let Some(e) = failed.into_inner().unwrap_or_else(|e| e.into_inner()) {
        return Err(e);
    }
    made.into_inner().unwrap_or_else(|e| e.into_inner()).into_iter().map(|t| t.ok_or_else(stopped)).collect()
}

/// A range's part of `tree`, made from its merged entries in order (`push`): a position's
/// entries are kept until it has `HOT`, then its sums are counted on; each position's records
/// go to `w` when the next begins (and at `finish`). Ranges' parts joined in order are the tree.
pub struct TreePart<W: Write> {
    w: W,
    group: Vec<(u32, u16)>,
    sums: Option<Vec<Sums>>,
    key: Option<u64>,
    last_game: Option<u32>,
    /// Entries pushed.
    pub pushed: u64,
}

impl<W: Write> TreePart<W> {
    pub fn new(w: W) -> TreePart<W> {
        TreePart { w, group: vec![], sums: None, key: None, last_game: None, pushed: 0 }
    }

    fn close(&mut self) -> io::Result<()> {
        let (Some(key), Some(mut s)) = (self.key, self.sums.take()) else { return Ok(()) };
        s.sort_by_key(|s| s.code);
        let mut b = [0u8; SUMS];
        for x in &s {
            x.put(key, &mut b);
            self.w.write_all(&b)?;
        }
        Ok(())
    }

    /// The next entry, its game's row by `info`: a game without one is not counted once the
    /// position's sums are.
    pub fn push(&mut self, e: Entry, info: &dyn Fn(u32) -> Option<Info>) -> io::Result<()> {
        let (k, g, c) = parts(e);
        if self.key != Some(k) {
            self.close()?;
            (self.key, self.last_game) = (Some(k), None);
            self.group.clear();
        }
        self.pushed += 1;
        match self.sums.as_mut() {
            Some(s) => {
                let Some(i) = info(g) else { return Ok(()) };
                let reach = s.iter_mut().find(|x| x.code == REACH).expect("the position's own");
                if self.last_game != Some(g) {
                    reach.add(g, &i);
                }
                if c & !BLACK != END {
                    match s.iter_mut().find(|x| x.code == c) {
                        Some(x) => x.add(g, &i),
                        None => {
                            let mut x = Sums::new(c);
                            x.add(g, &i);
                            s.push(x);
                        }
                    }
                }
            }
            None => {
                self.group.push((g, c));
                if self.group.len() >= HOT {
                    self.sums = Some(tally(&self.group, info));
                    self.group.clear();
                }
            }
        }
        self.last_game = Some(g);
        Ok(())
    }

    /// The last position's records written: the writer.
    pub fn finish(mut self) -> io::Result<W> {
        self.close()?;
        self.w.flush()?;
        Ok(self.w)
    }
}

/// The sums of one position's entries (in game order): each move's, sorted by code, then the
/// position's own (`REACH`).
pub fn tally(found: &[(u32, u16)], info: &dyn Fn(u32) -> Option<Info>) -> Vec<Sums> {
    let mut by: Vec<Sums> = vec![];
    let mut reach = Sums::new(REACH);
    let mut last = None;
    for &(g, c) in found {
        // A game without its row (a stale index of a file changed in its middle) is still
        // counted: its results, Elos and years are not.
        let i = info(g).unwrap_or_default();
        if last != Some(g) {
            // The position's own (REACH has the side bit: its best is Black's, never shown).
            reach.add(g, &i);
            last = Some(g);
        }
        if c & !BLACK == END {
            continue;
        }
        match by.iter_mut().find(|s| s.code == c) {
            Some(s) => s.add(g, &i),
            None => {
                let mut s = Sums::new(c);
                s.add(g, &i);
                by.push(s);
            }
        }
    }
    by.sort_by_key(|s| s.code);
    by.push(reach);
    by
}

// ---------------------------------------------------------------- an index read back

/// An index open for reading, from the caller's sources.
pub struct Index {
    keys: Vec<u64>,
    places: Vec<u64>,
    postings: Mutex<Box<dyn Source>>,
    tree: Mutex<Box<dyn Source>>,
    sums: u64,
    /// Blocks of `postings` and records of `tree` read: the work of a look, counted.
    reads: AtomicU64,
}

impl Index {
    /// `blocks` whole, and `postings` and `tree` read where a look needs them.
    pub fn open(blocks: &[u8], postings: Box<dyn Source>, mut tree: Box<dyn Source>) -> io::Result<Index> {
        if !blocks.len().is_multiple_of(16) {
            return Err(damaged());
        }
        let (mut keys, mut places) = (vec![], vec![]);
        for c in blocks.as_chunks::<16>().0 {
            keys.push(u64::from_le_bytes(c[..8].try_into().expect("8 bytes")));
            places.push(u64::from_le_bytes(c[8..].try_into().expect("8 bytes")));
        }
        let sums = crate::len(&mut *tree)? / SUMS as u64;
        Ok(Index { keys, places, postings: Mutex::new(postings), tree: Mutex::new(tree), sums, reads: AtomicU64::new(0) })
    }

    /// Blocks and records read so far: the work of the looks, counted.
    pub fn reads(&self) -> u64 {
        self.reads.load(Ordering::Relaxed)
    }

    /// The entries of position `key` to `each`, in game order, until it says stop.
    pub fn entries(&self, key: u64, each: impl FnMut(u32, u16) -> bool) -> io::Result<()> {
        self.entries_from(key, 0, each)
    }

    /// The entries of position `key` from game `from` on, as `entries`: the block to start at
    /// found by a binary search on the blocks' first entries, so a later page of a common
    /// position costs a few reads more than the first, not the pages before it.
    pub fn entries_from(&self, key: u64, from: u32, mut each: impl FnMut(u32, u16) -> bool) -> io::Result<()> {
        // The group may start in the block before the first one that starts with it.
        let mut b = self.keys.partition_point(|&k| k < key).saturating_sub(1);
        let mut f = self.postings.lock().unwrap_or_else(|e| e.into_inner());
        if from > 0 {
            // The last block of the group whose first entry is not past game `from`.
            let (mut lo, mut hi) = (b + 1, self.keys.partition_point(|&k| k <= key));
            let want = entry(key, from, 0);
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                if self.first_entry(&mut **f, mid)? <= want { lo = mid + 1 } else { hi = mid }
            }
            b = lo - 1;
        }
        f.seek(SeekFrom::Start(self.places.get(b).copied().unwrap_or(0)))?;
        let mut r = BufReader::with_capacity(64 << 10, &mut *f);
        let (mut buf, mut block) = (vec![], vec![]);
        while b < self.keys.len() && self.keys[b] <= key {
            if !read_block(&mut r, &mut buf, &mut block)? {
                break;
            }
            self.reads.fetch_add(1, Ordering::Relaxed);
            for &e in &block {
                let (k, g, c) = parts(e);
                if k > key {
                    return Ok(());
                }
                if k == key && g >= from && !each(g, c) {
                    return Ok(());
                }
            }
            b += 1;
        }
        Ok(())
    }

    /// The first entry of block `b`, read alone.
    fn first_entry(&self, f: &mut dyn Source, b: usize) -> io::Result<Entry> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        f.seek(SeekFrom::Start(self.places.get(b).copied().ok_or_else(damaged)?))?;
        // The head (length and count), then one entry: two numbers of at most 10 bytes and a code.
        let mut buf = [0u8; 8 + 22];
        let mut n = 0;
        while n < buf.len() {
            match f.read(&mut buf[n..])? {
                0 => break,
                k => n += k,
            }
        }
        let mut first = None;
        decode(buf.get(8..n).ok_or_else(damaged)?, 1, |e| {
            first = Some(e);
            false
        })?;
        first.ok_or_else(damaged)
    }

    fn sum_at(&self, f: &mut dyn Source, i: u64) -> io::Result<(u64, Sums)> {
        let mut b = [0u8; SUMS];
        self.reads.fetch_add(1, Ordering::Relaxed);
        f.seek(SeekFrom::Start(i * SUMS as u64))?;
        f.read_exact(&mut b)?;
        Ok(Sums::get(&b))
    }

    /// The kept sums of position `key`: none when it is a rarer one.
    pub fn kept(&self, key: u64) -> io::Result<Vec<Sums>> {
        let mut f = self.tree.lock().unwrap_or_else(|e| e.into_inner());
        let (mut lo, mut hi) = (0u64, self.sums);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if self.sum_at(&mut **f, mid)?.0 < key { lo = mid + 1 } else { hi = mid }
        }
        let mut out = vec![];
        while lo < self.sums {
            let (k, s) = self.sum_at(&mut **f, lo)?;
            if k != key {
                break;
            }
            out.push(s);
            lo += 1;
        }
        Ok(out)
    }

    /// The sums of position `key`, each move's and the position's own (`REACH`) last; counted
    /// from the games' rows (`info`) when they are not kept. The work: one look in `tree`, and
    /// for a rarer position its fewer than `HOT` entries and their rows.
    pub fn sums(&self, key: u64, info: &dyn Fn(u32) -> Option<Info>) -> io::Result<Vec<Sums>> {
        let kept = self.kept(key)?;
        if !kept.is_empty() {
            return Ok(kept);
        }
        let mut found: Vec<(u32, u16)> = vec![];
        self.entries(key, |g, c| {
            found.push((g, c));
            true
        })?;
        Ok(tally(&found, info))
    }

    /// The games that reach position `key`, in their order in the file, each once.
    pub fn reaching(&self, key: u64) -> io::Result<Vec<u32>> {
        let mut out: Vec<u32> = vec![];
        self.entries(key, |g, _| {
            if out.last() != Some(&g) {
                out.push(g);
            }
            true
        })?;
        Ok(out)
    }
}

/// A next move in the opening tree.
#[derive(Clone, Debug, Serialize)]
pub struct TreeMove {
    /// In English SAN (xiangqi: ICCS), in UCI, and the position after it.
    pub san: String,
    pub uci: String,
    pub fen: String,
    pub games: u32,
    /// Games White won, drew, Black won, in per cent of `games` (whole numbers).
    pub white: u32,
    pub draws: u32,
    pub black: u32,
    /// The average Elo of the side making the move, of the games that give one.
    pub elo: Option<u16>,
    /// The first and last year it was played.
    pub first: Option<u16>,
    pub last: Option<u16>,
    /// The best-rated player making it, and that Elo.
    pub best: Option<(String, u16)>,
}

/// The opening tree of a position.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Tree {
    /// The games that reach the position.
    pub games: u32,
    /// Its moves, the most played first.
    pub moves: Vec<TreeMove>,
    /// The index is of the database as it was before it changed (the caller's to say).
    pub stale: bool,
    /// Its games can be listed and opened (the caller's to say).
    pub opens: bool,
    /// The index's depth in moves (0: the whole game); a position past it has no moves.
    pub depth: u32,
}

fn per_cent(n: u32, of: u32) -> u32 {
    if of == 0 { 0 } else { ((n as u64 * 100 + of as u64 / 2) / of as u64) as u32 }
}

/// The opening tree of position `fen` in `idx`, an index of `depth` moves: the games' rows by
/// `rec` (none when they are not the index's games), their names by `name`.
pub fn tree<K: Kind>(k: &K, idx: &Index, fen: &str, depth: u32, rec: &dyn Fn(u32) -> Option<Rec>, name: &dyn Fn(u32) -> String) -> io::Result<Tree> {
    let Some(b) = k.start(Some(fen)) else { return Ok(Tree::default()) };
    let sums = idx.sums(k.key(&b), &|g| rec(g).map(|r| Info::of(&r)))?;
    let games = sums.last().filter(|s| s.code == REACH).map_or(0, |s| s.games);
    let mut moves: Vec<TreeMove> = sums
        .iter()
        .filter(|s| s.code != REACH)
        .filter_map(|s| {
            let (san, uci, fen) = k.shown(&b, s.code & !BLACK)?;
            let best = rec(s.best_game).map(|r| (name(if s.code & BLACK != 0 { r.black } else { r.white }), s.best_elo));
            Some(TreeMove {
                san,
                uci,
                fen,
                games: s.games,
                white: per_cent(s.white, s.games),
                draws: per_cent(s.draws, s.games),
                black: per_cent(s.black, s.games),
                elo: (s.elo_n > 0).then(|| (s.elo_sum / s.elo_n as u64) as u16),
                first: (s.first > 0).then_some(s.first),
                last: (s.last > 0).then_some(s.last),
                best: best.filter(|(n, _)| !n.is_empty()),
            })
        })
        .collect();
    moves.sort_by(|a, b| b.games.cmp(&a.games).then_with(|| a.san.cmp(&b.san)));
    Ok(Tree { games, moves, stale: false, opens: false, depth })
}

#[cfg(test)]
mod tests;
